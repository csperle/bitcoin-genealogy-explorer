#[path = "ancestry/statistics.rs"]
mod statistics;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use bitcoin_genealogy_explorer::{
    Ancestry, CoinbaseSummary, DatedCoinbase, HistoricalTransaction, Inspection, LayerProgress,
    LayerUpdate, OpenReason, OutPoint, Output, OutputId, Source, SpendStatus, TransactionIdentity,
};

fn trace_layer(graph: &mut Ancestry, layer: usize, source: &mut (impl Source + ?Sized)) {
    graph.trace_layer_with_updates(layer, source, &AtomicBool::new(false), |_| {});
}

fn trace_layer_cancellable(
    graph: &mut Ancestry,
    layer: usize,
    source: &mut (impl Source + ?Sized),
    cancelled: &AtomicBool,
    mut report_progress: impl FnMut(LayerProgress),
) {
    graph.trace_layer_with_updates(layer, source, cancelled, |update| {
        if let LayerUpdate::Progress(progress) = update {
            report_progress(progress);
        }
    });
}

fn trace_layer_with_progress(
    graph: &mut Ancestry,
    layer: usize,
    source: &mut (impl Source + ?Sized),
    mut should_continue: impl FnMut() -> bool,
    mut report_progress: impl FnMut(LayerProgress),
) {
    let cancelled = AtomicBool::new(false);
    graph.trace_layer_with_updates(layer, source, &cancelled, |update| {
        if let LayerUpdate::Progress(progress) = update {
            report_progress(progress);
            if progress.processed < progress.total && !should_continue() {
                cancelled.store(true, Ordering::Relaxed);
            }
        }
    });
}

#[derive(Default)]
struct LocalSource {
    inputs: HashMap<HistoricalTransaction, Vec<OutPoint>>,
    resolutions: HashMap<(HistoricalTransaction, usize), Result<Output, OpenReason>>,
    lookups: Vec<HistoricalTransaction>,
    attempts: Vec<(HistoricalTransaction, usize)>,
}

impl LocalSource {
    fn link(&mut self, spending: &Output, ancestors: &[Output]) {
        let transaction = spending.id.transaction;
        self.inputs
            .insert(transaction, ancestors.iter().map(outpoint).collect());
        for (index, ancestor) in ancestors.iter().enumerate() {
            self.resolutions
                .insert((transaction, index), Ok(ancestor.clone()));
        }
    }

    fn set_resolution(
        &mut self,
        spending: &Output,
        index: usize,
        resolution: Result<Output, OpenReason>,
    ) {
        self.resolutions
            .insert((spending.id.transaction, index), resolution);
    }
}

impl Source for LocalSource {
    fn inputs(
        &mut self,
        transaction: TransactionIdentity,
        _cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
    ) -> Result<Vec<OutPoint>, OpenReason> {
        self.lookups.push(transaction.occurrence);
        self.inputs
            .get(&transaction.occurrence)
            .cloned()
            .ok_or(OpenReason::Unavailable)
    }

    fn resolve(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        _previous: OutPoint,
        _cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
    ) -> Result<Output, OpenReason> {
        self.attempts.push((spending.occurrence, input_index));
        self.resolutions
            .get(&(spending.occurrence, input_index))
            .cloned()
            .unwrap_or(Err(OpenReason::Unavailable))
    }
}

fn output(height: u8, position: u8, index: u32) -> Output {
    Output {
        id: OutputId {
            transaction: HistoricalTransaction {
                block_hash: [height; 32],
                position: position.into(),
            },
            index,
        },
        txid: [height, position].repeat(16).try_into().unwrap(),
        block_height: height.into(),
        coinbase: position == 0,
        metadata: Default::default(),
    }
}

fn outpoint(output: &Output) -> OutPoint {
    OutPoint {
        txid: output.txid,
        index: output.id.index,
    }
}

#[test]
fn searches_full_addresses_and_transaction_ids_without_merging_outputs() {
    use bitcoin::{Address, Network};

    let address = "bc1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsjg4mh7";
    let script = address
        .parse::<Address<_>>()
        .unwrap()
        .require_network(Network::Bitcoin)
        .unwrap()
        .script_pubkey();
    let mut first = output(4, 1, 0);
    first.txid = [0xab, 0xcd].repeat(16).try_into().unwrap();
    first.metadata.script_pubkey = Some(script.clone());
    let mut sibling = output(4, 1, 1);
    sibling.txid = first.txid;
    sibling.metadata.script_pubkey = Some(script.clone());
    let mut duplicate = output(3, 1, 0);
    duplicate.txid = first.txid;
    duplicate.metadata = first.metadata.clone();
    let txid = hex::encode_upper(first.txid);
    let mut same_address = output(2, 1, 0);
    same_address.metadata.script_pubkey = Some(script);
    let unrelated = output(1, 1, 0);
    let graph = Ancestry::new([first, sibling, duplicate, same_address, unrelated]);

    assert_eq!(
        graph.search_outputs(&format!("  {address}  ")),
        [0, 1, 2, 3]
    );
    assert_eq!(graph.search_outputs(&address.to_uppercase()), [0, 1, 2, 3]);
    assert_eq!(graph.search_outputs(&txid), [0, 1, 2]);
    for query in ["", &address[..20], &txid[..63], &"ff".repeat(32)] {
        assert!(graph.search_outputs(query).is_empty(), "{query}");
    }
}

#[test]
fn traces_one_layer_and_keeps_each_siblings_edges_to_shared_predecessors() {
    let roots = [output(4, 1, 0), output(4, 1, 1)];
    let earlier_in_block = output(4, 0, 0);
    let ancestors = [earlier_in_block, output(3, 1, 0), output(3, 1, 1)];
    let coinbase = output(2, 0, 0);
    let mut source = LocalSource::default();
    source.link(&roots[0], &ancestors);
    source.link(&ancestors[1], std::slice::from_ref(&coinbase));
    let mut graph = Ancestry::new(roots.clone());

    assert_eq!(graph.nodes().len(), 2);
    assert_eq!(graph.edges().count(), 0);
    assert!(!graph.paths_complete());
    trace_layer(&mut graph, 0, &mut source);

    assert_eq!(graph.nodes().len(), 5);
    assert_eq!(
        graph.edges().collect::<Vec<_>>(),
        [(0, 2), (0, 3), (0, 4), (1, 2), (1, 3), (1, 4)]
    );
    for node in &graph.nodes()[..2] {
        assert_eq!(node.inputs().unwrap().len(), 3);
    }
    assert!(
        source
            .lookups
            .iter()
            .all(|&id| id == roots[0].id.transaction)
    );
    assert_eq!(graph.nodes()[2].inspection, Inspection::Coinbase);
    assert_eq!(graph.nodes()[3].inspection, Inspection::Pending);
    assert_eq!(graph.next_layer(), Some(1));

    trace_layer(&mut graph, 1, &mut source);
    assert_eq!(graph.nodes()[5].layer, 2);
    assert_eq!(graph.nodes()[5].inspection, Inspection::Coinbase);
    assert!(graph.paths_complete());
    assert!(graph.open_layers().is_empty());
    assert_eq!(graph.next_layer(), None);
    assert!(!source.lookups.contains(&coinbase.id.transaction));
    let attempts = source.attempts.len();
    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(source.attempts.len(), attempts);
}

#[test]
fn stops_between_outputs_and_resumes_with_the_same_graph() {
    let roots = [output(4, 1, 0), output(5, 1, 0)];
    let ancestors = [output(2, 0, 0), output(3, 0, 0)];
    let mut source = LocalSource::default();
    source.link(&roots[0], &ancestors);
    source.link(&roots[1], &ancestors);
    let mut graph = Ancestry::new(roots.clone());
    let mut started = 0;

    trace_layer_with_progress(
        &mut graph,
        0,
        &mut source,
        || {
            started += 1;
            started == 1
        },
        |_| {},
    );

    assert_eq!(source.lookups, [roots[0].id.transaction]);
    assert_eq!(source.attempts.len(), 2);
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 2), (0, 3)]);
    assert!(graph.nodes()[0].inspection.is_complete());
    assert_eq!(graph.nodes()[1].inspection, Inspection::Pending);
    assert_eq!(graph.next_layer(), Some(0));
    assert_eq!(graph.nodes()[2].layer, 1);
    assert!(!graph.paths_complete());

    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(
        source.lookups,
        roots.each_ref().map(|root| root.id.transaction)
    );
    assert_eq!(source.attempts.len(), 4);
    let mut uninterrupted = Ancestry::new(roots);
    trace_layer(&mut uninterrupted, 0, &mut source);
    assert!(graph.edges().eq(uninterrupted.edges()));
    assert_eq!(graph.nodes().len(), uninterrupted.nodes().len());
    for (actual, expected) in graph.nodes().iter().zip(uninterrupted.nodes()) {
        assert_eq!(actual.output, expected.output);
        assert_eq!(actual.layer, expected.layer);
        assert_eq!(actual.inspection, expected.inspection);
    }
    assert!(graph.paths_complete());
}

#[test]
fn cancels_during_input_lookup_and_resumes_only_open_work() {
    #[derive(Clone, Copy)]
    enum CancelAt {
        InputList,
        SecondPredecessor,
    }

    struct InterruptingSource {
        inner: LocalSource,
        cancel_at: CancelAt,
    }

    impl Source for InterruptingSource {
        fn inputs(
            &mut self,
            transaction: TransactionIdentity,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Vec<OutPoint>, OpenReason> {
            if matches!(self.cancel_at, CancelAt::InputList) {
                cancelled.store(true, Ordering::Relaxed);
            }
            self.inner.inputs(transaction, cancelled, report_fetch)
        }

        fn resolve(
            &mut self,
            spending: TransactionIdentity,
            input_index: usize,
            previous: OutPoint,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Output, OpenReason> {
            if matches!(self.cancel_at, CancelAt::SecondPredecessor) && input_index == 1 {
                cancelled.store(true, Ordering::Relaxed);
            }
            self.inner
                .resolve(spending, input_index, previous, cancelled, report_fetch)
        }
    }

    let root = output(4, 1, 0);
    let spending = root.id.transaction;
    let predecessors = [output(3, 1, 0), output(2, 0, 0), output(1, 0, 0)];
    let mut source = LocalSource::default();
    source.link(&root, &predecessors);
    let mut uninterrupted = Ancestry::new([root.clone()]);
    trace_layer(&mut uninterrupted, 0, &mut source);

    for cancel_at in [CancelAt::InputList, CancelAt::SecondPredecessor] {
        let mut source = InterruptingSource {
            inner: LocalSource::default(),
            cancel_at,
        };
        source.inner.link(&root, &predecessors);
        let mut graph = Ancestry::new([root.clone()]);
        let mut updates = Vec::new();
        trace_layer_cancellable(
            &mut graph,
            0,
            &mut source,
            &AtomicBool::new(false),
            |progress| {
                updates.push(progress);
            },
        );

        assert_eq!(source.inner.lookups, [spending]);
        assert_eq!(graph.next_layer(), Some(0));
        assert!(!graph.paths_complete());
        assert_eq!(
            updates,
            [
                LayerProgress {
                    total: 1,
                    processed: 0,
                    unresolved: 0
                },
                LayerProgress {
                    total: 1,
                    processed: 1,
                    unresolved: 1
                },
            ]
        );
        let (retry_lookups, retry_inputs): (&[_], &[_]) = match cancel_at {
            CancelAt::InputList => {
                assert!(source.inner.attempts.is_empty());
                assert!(graph.edges().next().is_none());
                assert_eq!(graph.nodes()[0].inspection, Inspection::Pending);
                (&[spending], &[(spending, 0), (spending, 1), (spending, 2)])
            }
            CancelAt::SecondPredecessor => {
                assert_eq!(source.inner.attempts, [(spending, 0), (spending, 1)]);
                assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1)]);
                let inputs = graph.nodes()[0].inputs().unwrap();
                assert_eq!(inputs[1].predecessor, Err(OpenReason::Pending));
                assert_eq!(inputs[2].predecessor, Err(OpenReason::Pending));
                assert_eq!(graph.statistics().open_inputs, 2);
                (&[], &[(spending, 1), (spending, 2)])
            }
        };

        source.inner.lookups.clear();
        source.inner.attempts.clear();
        trace_layer_cancellable(
            &mut graph,
            0,
            &mut source.inner,
            &AtomicBool::new(false),
            |_| {},
        );
        assert_eq!(source.inner.lookups, retry_lookups);
        assert_eq!(source.inner.attempts, retry_inputs);
        assert!(graph.edges().eq(uninterrupted.edges()));
        assert_eq!(graph.statistics(), uninterrupted.statistics());
        assert_eq!(graph.coinbase_summary(), uninterrupted.coinbase_summary());
        for (actual, expected) in graph.nodes().iter().zip(uninterrupted.nodes()) {
            assert_eq!(actual.output, expected.output);
            assert_eq!(actual.layer, expected.layer);
            assert_eq!(actual.inspection, expected.inspection);
        }
    }
}

#[test]
fn reports_progress_for_the_fixed_work_list_and_recounts_open_outputs_on_retry() {
    let roots = [output(4, 1, 0), output(5, 1, 0), output(6, 1, 0)];
    let coinbase = output(1, 0, 0);
    let predecessor = output(2, 1, 0);
    let mut source = LocalSource::default();
    for root in &roots {
        source.link(root, std::slice::from_ref(&predecessor));
    }
    source.set_resolution(&roots[1], 0, Err(OpenReason::Unavailable));
    let mut graph = Ancestry::new(roots.iter().cloned().chain([coinbase]));
    let mut starts = 0;
    let mut updates = Vec::new();

    trace_layer_with_progress(
        &mut graph,
        0,
        &mut source,
        || {
            starts += 1;
            starts <= 2
        },
        |update| updates.push(update),
    );

    assert_eq!(
        updates,
        [
            LayerProgress {
                total: 3,
                processed: 0,
                unresolved: 0
            },
            LayerProgress {
                total: 3,
                processed: 1,
                unresolved: 0
            },
            LayerProgress {
                total: 3,
                processed: 2,
                unresolved: 1
            },
        ]
    );
    assert_eq!(graph.nodes()[4].layer, 1);
    assert_eq!(graph.nodes()[4].inspection, Inspection::Pending);
    assert_eq!(graph.nodes()[2].inspection, Inspection::Pending);

    source.set_resolution(&roots[1], 0, Ok(predecessor));
    updates.clear();
    trace_layer_with_progress(
        &mut graph,
        0,
        &mut source,
        || true,
        |update| updates.push(update),
    );

    assert_eq!(
        updates,
        [
            LayerProgress {
                total: 2,
                processed: 0,
                unresolved: 0
            },
            LayerProgress {
                total: 2,
                processed: 1,
                unresolved: 0
            },
            LayerProgress {
                total: 2,
                processed: 2,
                unresolved: 0
            },
        ]
    );
    assert_eq!(graph.next_layer(), Some(1));
}

#[test]
fn reports_each_open_input_and_handles_missing_input_counts() {
    let mut known = output(4, 1, 0);
    known.metadata.input_count = Some(2);
    let unknown = output(3, 1, 0);
    let unavailable = output(6, 1, 0);
    let mut discovered = unknown.clone();
    discovered.metadata.input_count = Some(1);
    let predecessor = output(2, 1, 0);
    let mut source = LocalSource::default();
    source.link(&known, &[discovered, predecessor.clone()]);
    source.set_resolution(&known, 1, Err(OpenReason::Unavailable));
    source.link(&unknown, &[predecessor]);
    let mut graph = Ancestry::new([known, unknown, unavailable]);

    let mut updates = Vec::new();
    graph.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |update| {
        if let LayerUpdate::InputProgress(progress) = update {
            updates.push((
                progress.total,
                progress.processed,
                progress.unresolved,
                progress.unavailable_outputs,
            ));
        }
    });
    assert_eq!(
        updates,
        [
            (None, 0, 0, 0),
            (None, 1, 0, 0),
            (None, 2, 1, 0),
            (None, 2, 1, 0),
            (None, 3, 1, 0),
            (Some(3), 3, 1, 1),
        ],
    );

    assert_eq!(graph.nodes()[1].output.metadata.input_count, Some(1));

    updates.clear();
    graph.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |update| {
        if let LayerUpdate::InputProgress(progress) = update {
            updates.push((
                progress.total,
                progress.processed,
                progress.unresolved,
                progress.unavailable_outputs,
            ));
        }
    });
    assert_eq!(
        updates,
        [(None, 0, 0, 0), (None, 1, 1, 0), (Some(1), 1, 1, 1)]
    );
}

#[test]
fn keeps_a_root_in_layer_zero_when_it_is_also_an_ancestor() {
    let root = output(2, 1, 0);
    let coinbase_root = output(1, 0, 0);
    let mut source = LocalSource::default();
    source.link(&root, std::slice::from_ref(&coinbase_root));
    let mut graph = Ancestry::new([root, coinbase_root.clone(), coinbase_root]);

    trace_layer(&mut graph, 0, &mut source);

    assert_eq!(graph.nodes().len(), 2);
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(graph.nodes()[1].layer, 0);
    assert!(graph.nodes()[1].is_root);
    assert!(graph.paths_complete());
    assert_eq!(graph.shared_ancestors(), [false, true]);
    let paths = graph.path_statistics(1).unwrap();
    assert_eq!((paths.shortest, paths.longest), (0, 1));
    assert_eq!(paths.count, 2_u32.into());
    assert_eq!(paths.roots.len(), 2);
    assert_eq!((paths.roots[0].shortest, paths.roots[1].shortest), (1, 0));
}

#[test]
fn retries_only_open_inputs_and_updates_the_next_layer_after_a_shorter_path_is_found() {
    let root = output(6, 1, 0);
    let bridge = output(5, 1, 0);
    let spender = output(4, 1, 0);
    let shared = output(3, 1, 0);
    let shorter = output(1, 0, 0);
    let mut source = LocalSource::default();
    source.link(&root, &[bridge.clone(), shared.clone()]);
    source.set_resolution(&root, 1, Err(OpenReason::Ambiguous));
    source.link(&bridge, std::slice::from_ref(&spender));
    source.link(&spender, std::slice::from_ref(&shared));
    source.link(&shared, std::slice::from_ref(&shorter));
    let mut graph = Ancestry::new([root.clone()]);
    trace_layer(&mut graph, 0, &mut source);

    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[1].predecessor,
        Err(OpenReason::Ambiguous)
    );
    assert_eq!(graph.open_layers(), [0, 1]);
    assert_eq!(graph.next_layer(), Some(1));

    trace_layer(&mut graph, 1, &mut source);
    trace_layer(&mut graph, 2, &mut source);
    assert_eq!(graph.next_layer(), Some(3));
    assert_eq!(graph.open_layers(), [0, 3]);
    assert!(!graph.paths_complete());
    assert_eq!(graph.nodes()[3].output, shared);

    source.set_resolution(&root, 1, Ok(shared));
    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(graph.nodes()[3].layer, 1);
    assert_eq!(graph.next_layer(), Some(1));
    let paths = graph.path_statistics(3).unwrap();
    assert_eq!((paths.shortest, paths.longest), (1, 3));
    assert_eq!(paths.count, 2_u32.into());
    assert_eq!(paths.roots.len(), 1);

    assert_eq!(
        graph.edges().collect::<Vec<_>>(),
        [(0, 1), (0, 3), (1, 2), (2, 3)]
    );
    assert_eq!(
        source
            .attempts
            .iter()
            .filter(|&&key| key == (root.id.transaction, 0))
            .count(),
        1
    );

    trace_layer(&mut graph, 1, &mut source);
    assert_eq!(graph.nodes()[4].layer, 2);
    assert!(graph.paths_complete());
}

#[test]
fn keeps_historical_occurrences_of_an_identical_outpoint_distinct() {
    let older = output(1, 0, 0);
    let newer = Output {
        txid: older.txid,
        ..output(3, 0, 0)
    };
    let roots = [output(2, 1, 0), output(4, 1, 0)];
    let mut source = LocalSource::default();
    source.link(&roots[0], std::slice::from_ref(&older));
    source.link(&roots[1], std::slice::from_ref(&newer));
    source.set_resolution(&roots[1], 0, Err(OpenReason::Ambiguous));
    let mut graph = Ancestry::new(roots.clone());

    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 2)]);
    assert!(!graph.paths_complete());
    let statistics = graph.statistics();
    assert_eq!(statistics.unresolved, 1);
    assert_eq!(statistics.open_inputs, 1);
    assert_eq!(statistics.coinbase_transactions, 1);

    source.set_resolution(&roots[1], 0, Ok(newer.clone()));
    trace_layer(&mut graph, 0, &mut source);

    assert_eq!(graph.nodes()[2].output, older);
    assert_eq!(graph.nodes()[3].output, newer);
    assert_eq!(outpoint(&older), outpoint(&newer));
    assert_eq!(graph.edges().collect::<Vec<_>>(), [(0, 2), (1, 3)]);
    assert!(graph.paths_complete());
    let statistics = graph.statistics();
    assert_eq!(statistics.unresolved, 0);
    assert_eq!(statistics.open_inputs, 0);
    assert_eq!(statistics.transactions, 4);
    assert_eq!(statistics.coinbase_transactions, 2);
    assert_eq!(statistics.coinbase_blocks, 2);
}

#[test]
fn moves_already_discovered_descendants_on_retry() {
    let root = output(4, 1, 0);
    let detour = output(3, 1, 0);
    let parent = output(2, 1, 0);
    let coinbase = output(1, 0, 0);
    let mut source = LocalSource::default();
    source.link(&root, &[detour.clone(), parent.clone()]);
    source.set_resolution(&root, 1, Err(OpenReason::Unavailable));
    source.link(&detour, std::slice::from_ref(&parent));
    source.link(&parent, std::slice::from_ref(&coinbase));
    let mut graph = Ancestry::new([root.clone()]);

    for layer in 0..=2 {
        trace_layer(&mut graph, layer, &mut source);
    }
    assert_eq!(graph.nodes()[3].layer, 3);

    source.set_resolution(&root, 1, Ok(parent));
    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(graph.nodes()[2].layer, 1);
    assert_eq!(graph.nodes()[3].layer, 2);
    assert!(graph.paths_complete());
}

#[test]
fn rejects_inconsistent_results_and_can_retry_unavailable_transactions() {
    let root = output(2, 1, 0);
    let coinbase = output(1, 0, 0);
    let mut source = LocalSource::default();
    let mut graph = Ancestry::new([root.clone()]);

    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(graph.nodes()[0].inspection, Inspection::Unavailable);
    source.link(&root, &[]);
    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(graph.nodes()[0].inspection, Inspection::Inconsistent);
    source.link(&root, std::slice::from_ref(&root));
    trace_layer(&mut graph, 0, &mut source);
    assert_eq!(
        graph.nodes()[0].inputs().unwrap()[0].predecessor,
        Err(OpenReason::Inconsistent)
    );
    assert_eq!(graph.nodes().len(), 1);
    assert_eq!(graph.edges().count(), 0);
    assert_eq!(graph.open_layers(), [0]);
    assert!(!graph.paths_complete());
    assert!(Ancestry::new([coinbase]).paths_complete());
    assert!(Ancestry::new([]).paths_complete());
}

#[test]
fn path_counts_remain_exact_beyond_a_machine_integer() {
    let coinbase = output(1, 0, 0);
    let mut parents = vec![coinbase.clone()];
    let mut source = LocalSource::default();
    for height in 2..=67 {
        let siblings = vec![output(height, 1, 0), output(height, 1, 1)];
        source.link(&siblings[0], &parents);
        parents = siblings;
    }
    let mut graph = Ancestry::new(parents);
    while let Some(layer) = graph.next_layer() {
        trace_layer(&mut graph, layer, &mut source);
    }
    let target = graph
        .nodes()
        .iter()
        .position(|node| node.output.id == coinbase.id)
        .unwrap();
    let paths = graph.path_statistics(target).unwrap();
    assert_eq!(
        (paths.shortest, paths.longest, paths.roots.len()),
        (66, 66, 2)
    );
    assert_eq!(paths.count.to_string(), "73786976294838206464");
}
