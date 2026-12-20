use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use bitcoin_genealogy_explorer::esplora::{Esplora, Transport, TransportError};
use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, BlockListProgress, ChainCutoff, HistoryIssue,
    HistoryProgress, HistoryStatus, Inspection, MainnetAddressError, SpendStatus,
    load_address_history,
};
use serde_json::{Value, json};

#[path = "esplora_history/http.rs"]
mod http;
#[path = "esplora_history/inputs.rs"]
mod inputs;

const ADDRESS: &str = "bc1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsjg4mh7";
const SCRIPT_HASH: &str = "d6e232ee36e1356d2b73afe9d4e19fc2bf63e47114e49fead5a0ca5f52675d02";
const CUTOFF: ChainCutoff = ChainCutoff {
    height: 101,
    hash: [101; 32],
};

#[derive(Clone, Default)]
struct FixtureTransport {
    responses: HashMap<String, VecDeque<Result<Vec<u8>, TransportError>>>,
}

impl Transport for FixtureTransport {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
        let replies = self
            .responses
            .get_mut(path)
            .unwrap_or_else(|| panic!("unexpected GET {path}"));
        if replies.len() > 1 {
            replies.pop_front().unwrap()
        } else {
            replies.front().unwrap().clone()
        }
    }
}

impl FixtureTransport {
    fn new(tx_count: u64, funded: u64, spent: u64) -> Self {
        let mut fixture = Self::default();
        fixture.stats(tx_count, funded, spent);
        fixture
    }

    fn reply(&mut self, path: &str, body: Result<Vec<u8>, TransportError>) {
        self.responses
            .entry(path.to_owned())
            .or_default()
            .push_back(body);
    }

    fn json(&mut self, path: &str, body: &impl serde::Serialize) {
        self.reply(path, Ok(serde_json::to_vec(body).unwrap()));
    }

    fn stats(&mut self, tx_count: u64, funded: u64, spent: u64) {
        let mut stats: Value =
            serde_json::from_str(include_str!("fixtures/esplora/script-stats.json")).unwrap();
        stats["chain_stats"] = json!({"tx_count": tx_count, "funded_txo_count": funded,
            "funded_txo_sum": funded * 1000, "spent_txo_count": spent, "spent_txo_sum": spent * 1000});
        self.json(&format!("/scripthash/{SCRIPT_HASH}"), &stats);
    }

    fn page(&mut self, cursor: Option<u8>, transactions: &[Value]) {
        self.json(&page_path(cursor), &transactions);
    }

    fn block_txids(&mut self, height: u8, txids: impl IntoIterator<Item = u8>) {
        self.json(
            &format!("/block/{}/txids", hash(height)),
            &txids.into_iter().map(hash).collect::<Vec<_>>(),
        );
    }

    fn load(self) -> AddressHistory {
        let mut source = Esplora::new(self);
        load_address_history(ADDRESS, CUTOFF, &mut source).unwrap()
    }
}

fn hash(byte: u8) -> String {
    hex::encode([byte; 32])
}

fn page_path(cursor: Option<u8>) -> String {
    let base = format!("/scripthash/{SCRIPT_HASH}/txs/chain");
    cursor.map_or_else(|| base.clone(), |txid| format!("{base}/{}", hash(txid)))
}

fn transactions() -> [Value; 2] {
    serde_json::from_str(include_str!("fixtures/esplora/transactions.json")).unwrap()
}

fn at_block(mut transaction: Value, height: u8) -> Value {
    transaction["status"]["block_height"] = json!(height);
    transaction["status"]["block_hash"] = json!(hash(height));
    transaction
}

fn full_page() -> Vec<Value> {
    let [coinbase, spending] = transactions();
    let mut page = vec![coinbase];
    page.extend((2..=25).map(|id| {
        let mut input_only = spending.clone();
        input_only["txid"] = json!(hash(id));
        input_only["vin"][0]["txid"] = json!(hash(50));
        input_only["vin"][0]["vout"] = json!(id - 2);
        input_only
    }));
    page
}

#[test]
fn missing_batch_responses_leave_the_address_history_incomplete() {
    struct IncompleteBatch(FixtureTransport);

    impl Transport for IncompleteBatch {
        fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
            self.0.get(path)
        }

        fn get_many_cancellable(
            &mut self,
            _paths: &[String],
            _cancelled: &AtomicBool,
            _report: &mut dyn FnMut(Result<Vec<u8>, TransportError>) -> bool,
        ) {
        }
    }

    let mut source = Esplora::new(IncompleteBatch(paginated_fixture()));
    let history = load_address_history(ADDRESS, CUTOFF, &mut source).unwrap();
    assert_eq!(
        history.status,
        HistoryStatus::Interrupted(HistoryIssue::Unavailable)
    );
    assert!(history.outputs.is_empty());
}

#[test]
fn rejects_invalid_and_non_mainnet_addresses_before_contacting_the_source() {
    let mut source = Esplora::new(FixtureTransport::default());
    let cases = [
        ("", MainnetAddressError::InvalidAddress),
        (
            "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb",
            MainnetAddressError::InvalidAddress,
        ),
        (
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqh2y7hd",
            MainnetAddressError::InvalidAddress,
        ),
        (
            "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn",
            MainnetAddressError::WrongNetwork,
        ),
        (
            "tb1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygs9qr5d3",
            MainnetAddressError::WrongNetwork,
        ),
        (
            "bcrt1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsgefjct",
            MainnetAddressError::WrongNetwork,
        ),
    ];
    for (address, expected) in cases {
        assert_eq!(
            load_address_history(address, CUTOFF, &mut source).unwrap_err(),
            expected,
            "{address}"
        );
    }
}

#[test]
fn passes_exact_scripts_for_legacy_and_witness_addresses() {
    #[derive(Default)]
    struct RecordingSource(Vec<Vec<u8>>);

    impl AddressHistorySource for RecordingSource {
        fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            self.0.push(script_pubkey.to_vec());
            AddressHistory {
                cutoff,
                outputs: Vec::new(),
                status: HistoryStatus::CompleteAccordingToSource,
            }
        }
    }

    // Witness vectors from BIP 350, including a two-byte program at version 16.
    let cases = [
        (
            " 1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa\n",
            "76a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac",
        ),
        (
            "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy",
            "a914b472a266d0bd89c13706a4132ccfb16f7c3b9fcb87",
        ),
        (
            "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
            "0014751e76e8199196d454941c45d1b3a323f1433bd6",
        ),
        (
            "bc1qzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsszvapf",
            "00201111111111111111111111111111111111111111111111111111111111111111",
        ),
        (
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
            "512079be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        ),
        ("BC1SW50QGDZ25J", "6002751e"),
    ];
    for (address, expected) in cases {
        let mut source = RecordingSource::default();
        let report = load_address_history(address, CUTOFF, &mut source).unwrap();
        assert_eq!(report.cutoff, CUTOFF);
        assert_eq!(source.0, [hex::decode(expected).unwrap()], "{address}");
    }
}

#[test]
fn reports_an_unsupported_script_lookup_as_a_source_outcome() {
    let mut fixture = FixtureTransport::new(0, 0, 0);
    let path = format!("/scripthash/{SCRIPT_HASH}");
    fixture.responses.remove(&path);
    fixture.reply(&path, Err(TransportError::HttpStatus(404)));

    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Unverifiable(HistoryIssue::HttpStatus(404))
    );
    assert!(report.starting_graph().is_none());
}

fn paginated_fixture() -> FixtureTransport {
    let [coinbase, spending] = transactions();
    let mut fixture = FixtureTransport::new(26, 26, 23);
    fixture.block_txids(100, 1..=24);
    fixture.block_txids(99, [51, 50]);
    let mut page = vec![at_block(coinbase.clone(), 102)];
    page[0]["txid"] = json!(hash(26));
    page[0]["vout"] = json!([page[0]["vout"][0]]);
    page.extend(full_page().into_iter().take(24));
    fixture.page(None, &page);

    let mut funding = spending;
    funding["txid"] = json!(hash(50));
    funding["vin"][0]["txid"] = json!(hash(52));
    funding["vin"][0]["prevout"] = unrelated_prevout(24000);
    funding["vout"] = json!(vec![coinbase["vout"][0].clone(); 23]);
    fixture.page(Some(24), &[at_block(funding, 99)]);
    fixture
}

#[test]
fn paginates_and_passes_only_matching_outputs_at_the_cutoff_to_the_engine() {
    let report = paginated_fixture().load();
    assert_eq!(report.cutoff, CUTOFF);
    assert_eq!(report.status, HistoryStatus::CompleteAccordingToSource);
    let graph = report.starting_graph().unwrap();
    let nodes = graph.nodes();
    assert_eq!(nodes.len(), 25);
    assert!(nodes.iter().all(|node| node.layer == 0 && node.is_root));
    assert_eq!(
        nodes[..2]
            .iter()
            .map(|node| node.output.id.index)
            .collect::<Vec<_>>(),
        [0, 2]
    );
    for node in &nodes[..2] {
        assert_eq!(node.inspection, Inspection::Coinbase);
        assert_eq!(node.output.txid, [1; 32]);
        assert_eq!(node.output.id.transaction.block_hash, [100; 32]);
        assert_eq!(node.output.id.transaction.position, 0);
        let metadata = &node.output.metadata;
        assert_eq!(metadata.value_sat, Some(1_000));
        assert_eq!(metadata.block_time, Some(1_231_122_393));
        assert_eq!(metadata.input_count, Some(1));
        assert_eq!(metadata.output_count, Some(3));
        assert_eq!(metadata.address().unwrap().to_string(), ADDRESS);
    }
    for (index, node) in nodes[2..].iter().enumerate() {
        assert_eq!(node.inspection, Inspection::Pending);
        assert_eq!(node.output.txid, [50; 32]);
        assert_eq!(node.output.id.transaction.block_hash, [99; 32]);
        assert_eq!(node.output.id.transaction.position, 1);
        assert_eq!(node.output.id.index, index as u32);
    }
}

#[test]
fn skips_a_full_page_above_the_cutoff_and_includes_the_cutoff_block() {
    let [coinbase, _] = transactions();
    let mut fixture = FixtureTransport::new(26, 52, 0);
    let newer: Vec<_> = (102..=126)
        .rev()
        .map(|height| {
            let mut transaction = at_block(coinbase.clone(), height);
            transaction["txid"] = json!(hash(height));
            transaction
        })
        .collect();
    fixture.page(None, &newer);
    fixture.page(Some(102), &[at_block(coinbase, 101)]);
    fixture.block_txids(101, [1]);

    struct GrowsDuringPagination(FixtureTransport);

    impl Transport for GrowsDuringPagination {
        fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
            if path == page_path(Some(102)) {
                // A new payment above the cutoff arrives after the first page.
                let stats_path = format!("/scripthash/{SCRIPT_HASH}");
                self.0.responses.remove(&stats_path);
                self.0.stats(27, 53, 0);
            }
            self.0.get(path)
        }
    }

    let mut source = Esplora::new(GrowsDuringPagination(fixture));
    let report = load_address_history(ADDRESS, CUTOFF, &mut source).unwrap();
    assert_eq!(report.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(report.outputs.len(), 2);
    assert!(report.outputs.iter().all(
        |output| output.block_height == 101 && output.id.transaction.block_hash == CUTOFF.hash
    ));
}

#[test]
fn cancels_an_in_flight_page_and_retries_from_the_original_cutoff() {
    const TIMEOUT: Duration = Duration::from_secs(5);

    struct BlockingPage {
        fixture: FixtureTransport,
        started: Option<mpsc::Sender<()>>,
    }

    impl Transport for BlockingPage {
        fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
            self.fixture.get(path)
        }

        fn get_cancellable(
            &mut self,
            path: &str,
            cancelled: &AtomicBool,
        ) -> Result<Vec<u8>, TransportError> {
            assert!(!cancelled.load(Ordering::Relaxed), "unexpected GET {path}");
            if path.ends_with("/txids") {
                assert!(self.started.is_none(), "block lookup before the final page");
            }
            if path == page_path(Some(24))
                && let Some(started) = self.started.take()
            {
                started.send(()).unwrap();
                let deadline = Instant::now() + TIMEOUT;
                while !cancelled.load(Ordering::Relaxed) {
                    assert!(Instant::now() < deadline, "transport was not cancelled");
                    thread::park_timeout(Duration::from_millis(1));
                }
                return Err(TransportError::Cancelled);
            }
            self.get(path)
        }
    }

    let (started, in_flight) = mpsc::channel();
    let (send_progress, progress) = mpsc::channel();
    let mut source = Esplora::new(BlockingPage {
        fixture: paginated_fixture(),
        started: Some(started),
    });
    let script = ADDRESS
        .parse::<bitcoin::Address<_>>()
        .unwrap()
        .require_network(bitcoin::Network::Bitcoin)
        .unwrap()
        .script_pubkey();
    let cancelled = AtomicBool::new(false);
    let first_page = HistoryProgress {
        verified_pages: 1,
        starting_outputs: 2,
        block_lists: Some(BlockListProgress {
            loaded: 1,
            total: 2,
        }),
    };
    let partial = thread::scope(|scope| {
        let worker = scope.spawn(|| {
            source.history_cancellable(script.as_bytes(), CUTOFF, &cancelled, &mut |update| {
                send_progress.send(update).unwrap();
            })
        });
        in_flight.recv_timeout(TIMEOUT).unwrap();
        assert!(matches!(
            progress.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        cancelled.store(true, Ordering::Relaxed);
        worker.join().unwrap()
    });
    assert!(matches!(
        progress.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    assert_eq!(
        partial.status,
        HistoryStatus::Interrupted(HistoryIssue::Cancelled)
    );
    assert_eq!(partial.cutoff, CUTOFF);
    assert!(partial.outputs.is_empty());
    assert!(partial.starting_graph().is_none());

    let mut retry_progress = Vec::new();
    let retry = source.history_cancellable(
        script.as_bytes(),
        CUTOFF,
        &AtomicBool::new(false),
        &mut |update| {
            retry_progress.push(update);
        },
    );
    let uninterrupted = paginated_fixture().load();
    assert_eq!(retry.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(retry.cutoff, CUTOFF);
    assert_eq!(retry.outputs, uninterrupted.outputs);
    assert_eq!(
        retry_progress,
        [
            HistoryProgress {
                verified_pages: 0,
                starting_outputs: 0,
                block_lists: Some(BlockListProgress {
                    loaded: 0,
                    total: 2
                }),
            },
            HistoryProgress {
                verified_pages: 0,
                starting_outputs: 2,
                block_lists: Some(BlockListProgress {
                    loaded: 1,
                    total: 2
                }),
            },
            first_page,
            HistoryProgress {
                starting_outputs: 25,
                block_lists: Some(BlockListProgress {
                    loaded: 2,
                    total: 2
                }),
                ..first_page
            },
            HistoryProgress {
                verified_pages: 2,
                starting_outputs: 25,
                block_lists: Some(BlockListProgress {
                    loaded: 2,
                    total: 2
                }),
            }
        ]
    );
}

#[test]
fn derives_a_non_coinbase_position_from_the_ordered_block_txids() {
    let [coinbase, mut payment] = transactions();
    payment["vout"] = json!([coinbase["vout"][0]]);
    payment["vin"][0]["txid"] = json!(hash(50));
    payment["vin"][0]["prevout"] = unrelated_prevout(2000);
    let mut fixture = FixtureTransport::new(2, 3, 0);
    fixture.block_txids(101, [1, 2]);
    fixture.page(None, &[at_block(payment, 101), at_block(coinbase, 101)]);

    let report = fixture.load();
    assert_eq!(report.status, HistoryStatus::CompleteAccordingToSource);
    let graph = report.starting_graph().unwrap();
    let node = &graph.nodes()[0];
    assert_eq!(node.inspection, Inspection::Pending);
    assert_eq!(node.output.id.transaction.position, 1);
    assert_eq!(graph.next_layer(), Some(0));
}

fn unrelated_prevout(value: u64) -> Value {
    json!({"scriptpubkey": "51", "scriptpubkey_asm": "OP_PUSHNUM_1", "scriptpubkey_type": "unknown", "value": value})
}

#[test]
fn interrupted_pagination_keeps_verified_outputs_without_opening_the_graph() {
    let mut fixture = FixtureTransport::new(26, 2, 25);
    fixture.block_txids(100, 1..=25);
    fixture.page(None, &full_page());
    fixture.reply(&page_path(Some(25)), Err(TransportError::Unavailable));

    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Interrupted(HistoryIssue::Unavailable)
    );
    assert_eq!(report.outputs.len(), 2);
    assert!(report.starting_graph().is_none());
}

#[test]
fn stops_before_block_lookups_when_pagination_is_throttled_or_unavailable() {
    for status in [429, 503] {
        let mut fixture = FixtureTransport::new(26, 2, 25);
        fixture.page(None, &full_page());
        fixture.reply(
            &page_path(Some(25)),
            Err(TransportError::HttpStatus(status)),
        );

        let report = fixture.load();
        assert_eq!(
            report.status,
            HistoryStatus::Interrupted(HistoryIssue::HttpStatus(status))
        );
        assert!(report.outputs.is_empty());
    }
}

#[test]
fn a_short_page_cannot_hide_missing_history() {
    let mut fixture = FixtureTransport::new(1, 2, 0);
    fixture.page(None, &[]);
    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch)
    );
    assert!(report.outputs.is_empty());
    assert!(report.starting_graph().is_none());
}

#[test]
fn corroborated_zero_history_opens_an_empty_graph() {
    let mut fixture = FixtureTransport::new(0, 0, 0);
    fixture.page(None, &[]);
    let report = fixture.load();
    assert_eq!(report.status, HistoryStatus::CompleteAccordingToSource);
    assert!(report.starting_graph().unwrap().nodes().is_empty());
}

#[test]
fn changing_chain_stats_prevent_a_coverage_claim() {
    let mut fixture = FixtureTransport::new(0, 0, 0);
    fixture.page(None, &[]);
    fixture.stats(1, 1, 0);
    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch)
    );
    assert!(report.starting_graph().is_none());
}

#[test]
fn rejects_replayed_history_pages() {
    let mut fixture = FixtureTransport::new(26, 2, 25);
    fixture.block_txids(100, 1..=25);
    let page = full_page();
    fixture.page(None, &page);
    fixture.page(Some(25), &page);

    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Unverifiable(HistoryIssue::InconsistentHistory)
    );
    assert_eq!(report.outputs.len(), 2);
    assert!(report.starting_graph().is_none());
}

#[test]
fn keeps_equal_txids_distinct_when_each_block_occurrence_is_known() {
    let [coinbase, _] = transactions();
    let mut fixture = FixtureTransport::new(2, 4, 0);
    fixture.block_txids(100, [1]);
    fixture.block_txids(99, [1]);
    fixture.page(None, &[coinbase.clone(), at_block(coinbase, 99)]);

    let report = fixture.load();
    assert_eq!(report.status, HistoryStatus::CompleteAccordingToSource);
    let graph = report.starting_graph().unwrap();
    assert_eq!(graph.nodes().len(), 4);
    let first = &graph.nodes()[0].output;
    let second = &graph.nodes()[2].output;
    assert_eq!(first.txid, second.txid);
    assert_ne!(first.id, second.id);
    assert!(first.metadata.transaction_pattern.is_none());
    assert!(second.metadata.transaction_pattern.is_none());
    assert_eq!(graph.statistics().root_spend_counts.unknown, 4);
}

#[test]
fn refuses_ambiguous_txid_only_cursor_but_keeps_the_two_occurrences() {
    let [coinbase, _] = transactions();
    let mut fixture = FixtureTransport::new(25, 4, 23);
    fixture.block_txids(100, 1..=24);
    fixture.block_txids(99, [1]);
    let mut page = full_page();
    page[24] = at_block(coinbase, 99);
    fixture.page(None, &page);

    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Unverifiable(HistoryIssue::AmbiguousCursor)
    );
    assert_eq!(report.outputs.len(), 4);
    assert!(report.starting_graph().is_none());
}

#[test]
fn identifies_input_only_spends_without_tracing_and_ignores_spends_above_the_cutoff() {
    let [coinbase, spending] = transactions();
    let mut later_spend = at_block(spending.clone(), 102);
    later_spend["txid"] = json!(hash(3));
    later_spend["vin"][0]["vout"] = json!(2);
    let mut fixture = FixtureTransport::new(3, 2, 2);
    fixture.block_txids(100, [1, 2]);
    fixture.page(None, &[later_spend, spending, coinbase]);

    let graph = fixture.load().starting_graph().unwrap();
    assert_eq!(graph.statistics().edges, 0);
    assert_eq!(graph.nodes()[0].spend_status, SpendStatus::Spent);
    assert_eq!(graph.nodes()[1].spend_status, SpendStatus::Unspent);
}

#[test]
fn checks_same_block_order_when_the_spending_transaction_and_output_span_pages() {
    let [coinbase, spending] = transactions();
    let mut page = full_page();
    page[0] = spending;
    page[0]["txid"] = json!(hash(26));
    let mut fixture = FixtureTransport::new(26, 2, 25);
    fixture.block_txids(100, 1..=26);
    fixture.page(None, &page);
    fixture.page(Some(25), &[coinbase]);

    let graph = fixture.load().starting_graph().unwrap();
    assert_eq!(graph.nodes()[0].spend_status, SpendStatus::Spent);
    assert_eq!(graph.nodes()[1].spend_status, SpendStatus::Unspent);
}

#[test]
fn retains_proven_spends_when_address_history_stops_mid_scan() {
    let [_, spending] = transactions();
    let mut page = full_page();
    page[1] = spending;
    let mut fixture = FixtureTransport::new(26, 2, 25);
    fixture.block_txids(100, 1..=25);
    fixture.page(None, &page);
    fixture.reply(&page_path(Some(25)), Err(TransportError::Unavailable));

    let history = fixture.load();
    assert_eq!(
        history.status,
        HistoryStatus::Interrupted(HistoryIssue::Unavailable)
    );
    assert_eq!(
        history.outputs[0].metadata.history_spend_status,
        SpendStatus::Spent
    );
    assert_eq!(
        history.outputs[1].metadata.history_spend_status,
        SpendStatus::Unknown
    );
}

#[test]
fn leaves_contradictory_spends_and_unreadable_references_unknown() {
    let [coinbase, mut spending] = transactions();
    spending["vin"][0]["prevout"]["value"] = json!(999);
    let mut fixture = FixtureTransport::new(2, 2, 1);
    fixture.block_txids(100, [1, 2]);
    fixture.page(None, &[spending.clone(), coinbase.clone()]);

    let graph = fixture.clone().load().starting_graph().unwrap();
    assert_eq!(graph.nodes()[0].spend_status, SpendStatus::Unknown);
    assert_eq!(graph.nodes()[1].spend_status, SpendStatus::Unspent);

    let mut unreadable = spending["vin"][0].clone();
    unreadable["vout"] = Value::Null;
    spending["vin"][0]["prevout"]["value"] = json!(1000);
    spending["vin"].as_array_mut().unwrap().push(unreadable);
    fixture.responses.remove(&page_path(None));
    fixture.page(None, &[spending, coinbase]);
    let graph = fixture.load().starting_graph().unwrap();
    assert_eq!(graph.nodes()[0].spend_status, SpendStatus::Spent);
    assert_eq!(graph.nodes()[1].spend_status, SpendStatus::Unknown);
}
