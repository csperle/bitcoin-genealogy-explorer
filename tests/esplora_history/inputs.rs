use bitcoin_genealogy_explorer::esplora::EsploraInputSource;
use bitcoin_genealogy_explorer::{Analysis, LayerProgress, LayerUpdate, OpenReason, Source};

use super::*;

fn trace_layer(analysis: &mut Analysis, layer: usize, source: &mut dyn Source) -> bool {
    analysis.trace_layer_with_updates(layer, source, &AtomicBool::new(false), |_| {})
}

fn trace_layer_cancellable(
    analysis: &mut Analysis,
    layer: usize,
    source: &mut dyn Source,
    cancelled: &AtomicBool,
    mut report_progress: impl FnMut(LayerProgress),
) -> bool {
    analysis.trace_layer_with_updates(layer, source, cancelled, |update| {
        if let LayerUpdate::Progress(progress) = update {
            report_progress(progress);
        }
    })
}

fn ancestry_fixture(height: u32, block: u8, inputs: &[(u8, u32)]) -> (FixtureTransport, Value) {
    let [coinbase, spending] = transactions();
    let mut root = at_block(spending.clone(), block);
    root["status"]["block_height"] = json!(height);
    root["txid"] = json!(hash(3));
    root["vout"] = json!([coinbase["vout"][0]]);
    root["vin"] = json!(
        inputs
            .iter()
            .map(|&(id, index)| {
                let mut input = spending["vin"][0].clone();
                input["txid"] = json!(hash(id));
                input["vout"] = json!(index);
                input["prevout"] = unrelated_prevout(2000);
                input
            })
            .collect::<Vec<_>>()
    );
    let mut transport = FixtureTransport::new(1, 1, 0);
    transport.page(None, &[root.clone()]);
    transport.block_txids(block, [1, 2, 3]);
    transport.reply(
        &format!("/block/{}/txid/2", hash(block)),
        Ok(hash(3).into_bytes()),
    );
    transport.json(&transaction_path(3), &root);
    let mut previous = spending;
    previous["vout"] = json!([unrelated_prevout(2000)]);
    (transport, at_block(previous, block))
}

fn transaction_path(txid: u8) -> String {
    format!("/tx/{}", hash(txid))
}

struct RecordsRequests<'a> {
    fixture: FixtureTransport,
    requests: &'a mut Vec<String>,
}

impl Transport for RecordsRequests<'_> {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
        self.requests.push(path.to_owned());
        self.fixture.get(path)
    }
}

struct BlockListProbe<'a> {
    fixture: FixtureTransport,
    requests: &'a mut usize,
    first_error: Option<TransportError>,
}

impl Transport for BlockListProbe<'_> {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
        self.get_cancellable(path, &AtomicBool::new(false))
    }

    fn get_cancellable(
        &mut self,
        path: &str,
        cancelled: &AtomicBool,
    ) -> Result<Vec<u8>, TransportError> {
        if path.ends_with("/txids") {
            *self.requests += 1;
            match self.first_error.take() {
                // Return the response even though the request was cancelled in flight.
                Some(TransportError::Cancelled) => cancelled.store(true, Ordering::Relaxed),
                Some(error) => return Err(error),
                None => {}
            }
        }
        self.fixture.get(path)
    }
}

#[test]
fn reuses_a_predecessor_block_list_within_each_run() {
    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0), (4, 0)]);
    let first = at_block(previous, 99);
    fixture.json(&transaction_path(2), &first);
    let mut second = first;
    second["txid"] = json!(hash(4));
    second["vin"][0]["txid"] = json!(hash(5));
    fixture.json(&transaction_path(4), &second);
    fixture.block_txids(99, [1, 2, 4]);
    let mut requests = 0;

    for expected_requests in 1..=2 {
        let mut analysis =
            Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
        let mut source = EsploraInputSource::new(
            BlockListProbe {
                fixture: fixture.clone(),
                requests: &mut requests,
                first_error: None,
            },
            CUTOFF,
        );
        assert!(trace_layer(&mut analysis, 0, &mut source));
        let graph = analysis.graph();
        assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1), (0, 2)]);
        assert_eq!(graph.nodes()[1].output.id.transaction.position, 1);
        assert_eq!(graph.nodes()[2].output.id.transaction.position, 2);
        assert_eq!(requests, expected_requests);
    }
}

#[test]
fn keeps_a_predecessor_block_list_after_a_failed_output() {
    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 1), (4, 0)]);
    let first = at_block(previous, 99);
    fixture.json(&transaction_path(2), &first);
    let mut second = first;
    second["txid"] = json!(hash(4));
    fixture.json(&transaction_path(4), &second);
    fixture.block_txids(99, [1, 2, 4]);

    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut requests = Vec::new();
    let mut source = EsploraInputSource::new(
        RecordsRequests {
            fixture,
            requests: &mut requests,
        },
        CUTOFF,
    );
    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[0].predecessor,
        Err(OpenReason::Inconsistent)
    );
    assert!(graph.nodes()[0].inputs().unwrap()[1].predecessor.is_ok());
    let block_list = format!("/block/{}/txids", hash(99));
    assert_eq!(
        requests.iter().filter(|path| *path == &block_list).count(),
        1
    );
}

#[test]
fn retries_a_predecessor_block_list_that_contradicts_the_transaction() {
    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0)]);
    let previous = at_block(previous, 99);
    fixture.json(&transaction_path(2), &previous);
    fixture.block_txids(99, [1, 4]);
    fixture.block_txids(99, [1, 2]);

    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut requests = Vec::new();
    let mut source = EsploraInputSource::new(
        RecordsRequests {
            fixture,
            requests: &mut requests,
        },
        CUTOFF,
    );
    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.edges().count(), 0);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[0].predecessor,
        Err(OpenReason::Inconsistent)
    );

    assert!(trace_layer(&mut analysis, 0, &mut source));
    assert_eq!(analysis.graph().edges().collect::<Vec<_>>(), [(0, 1)]);
    let block_list = format!("/block/{}/txids", hash(99));
    assert_eq!(
        requests.iter().filter(|path| *path == &block_list).count(),
        2
    );
}

#[test]
fn retries_a_cached_predecessor_block_list_that_contradicts_another_input() {
    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0), (4, 0)]);
    let first = at_block(previous, 99);
    fixture.json(&transaction_path(2), &first);
    let mut second = first;
    second["txid"] = json!(hash(4));
    fixture.json(&transaction_path(4), &second);
    fixture.block_txids(99, [1, 2]);
    fixture.block_txids(99, [1, 2, 4]);

    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut requests = Vec::new();
    let mut source = EsploraInputSource::new(
        RecordsRequests {
            fixture,
            requests: &mut requests,
        },
        CUTOFF,
    );
    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[1].predecessor,
        Err(OpenReason::Inconsistent)
    );

    assert!(trace_layer(&mut analysis, 0, &mut source));
    assert_eq!(
        analysis.graph().edges().collect::<Vec<_>>(),
        [(0, 1), (0, 2)]
    );
    let block_list = format!("/block/{}/txids", hash(99));
    assert_eq!(
        requests.iter().filter(|path| *path == &block_list).count(),
        2
    );
}

#[test]
fn counts_each_input_when_a_shared_predecessor_is_resolved_from_cache() {
    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0)]);
    let mut root: Value =
        serde_json::from_slice(&fixture.get(&transaction_path(3)).unwrap()).unwrap();
    root["vout"] = json!([root["vout"][0], root["vout"][0]]);
    fixture
        .responses
        .remove(&format!("/scripthash/{SCRIPT_HASH}"));
    fixture.stats(1, 2, 0);
    fixture.responses.remove(&page_path(None));
    fixture.page(None, std::slice::from_ref(&root));
    fixture.responses.remove(&transaction_path(3));
    fixture.json(&transaction_path(3), &root);
    fixture.json(&transaction_path(2), &previous);
    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut requests = Vec::new();
    let mut source = EsploraInputSource::new(
        RecordsRequests {
            fixture,
            requests: &mut requests,
        },
        CUTOFF,
    );
    let mut updates = Vec::new();
    assert!(
        analysis.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |update| {
            if let LayerUpdate::InputProgress(progress) = update {
                updates.push((progress.total, progress.processed, progress.unresolved));
            }
        })
    );

    assert_eq!(updates, [(Some(2), 0, 0), (Some(2), 1, 0), (Some(2), 2, 0)]);
    assert_eq!(
        analysis.graph().edges().collect::<Vec<_>>(),
        [(0, 2), (1, 2)]
    );
    assert_eq!(
        requests,
        [
            format!("/block/{}/txid/2", hash(101)),
            transaction_path(3),
            transaction_path(2),
            format!("/block/{}/txids", hash(101)),
        ]
    );
}

#[test]
fn retries_failed_or_cancelled_predecessor_block_lists() {
    for (error, reason) in [
        (TransportError::HttpStatus(429), OpenReason::Unavailable),
        (TransportError::Cancelled, OpenReason::Pending),
    ] {
        let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0)]);
        fixture.json(&transaction_path(2), &previous);
        let mut analysis =
            Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
        let mut requests = 0;
        let mut source = EsploraInputSource::new(
            BlockListProbe {
                fixture,
                requests: &mut requests,
                first_error: Some(error),
            },
            CUTOFF,
        );
        let cancelled = AtomicBool::new(false);

        assert!(trace_layer_cancellable(
            &mut analysis,
            0,
            &mut source,
            &cancelled,
            |_| {}
        ));
        assert_eq!(
            cancelled.load(Ordering::Relaxed),
            error == TransportError::Cancelled
        );
        assert_eq!(analysis.graph().edges().count(), 0);
        assert_eq!(
            analysis.graph().nodes()[0].inputs().unwrap()[0].predecessor,
            Err(reason)
        );

        assert!(trace_layer(&mut analysis, 0, &mut source));
        assert_eq!(analysis.graph().edges().collect::<Vec<_>>(), [(0, 1)]);
        assert_eq!(requests, 2);
    }
}

#[test]
fn traces_an_earlier_transaction_in_the_cutoff_block_and_reaches_coinbase() {
    let (mut transport, previous) = ancestry_fixture(101, 101, &[(2, 0)]);
    let [coinbase, _] = transactions();
    transport.json(&transaction_path(2), &previous);
    transport.reply(
        &format!("/block/{}/txid/1", hash(101)),
        Ok(hash(2).into_bytes()),
    );
    transport.json(&transaction_path(1), &at_block(coinbase, 1));
    transport.block_txids(1, [1]);

    let mut analysis =
        Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(transport.clone())).unwrap();
    let mut source = EsploraInputSource::new(transport, CUTOFF);
    assert!(trace_layer(&mut analysis, 0, &mut source));
    assert_eq!(analysis.graph().edges().collect::<Vec<_>>(), [(0, 1)]);
    let predecessor = &analysis.graph().nodes()[1];
    assert_eq!(predecessor.output.block_height, CUTOFF.height);
    assert_eq!(predecessor.output.id.transaction.position, 1);
    assert_eq!(predecessor.output.metadata.value_sat, Some(2_000));

    assert!(trace_layer(&mut analysis, 1, &mut source));
    assert_eq!(
        analysis.graph().edges().collect::<Vec<_>>(),
        [(0, 1), (1, 2)]
    );
    assert_eq!(analysis.graph().nodes()[2].inspection, Inspection::Coinbase);
    assert!(analysis.graph().paths_complete());
}

#[test]
fn keeps_ineligible_or_inconsistent_predecessors_open() {
    for (case, reason) in [
        ("above cutoff", OpenReason::Inconsistent),
        ("unconfirmed", OpenReason::Unavailable),
        ("wrong output index", OpenReason::Inconsistent),
        ("wrong transaction ID", OpenReason::Inconsistent),
        ("wrong block position", OpenReason::Inconsistent),
    ] {
        let index = u32::from(case == "wrong output index");
        let (mut transport, mut previous) = ancestry_fixture(100, 100, &[(2, index)]);
        match case {
            "above cutoff" => previous = at_block(previous, 102),
            "unconfirmed" => previous["status"] = json!({"confirmed": false}),
            "wrong output index" => {}
            "wrong transaction ID" => previous["txid"] = json!(hash(99)),
            "wrong block position" => {
                transport.block_txids(99, [1, 90]);
                previous = at_block(previous, 99);
            }
            _ => unreachable!(),
        }
        transport.json(&transaction_path(2), &previous);
        let mut analysis =
            Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(transport.clone())).unwrap();
        let mut source = EsploraInputSource::new(transport, CUTOFF);

        assert!(trace_layer(&mut analysis, 0, &mut source));
        let graph = analysis.graph();
        assert_eq!(graph.nodes().len(), 1, "{case}");
        assert_eq!(graph.edges().count(), 0, "{case}");
        assert_eq!(
            graph.nodes()[0].inputs().unwrap()[0].predecessor,
            Err(reason),
            "{case}"
        );
        assert!(!graph.paths_complete(), "{case}");
    }
}

#[test]
fn a_txid_lookup_for_a_historical_duplicate_cannot_establish_the_spent_occurrence() {
    let cutoff = ChainCutoff {
        height: 92_000,
        hash: CUTOFF.hash,
    };
    let (mut transport, _) = ancestry_fixture(91_980, 101, &[(1, 0)]);
    let [mut duplicate, _] = transactions();
    duplicate["status"]["block_height"] = json!(91_842);
    duplicate["status"]["block_hash"] = json!(hash(42));
    transport.json(&transaction_path(1), &duplicate);
    transport.block_txids(42, [1]);

    let mut analysis =
        Analysis::load(ADDRESS, cutoff, &mut Esplora::new(transport.clone())).unwrap();
    let mut source = EsploraInputSource::new(transport, cutoff);
    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.nodes().len(), 1);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[0].predecessor,
        Err(OpenReason::Ambiguous)
    );
}

#[test]
fn cancellation_keeps_the_resolved_edge_and_retry_requests_only_the_open_input() {
    struct CancelsSecondInput {
        fixture: FixtureTransport,
        cancel_next: bool,
        completed_first_input: bool,
    }

    impl Transport for CancelsSecondInput {
        fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
            self.fixture.get(path)
        }

        fn get_cancellable(
            &mut self,
            path: &str,
            cancelled: &AtomicBool,
        ) -> Result<Vec<u8>, TransportError> {
            if path == transaction_path(2) {
                assert!(!self.completed_first_input);
                self.completed_first_input = true;
            }
            if path == transaction_path(4) && self.cancel_next {
                self.cancel_next = false;
                cancelled.store(true, Ordering::Relaxed);
                return Err(TransportError::Cancelled);
            }
            self.get(path)
        }
    }

    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0), (4, 0)]);
    fixture.json(&transaction_path(2), &previous);
    let mut second = at_block(previous, 99);
    second["txid"] = json!(hash(4));
    fixture.json(&transaction_path(4), &second);
    fixture.block_txids(99, [1, 4]);
    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut source = EsploraInputSource::new(
        CancelsSecondInput {
            fixture,
            cancel_next: true,
            completed_first_input: false,
        },
        CUTOFF,
    );
    let cancelled = AtomicBool::new(false);
    let mut progress = LayerProgress::default();

    assert!(trace_layer_cancellable(
        &mut analysis,
        0,
        &mut source,
        &cancelled,
        |update| progress = update
    ));
    assert!(cancelled.load(Ordering::Relaxed));
    assert_eq!(progress.unresolved, 1);
    assert_eq!(analysis.graph().edges().collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(
        analysis.graph().nodes()[0].inputs().unwrap()[1].predecessor,
        Err(OpenReason::Pending)
    );

    assert!(trace_layer(&mut analysis, 0, &mut source));
    assert_eq!(
        analysis.graph().edges().collect::<Vec<_>>(),
        [(0, 1), (0, 2)]
    );
}

#[test]
fn rejects_inconsistent_spending_transaction_identity_and_retries() {
    for case in ["foreign txid", "wrong height"] {
        let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0)]);
        fixture.json(&transaction_path(2), &previous);
        let mut root: Value =
            serde_json::from_slice(&fixture.get(&transaction_path(3)).unwrap()).unwrap();
        let (path, response) = if case == "foreign txid" {
            root["txid"] = json!(hash(4));
            fixture.json(&transaction_path(4), &root);
            (format!("/block/{}/txid/2", hash(101)), hash(4).into_bytes())
        } else {
            root["status"]["block_height"] = json!(100);
            (transaction_path(3), serde_json::to_vec(&root).unwrap())
        };
        let mut analysis =
            Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
        fixture
            .responses
            .get_mut(&path)
            .unwrap()
            .push_front(Ok(response));
        let mut source = EsploraInputSource::new(fixture, CUTOFF);

        assert!(trace_layer(&mut analysis, 0, &mut source), "{case}");
        let graph = analysis.graph();
        assert_eq!(graph.nodes().len(), 1, "{case}");
        assert_eq!(graph.edges().count(), 0, "{case}");
        assert_eq!(
            graph.nodes()[0].inspection,
            Inspection::Inconsistent,
            "{case}"
        );
        assert!(graph.nodes()[0].inputs().is_none(), "{case}");
        assert!(!graph.paths_complete(), "{case}");

        assert!(trace_layer(&mut analysis, 0, &mut source), "{case}");
        assert_eq!(
            analysis.graph().edges().collect::<Vec<_>>(),
            [(0, 1)],
            "{case}"
        );
    }
}

#[test]
fn unavailable_spending_transaction_data_remains_unavailable_and_retries() {
    let (mut fixture, previous) = ancestry_fixture(101, 101, &[(2, 0)]);
    fixture.json(&transaction_path(2), &previous);
    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    fixture
        .responses
        .get_mut(&transaction_path(3))
        .unwrap()
        .push_front(Err(TransportError::Unavailable));
    let mut source = EsploraInputSource::new(fixture, CUTOFF);

    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.nodes()[0].inspection, Inspection::Unavailable);
    assert_eq!(graph.edges().count(), 0);
    assert!(!graph.paths_complete());

    assert!(trace_layer(&mut analysis, 0, &mut source));
    assert_eq!(analysis.graph().edges().collect::<Vec<_>>(), [(0, 1)]);
}

#[test]
fn cached_inputs_require_the_same_transaction_identity() {
    use bitcoin_genealogy_explorer::{Source, TransactionIdentity};

    let (fixture, _) = ancestry_fixture(101, 101, &[(2, 0)]);
    let history = fixture.clone().load();
    let output = &history.outputs[0];
    let identity = TransactionIdentity {
        occurrence: output.id.transaction,
        txid: output.txid,
        block_height: output.block_height,
    };
    let mut source = EsploraInputSource::new(fixture, CUTOFF);
    let cancelled = AtomicBool::new(false);
    let mut report_fetch = |_| {};
    assert!(
        source
            .inputs(identity, &cancelled, &mut report_fetch)
            .is_ok()
    );
    assert_eq!(
        source.inputs(
            TransactionIdentity {
                txid: [4; 32],
                ..identity
            },
            &cancelled,
            &mut report_fetch
        ),
        Err(OpenReason::Inconsistent)
    );
    assert_eq!(
        source.inputs(
            TransactionIdentity {
                block_height: 100,
                ..identity
            },
            &cancelled,
            &mut report_fetch
        ),
        Err(OpenReason::Inconsistent)
    );
}

#[test]
fn invalid_unrelated_output_script_does_not_prevent_predecessor_resolution() {
    let (mut fixture, mut previous) = ancestry_fixture(101, 101, &[(2, 0)]);
    let mut unrelated = unrelated_prevout(3000);
    unrelated["scriptpubkey"] = json!("not-hex");
    previous["vout"] = json!([previous["vout"][0], unrelated]);
    fixture.json(&transaction_path(2), &previous);
    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut source = EsploraInputSource::new(fixture, CUTOFF);

    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(graph.nodes()[1].output.metadata.value_sat, Some(2_000));
    assert!(
        graph.nodes()[1]
            .output
            .metadata
            .transaction_pattern
            .is_none()
    );
}

#[test]
fn history_and_trace_classify_complete_transaction_for_matching_siblings_with_open_input() {
    let (mut fixture, mut previous) = ancestry_fixture(101, 101, &[(2, 0), (2, 2), (4, 0)]);
    let [coinbase, _] = transactions();
    previous["vout"] = json!([
        coinbase["vout"][0],
        unrelated_prevout(2500),
        coinbase["vout"][0]
    ]);
    let input = previous["vin"][0].clone();
    let mut second_input = input.clone();
    second_input["txid"] = json!(hash(5));
    previous["vin"] = json!([input, second_input]);
    fixture.json(&transaction_path(2), &previous);
    fixture.reply(&transaction_path(4), Err(TransportError::Unavailable));

    let mut history_fixture = FixtureTransport::new(1, 2, 0);
    history_fixture.page(None, &[previous]);
    history_fixture.block_txids(101, [1, 2, 3]);
    let history = history_fixture.load();
    assert_eq!(history.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(history.outputs.len(), 2);
    let pattern = history.outputs[0]
        .metadata
        .transaction_pattern
        .as_ref()
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(
        pattern,
        history.outputs[1]
            .metadata
            .transaction_pattern
            .as_ref()
            .unwrap()
    ));
    assert_eq!(pattern.features.input_count, 2);
    assert_eq!(pattern.features.output_count, 3);

    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut Esplora::new(fixture.clone())).unwrap();
    let mut requests = Vec::new();
    let mut source = EsploraInputSource::new(
        RecordsRequests {
            fixture,
            requests: &mut requests,
        },
        CUTOFF,
    );
    assert!(trace_layer(&mut analysis, 0, &mut source));
    let graph = analysis.graph();
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1), (0, 2)]);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[2].predecessor,
        Err(OpenReason::Unavailable)
    );
    assert_eq!(
        graph.nodes()[0]
            .output
            .metadata
            .transaction_pattern
            .as_ref()
            .unwrap()
            .features
            .input_count,
        3
    );
    let first = graph.nodes()[1]
        .output
        .metadata
        .transaction_pattern
        .as_ref()
        .unwrap();
    let second = graph.nodes()[2]
        .output
        .metadata
        .transaction_pattern
        .as_ref()
        .unwrap();
    assert_eq!(first, pattern);
    assert_eq!(second, pattern);
    assert!(std::sync::Arc::ptr_eq(first, second));
    assert_eq!(
        requests,
        [
            format!("/block/{}/txid/2", hash(101)),
            transaction_path(3),
            transaction_path(2),
            format!("/block/{}/txids", hash(101)),
            transaction_path(2),
            transaction_path(4),
        ]
    );
}
