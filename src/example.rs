use std::sync::{Arc, atomic::AtomicBool};

use bitcoin::{
    Address, Amount, Network, ScriptBuf, Sequence, Transaction, TxIn, TxOut, Txid, Witness,
    absolute, hashes::Hash, script::Builder, transaction,
};
use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, AnalysisHistorySource, ChainCutoff,
    HistoricalTransaction, HistoryError, HistoryIssue, HistoryStatus, OpenReason, OutPoint, Output,
    OutputId, OutputMetadata, Source, TransactionIdentity,
    transaction_pattern::{self, TransactionPattern},
};

pub(crate) const ADDRESS: &str = "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0";
pub(crate) const PATTERN_ADDRESS: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
const COINBASE_HEIGHT: u32 = 840_000;
const COINBASE_TIME: u32 = 1_713_571_767;
pub(crate) const CUTOFF: ChainCutoff = ChainCutoff {
    height: COINBASE_HEIGHT + 101,
    hash: [3; 32],
};

pub(crate) struct ExampleSource {
    transactions: Vec<ExampleTransaction>,
}

struct ExampleTransaction {
    identity: TransactionIdentity,
    tx: Transaction,
    pattern: Option<Arc<TransactionPattern>>,
}

impl ExampleTransaction {
    fn new(tx: Transaction, block_height: u32, block_hash: [u8; 32], position: u32) -> Self {
        Self {
            identity: TransactionIdentity {
                occurrence: HistoricalTransaction {
                    block_hash,
                    position,
                },
                block_height,
                txid: txid_bytes(tx.compute_txid()),
            },
            pattern: transaction_pattern::classify(tx.is_coinbase(), tx.input.len(), &tx.output)
                .map(Arc::new),
            tx,
        }
    }

    fn output(&self, index: u32) -> Option<Output> {
        let output = self.tx.output.get(index as usize)?;
        let TransactionIdentity {
            occurrence,
            txid,
            block_height,
        } = self.identity;
        Some(Output {
            id: OutputId {
                transaction: occurrence,
                index,
            },
            txid,
            block_height,
            coinbase: self.tx.is_coinbase(),
            metadata: OutputMetadata {
                value_sat: Some(output.value.to_sat()),
                script_pubkey: Some(output.script_pubkey.clone()),
                block_time: Some(COINBASE_TIME + (block_height - COINBASE_HEIGHT) * 600),
                input_count: Some(self.tx.input.len()),
                output_count: Some(self.tx.output.len()),
                transaction_pattern: self.pattern.clone(),
                ..OutputMetadata::default()
            },
        })
    }
}

impl Default for ExampleSource {
    fn default() -> Self {
        let root_script = example_script(ADDRESS);
        let true_script = Builder::new().push_int(1).into_script();
        let witness_script = true_script.to_p2wsh();
        let coinbase = coinbase_transaction(
            COINBASE_HEIGHT,
            vec![tx_out(312_500_000, witness_script.clone())],
        );
        let spend_witness = Witness::from_slice(&[true_script.as_bytes()]);
        let split = transaction(
            vec![spend(&coinbase, 0, spend_witness.clone())],
            vec![
                tx_out(200_000_000, witness_script),
                tx_out(112_490_000, true_script),
            ],
        );
        let roots = transaction(
            vec![
                spend(&split, 0, spend_witness),
                spend(&split, 1, Witness::new()),
            ],
            vec![
                tx_out(150_000_000, root_script.clone()),
                tx_out(162_480_000, root_script),
            ],
        );
        let mut transactions = vec![
            ExampleTransaction::new(coinbase, COINBASE_HEIGHT, [1; 32], 0),
            ExampleTransaction::new(split, CUTOFF.height - 1, [2; 32], 1),
            ExampleTransaction::new(roots, CUTOFF.height, CUTOFF.hash, 1),
        ];
        append_pattern_examples(&mut transactions);
        Self { transactions }
    }
}

fn transaction(input: Vec<TxIn>, output: Vec<TxOut>) -> Transaction {
    Transaction {
        version: transaction::Version::TWO,
        lock_time: absolute::LockTime::ZERO,
        input,
        output,
    }
}

fn tx_out(value_sat: u64, script_pubkey: ScriptBuf) -> TxOut {
    TxOut {
        value: Amount::from_sat(value_sat),
        script_pubkey,
    }
}

fn spend(parent: &Transaction, vout: u32, witness: Witness) -> TxIn {
    TxIn {
        previous_output: bitcoin::OutPoint::new(parent.compute_txid(), vout),
        script_sig: ScriptBuf::new(),
        sequence: Sequence::MAX,
        witness,
    }
}

fn txid_bytes(txid: Txid) -> [u8; 32] {
    let mut bytes = txid.to_byte_array();
    bytes.reverse();
    bytes
}

fn example_script(address: &str) -> ScriptBuf {
    address
        .parse::<Address<_>>()
        .expect("valid example address")
        .require_network(Network::Bitcoin)
        .expect("Mainnet example address")
        .script_pubkey()
}

fn coinbase_transaction(height: u32, outputs: Vec<TxOut>) -> Transaction {
    transaction(
        vec![TxIn {
            script_sig: Builder::new().push_int(i64::from(height)).into_script(),
            ..TxIn::default()
        }],
        outputs,
    )
}

fn append_pattern_examples(transactions: &mut Vec<ExampleTransaction>) {
    let target = example_script(PATTERN_ADDRESS);
    let data = || tx_out(0, ScriptBuf::new_op_return([]));
    let payments = |count: i64| {
        (0..count)
            .map(|i| {
                let script = if i == 0 {
                    target.clone()
                } else {
                    Builder::new().push_int(i).into_script().to_p2wsh()
                };
                tx_out(100_000 + i as u64, script)
            })
            .collect::<Vec<_>>()
    };
    let mut batch = payments(10);
    batch[1].script_pubkey = target.clone();
    batch.push(data());
    let mut equal = payments(5);
    for output in &mut equal {
        output.value = Amount::from_sat(100_000);
    }
    let cases = [
        (1, payments(3)),
        (2, batch),
        (6, payments(1)),
        (10, payments(1)),
        (6, payments(2)),
        (1, equal.clone()),
        (5, equal),
        (6, payments(3)),
        (1, vec![tx_out(100_000, target), data()]),
    ];
    // Each case spends its own mature outputs, paying a fixed fee.
    let mut funding = Vec::new();
    for (count, outputs) in &cases {
        let total = outputs.iter().map(|o| o.value.to_sat()).sum::<u64>() + 10_000;
        for index in 0..*count {
            let amount = total / count + if index == 0 { total % count } else { 0 };
            funding.push(tx_out(amount, Builder::new().push_int(1).into_script()));
        }
    }
    let height = COINBASE_HEIGHT + 1;
    let parent = coinbase_transaction(height, funding);
    let mut next = 0;
    for (offset, (count, outputs)) in cases.into_iter().enumerate() {
        let inputs = (0..count)
            .map(|_| {
                let input = spend(&parent, next, Witness::new());
                next += 1;
                input
            })
            .collect();
        transactions.push(ExampleTransaction::new(
            transaction(inputs, outputs),
            CUTOFF.height,
            CUTOFF.hash,
            offset as u32 + 2,
        ));
    }
    transactions.push(ExampleTransaction::new(parent, height, [4; 32], 0));
}

impl ExampleSource {
    fn spender(&self, identity: TransactionIdentity) -> Option<&Transaction> {
        self.transactions
            .iter()
            .find(|entry| entry.identity == identity && !entry.tx.is_coinbase())
            .map(|entry| &entry.tx)
    }
}

#[cfg(test)]
pub(crate) fn graph() -> bitcoin_genealogy_explorer::Ancestry {
    let source = ExampleSource::default();
    bitcoin_genealogy_explorer::Ancestry::new(
        (0..2).filter_map(|index| source.transactions[2].output(index)),
    )
}

impl Source for ExampleSource {
    fn inputs(
        &mut self,
        transaction: TransactionIdentity,
        _cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
    ) -> Result<Vec<OutPoint>, OpenReason> {
        let spender = self.spender(transaction).ok_or(OpenReason::Unavailable)?;
        Ok(spender
            .input
            .iter()
            .map(|input| OutPoint {
                txid: txid_bytes(input.previous_output.txid),
                index: input.previous_output.vout,
            })
            .collect())
    }

    fn resolve(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
        _cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
    ) -> Result<Output, OpenReason> {
        let actual = self
            .spender(spending)
            .ok_or(OpenReason::Unavailable)?
            .input
            .get(input_index)
            .ok_or(OpenReason::Unavailable)?
            .previous_output;
        if previous.txid != txid_bytes(actual.txid) || previous.index != actual.vout {
            return Err(OpenReason::Inconsistent);
        }
        self.transactions
            .iter()
            .find(|parent| parent.identity.txid == previous.txid)
            .and_then(|parent| parent.output(previous.index))
            .ok_or(OpenReason::Unavailable)
    }
}

impl AddressHistorySource for ExampleSource {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        let mut outputs = Vec::new();
        let status = if cutoff == CUTOFF
            && [ADDRESS, PATTERN_ADDRESS]
                .iter()
                .any(|address| example_script(address).as_bytes() == script_pubkey)
        {
            for entry in &self.transactions {
                for (index, output) in entry.tx.output.iter().enumerate() {
                    if output.script_pubkey.as_bytes() == script_pubkey {
                        outputs.push(entry.output(index as u32).expect("existing output"));
                    }
                }
            }
            for output in &mut outputs {
                output.metadata.history_spend_status =
                    bitcoin_genealogy_explorer::SpendStatus::Unspent;
            }
            HistoryStatus::CompleteAccordingToSource
        } else {
            HistoryStatus::Unverifiable(HistoryIssue::Unavailable)
        };
        AddressHistory {
            cutoff,
            outputs,
            status,
        }
    }
}

impl AnalysisHistorySource for ExampleSource {
    fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryError> {
        Ok(CUTOFF)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bitcoin::blockdata::constants::COINBASE_MATURITY;

    use super::*;

    fn trace_layer(
        analysis: &mut bitcoin_genealogy_explorer::Analysis,
        layer: usize,
        source: &mut impl Source,
    ) -> bool {
        analysis.trace_layer_with_updates(layer, source, &AtomicBool::new(false), |_| {})
    }

    #[test]
    fn pattern_examples_cover_all_visible_kinds_and_trace_to_mature_coinbase_outputs() {
        use bitcoin_genealogy_explorer::{
            Analysis, transaction_pattern::TransactionPatternKind::*,
        };

        let mut analysis =
            Analysis::load(PATTERN_ADDRESS, CUTOFF, &mut ExampleSource::default()).unwrap();
        let roots = analysis.graph().nodes();
        let patterns: Vec<_> = roots
            .iter()
            .map(|node| node.output.metadata.transaction_pattern.as_ref().unwrap())
            .collect();
        assert_eq!(
            patterns
                .iter()
                .map(|pattern| pattern.visible_kind().unwrap())
                .collect::<Vec<_>>(),
            [
                MultiplePayment,
                BatchPayment,
                BatchPayment,
                SmallConsolidation,
                Consolidation,
                ManyInputPayment,
                Split,
                EqualAmounts,
                Complex,
                DataOutput
            ]
        );
        assert!(Arc::ptr_eq(patterns[1], patterns[2]));
        assert_eq!(patterns[1].features.op_return_count, 1);
        assert_eq!(patterns[1].features.output_count, 11);
        assert_eq!(patterns[1].features.relevant_output_count, 10);
        assert!(trace_layer(&mut analysis, 0, &mut ExampleSource::default()));
        assert!(analysis.graph().paths_complete());
        assert_eq!(analysis.statistics().edges, 40);
        assert_eq!(analysis.statistics().coinbase_outputs, 38);
        for node in &analysis.graph().nodes()[10..] {
            assert!(node.output.coinbase);
            assert!(node.output.metadata.transaction_pattern.is_none());
            assert!(CUTOFF.height - node.output.block_height >= COINBASE_MATURITY);
        }
    }

    #[test]
    fn reference_graph_statistics_follow_the_committed_layers() {
        use bitcoin_genealogy_explorer::{Analysis, CoinbaseDistribution, GraphStatistics};

        let mut source = ExampleSource::default();
        let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut source).unwrap();
        let roots = GraphStatistics {
            root_outputs: 2,
            root_spend_counts: bitcoin_genealogy_explorer::RootSpendCounts {
                unspent: 2,
                ..Default::default()
            },
            received_sat: Some(312_480_000),
            unspent_sat: Some(312_480_000),
            outputs: 2,
            transactions: 1,
            addresses: 1,
            edges: 0,
            inspected: 0,
            pending: 2,
            unresolved: 0,
            open_inputs: 0,
            coinbase_outputs: 0,
            coinbase_transactions: 0,
            coinbase_blocks: 0,
            deepest_layer: Some(0),
        };
        assert_eq!(*analysis.statistics(), roots);
        assert_eq!(
            *analysis.coinbase_distribution(),
            CoinbaseDistribution::default()
        );

        assert!(trace_layer(&mut analysis, 0, &mut source));
        assert_eq!(
            *analysis.statistics(),
            GraphStatistics {
                outputs: 4,
                transactions: 2,
                addresses: 2,
                edges: 4,
                inspected: 2,
                deepest_layer: Some(1),
                ..roots
            }
        );
        assert_eq!(
            *analysis.coinbase_distribution(),
            CoinbaseDistribution::default()
        );

        assert!(trace_layer(&mut analysis, 1, &mut source));
        assert_eq!(
            *analysis.statistics(),
            GraphStatistics {
                outputs: 5,
                transactions: 3,
                addresses: 2,
                edges: 6,
                inspected: 4,
                pending: 0,
                coinbase_outputs: 1,
                coinbase_transactions: 1,
                coinbase_blocks: 1,
                deepest_layer: Some(2),
                ..roots
            }
        );
        assert_eq!(
            *analysis.coinbase_distribution(),
            CoinbaseDistribution {
                by_utc_year: [(2024, 1)].into(),
                unknown_year: 0,
                by_epoch_start: [(840_000, 1)].into(),
            }
        );
    }

    #[test]
    fn reference_graph_counts_paths_from_both_starting_outputs() {
        let mut graph = graph();
        let mut source = ExampleSource::default();
        graph.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |_| {});
        graph.trace_layer_with_updates(1, &mut source, &AtomicBool::new(false), |_| {});
        assert!(graph.paths_complete());
        assert_eq!(graph.shared_ancestors(), [false, false, true, true, true]);

        let coinbase = graph
            .nodes()
            .iter()
            .position(|node| node.output.coinbase)
            .unwrap();
        let paths = graph.path_statistics(coinbase).unwrap();
        assert_eq!(paths.count, 4_u32.into());
        assert_eq!((paths.shortest, paths.longest), (2, 2));
        assert_eq!(paths.roots.len(), 2);
        for (index, root) in paths.roots.iter().enumerate() {
            assert_eq!(root.node_index, index);
            assert_eq!(root.count, 2_u32.into());
            assert_eq!((root.shortest, root.longest), (2, 2));

            let own_paths = graph.path_statistics(index).unwrap();
            assert_eq!(own_paths.count, 1_u32.into());
            assert_eq!((own_paths.shortest, own_paths.longest), (0, 0));
            assert_eq!(own_paths.roots.len(), 1);
            assert_eq!(own_paths.roots[0].node_index, index);
        }
    }

    #[test]
    fn fixture_spends_each_mature_outpoint_once_and_conserves_value() {
        let source = ExampleSource::default();
        let [coinbase, split, roots] = [0, 1, 2].map(|i| &source.transactions[i].tx);
        assert!(coinbase.is_coinbase());
        assert!((2..=100).contains(&coinbase.input[0].script_sig.len()));
        assert_eq!(coinbase.output[0].value.to_sat(), 312_500_000);
        assert_eq!(split.output.len(), 2);
        assert_eq!(roots.output.len(), 2);
        assert_eq!(roots.output[0].script_pubkey, roots.output[1].script_pubkey);
        assert!(roots.output[0].script_pubkey.is_p2tr());

        let mut spent = HashSet::new();
        for (slot, transaction) in source
            .transactions
            .iter()
            .take(3)
            .map(|entry| &entry.tx)
            .enumerate()
            .skip(1)
        {
            let parent = &source.transactions[slot - 1].tx;
            let mut input_sat = 0;
            assert_eq!(transaction.input.len(), parent.output.len());
            for input in &transaction.input {
                let outpoint = input.previous_output;
                assert_eq!(outpoint.txid, parent.compute_txid());
                assert!(spent.insert(outpoint));
                if parent.is_coinbase() {
                    assert!(
                        source.transactions[slot].identity.block_height
                            - source.transactions[slot - 1].identity.block_height
                            >= COINBASE_MATURITY
                    );
                }
                let previous = &parent.output[outpoint.vout as usize];
                assert!(input.script_sig.is_empty());
                if previous.script_pubkey.is_p2wsh() {
                    assert_eq!(input.witness.len(), 1);
                    let witness_script =
                        ScriptBuf::from_bytes(input.witness.last().unwrap().to_vec());
                    assert_eq!(witness_script.as_bytes(), &[0x51]);
                    assert_eq!(witness_script.to_p2wsh(), previous.script_pubkey);
                } else {
                    assert_eq!(previous.script_pubkey.as_bytes(), &[0x51]);
                    assert!(input.witness.is_empty());
                }
                input_sat += previous.value.to_sat();
            }
            let output_sat: u64 = transaction
                .output
                .iter()
                .map(|output| output.value.to_sat())
                .sum();
            assert_eq!(input_sat - output_sat, 10_000);
        }
    }
}
