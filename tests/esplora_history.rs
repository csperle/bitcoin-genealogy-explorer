use std::collections::{HashMap, VecDeque};

use bitcoin_genealogy_explorer::esplora::{Esplora, Transport, TransportError};
use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, ChainCutoff, HistoryIssue, HistoryStatus, Inspection,
};
use serde_json::{Value, json};

const SCRIPT_HASH: &str = "d6e232ee36e1356d2b73afe9d4e19fc2bf63e47114e49fead5a0ca5f52675d02";
const CUTOFF: ChainCutoff = ChainCutoff {
    height: 101,
    hash: [101; 32],
};
const TIP: u8 = 103;

#[derive(Default)]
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
        fixture.block_height(101);
        fixture.reply("/blocks/tip/hash", Ok(hash(TIP).into_bytes()));
        fixture.json(
            &format!("/block/{}/status", hash(TIP)),
            &json!({ "in_best_chain": true, "height": TIP }),
        );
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

    fn block_height(&mut self, height: u8) {
        self.reply(
            &format!("/block-height/{height}"),
            Ok(hash(height).into_bytes()),
        );
    }

    fn block_txids(&mut self, height: u8, txids: impl IntoIterator<Item = u8>) {
        self.json(
            &format!("/block/{}/txids", hash(height)),
            &txids.into_iter().map(hash).collect::<Vec<_>>(),
        );
    }

    fn load(self) -> AddressHistory {
        let script = hex::decode(format!("5220{}", "11".repeat(32))).unwrap();
        let mut source = Esplora::new(self);
        let source: &mut dyn AddressHistorySource = &mut source;
        source.history(&script, CUTOFF)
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
fn paginates_and_passes_only_matching_outputs_at_the_cutoff_to_the_engine() {
    let [coinbase, spending] = transactions();
    let mut fixture = FixtureTransport::new(26, 26, 23);
    fixture.block_height(100);
    fixture.block_height(102);
    fixture.block_txids(100, 1..=24);
    fixture.block_txids(99, [51, 50]);
    fixture.block_height(99);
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

    let report = fixture.load();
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
    fixture.block_height(100);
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
    fixture.block_height(100);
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
fn reorg_during_the_second_page_keeps_previous_outputs_and_discards_late_ones() {
    let [coinbase, _] = transactions();
    let mut fixture = FixtureTransport::new(26, 4, 24);
    fixture.block_height(100);
    fixture.block_height(99);
    fixture.block_txids(100, 1..=25);
    fixture.block_txids(99, [1]);
    fixture.page(None, &full_page());
    fixture.page(Some(25), &[at_block(coinbase, 99)]);
    for _ in 0..2 {
        fixture.block_height(101);
    }
    fixture.reply("/block-height/101", Ok(hash(200).into_bytes()));

    let report = fixture.load();
    assert_eq!(report.status, HistoryStatus::Superseded);
    assert_eq!(report.outputs.len(), 2);
    assert!(
        report
            .outputs
            .iter()
            .all(|output| output.block_height == 100)
    );
    assert!(report.starting_graph().is_none());
}

#[test]
fn reorg_above_the_cutoff_blocks_coverage_even_for_empty_history() {
    let mut fixture = FixtureTransport::new(0, 0, 0);
    fixture.page(None, &[]);
    let path = format!("/block/{}/status", hash(TIP));
    fixture.responses.remove(&path);
    fixture.json(&path, &json!({ "in_best_chain": false }));

    let report = fixture.load();
    assert_eq!(
        report.status,
        HistoryStatus::Unverifiable(HistoryIssue::ChainChangedAboveCutoff)
    );
    assert!(report.starting_graph().is_none());
}

#[test]
fn keeps_equal_txids_distinct_when_each_block_occurrence_is_known() {
    let [coinbase, _] = transactions();
    let mut fixture = FixtureTransport::new(2, 4, 0);
    fixture.block_height(100);
    fixture.block_height(99);
    fixture.block_txids(100, [1]);
    fixture.block_txids(99, [1]);
    fixture.page(None, &[coinbase.clone(), at_block(coinbase, 99)]);

    let report = fixture.load();
    assert_eq!(report.status, HistoryStatus::CompleteAccordingToSource);
    let graph = report.starting_graph().unwrap();
    assert_eq!(graph.nodes().len(), 4);
    let first = graph.nodes()[0].output;
    let second = graph.nodes()[2].output;
    assert_eq!(first.txid, second.txid);
    assert_ne!(first.id, second.id);
}

#[test]
fn refuses_ambiguous_txid_only_cursor_but_keeps_the_two_occurrences() {
    let [coinbase, _] = transactions();
    let mut fixture = FixtureTransport::new(25, 4, 23);
    fixture.block_height(100);
    fixture.block_height(99);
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
