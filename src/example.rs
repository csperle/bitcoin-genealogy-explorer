use std::sync::atomic::AtomicBool;

use bitcoin::{
    Address, Amount, Network, ScriptBuf, Sequence, Transaction, TxIn, TxOut, Txid, Witness,
    absolute, hashes::Hash, script::Builder, transaction,
};
use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, AnalysisHistorySource, ChainCutoff,
    HistoricalTransaction, HistoryIssue, HistoryStatus, OpenReason, OutPoint, Output, OutputId,
    OutputMetadata, Source, TransactionIdentity,
};

pub(crate) const ADDRESS: &str = "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0";
const COINBASE_HEIGHT: u32 = 840_000;
const COINBASE_TIME: u32 = 1_713_571_767;
pub(crate) const CUTOFF: ChainCutoff = ChainCutoff {
    height: COINBASE_HEIGHT + 101,
    hash: [3; 32],
};

pub(crate) struct ExampleSource {
    transactions: [Transaction; 3],
}

impl Default for ExampleSource {
    fn default() -> Self {
        let root_script = ADDRESS
            .parse::<Address<_>>()
            .expect("the example address must be valid")
            .require_network(Network::Bitcoin)
            .expect("the example address must be on Mainnet")
            .script_pubkey();
        let true_script = Builder::new().push_int(1).into_script();
        let witness_script = true_script.to_p2wsh();
        let coinbase = transaction(
            vec![TxIn {
                script_sig: Builder::new()
                    .push_int(i64::from(COINBASE_HEIGHT))
                    .into_script(),
                ..TxIn::default()
            }],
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
        Self {
            transactions: [coinbase, split, roots],
        }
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

// The containing blocks are synthetic. Transaction IDs and inputs come from the transactions.
fn occurrence(slot: usize) -> HistoricalTransaction {
    HistoricalTransaction {
        block_hash: [slot as u8 + 1; 32],
        position: u32::from(slot != 0),
    }
}

fn block_height(slot: usize) -> u32 {
    [COINBASE_HEIGHT, CUTOFF.height - 1, CUTOFF.height][slot]
}

impl ExampleSource {
    fn spending_slot(&self, identity: TransactionIdentity) -> Option<usize> {
        (1..self.transactions.len()).find(|&slot| {
            occurrence(slot) == identity.occurrence
                && block_height(slot) == identity.block_height
                && txid_bytes(self.transactions[slot].compute_txid()) == identity.txid
        })
    }

    fn output(&self, slot: usize, index: u32) -> Option<Output> {
        let transaction = &self.transactions[slot];
        let output = transaction.output.get(index as usize)?;
        Some(Output {
            id: OutputId {
                transaction: occurrence(slot),
                index,
            },
            txid: txid_bytes(transaction.compute_txid()),
            block_height: block_height(slot),
            coinbase: transaction.is_coinbase(),
            metadata: OutputMetadata {
                value_sat: Some(output.value.to_sat()),
                script_pubkey: Some(output.script_pubkey.clone()),
                block_time: Some(COINBASE_TIME + (block_height(slot) - COINBASE_HEIGHT) * 600),
                input_count: Some(transaction.input.len()),
                output_count: Some(transaction.output.len()),
                ..OutputMetadata::default()
            },
        })
    }
}

#[cfg(test)]
pub(crate) fn graph() -> bitcoin_genealogy_explorer::Ancestry {
    let source = ExampleSource::default();
    bitcoin_genealogy_explorer::Ancestry::new((0..2).filter_map(|index| source.output(2, index)))
}

impl Source for ExampleSource {
    fn inputs(&mut self, transaction: TransactionIdentity) -> Option<Vec<OutPoint>> {
        let slot = self.spending_slot(transaction)?;
        Some(
            self.transactions[slot]
                .input
                .iter()
                .map(|input| OutPoint {
                    txid: txid_bytes(input.previous_output.txid),
                    index: input.previous_output.vout,
                })
                .collect(),
        )
    }

    fn resolve(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
    ) -> Result<Output, OpenReason> {
        let slot = self
            .spending_slot(spending)
            .ok_or(OpenReason::Unavailable)?;
        let actual = self.transactions[slot]
            .input
            .get(input_index)
            .ok_or(OpenReason::Unavailable)?
            .previous_output;
        if previous.txid != txid_bytes(actual.txid) || previous.index != actual.vout {
            return Err(OpenReason::Inconsistent);
        }
        (0..slot)
            .find(|&parent| self.transactions[parent].compute_txid() == actual.txid)
            .and_then(|parent| self.output(parent, previous.index))
            .ok_or(OpenReason::Unavailable)
    }
}

impl AddressHistorySource for ExampleSource {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        let mut outputs = Vec::new();
        let status = if cutoff == CUTOFF
            && self.transactions[2].output[0].script_pubkey.as_bytes() == script_pubkey
        {
            outputs.extend((0..2).filter_map(|index| self.output(2, index)));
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
    fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryStatus> {
        Ok(CUTOFF)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bitcoin::blockdata::constants::COINBASE_MATURITY;

    use super::*;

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

        assert!(analysis.trace_layer(0, &mut source));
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

        assert!(analysis.trace_layer(1, &mut source));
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
        graph.trace_layer(0, &mut source);
        graph.trace_layer(1, &mut source);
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
        let [coinbase, split, roots] = &source.transactions;
        assert!(coinbase.is_coinbase());
        assert!((2..=100).contains(&coinbase.input[0].script_sig.len()));
        assert_eq!(coinbase.output[0].value.to_sat(), 312_500_000);
        assert_eq!(split.output.len(), 2);
        assert_eq!(roots.output.len(), 2);
        assert_eq!(roots.output[0].script_pubkey, roots.output[1].script_pubkey);
        assert!(roots.output[0].script_pubkey.is_p2tr());

        let mut spent = HashSet::new();
        for (slot, transaction) in source.transactions.iter().enumerate().skip(1) {
            let parent = &source.transactions[slot - 1];
            let mut input_sat = 0;
            assert_eq!(transaction.input.len(), parent.output.len());
            for input in &transaction.input {
                let outpoint = input.previous_output;
                assert_eq!(outpoint.txid, parent.compute_txid());
                assert!(spent.insert(outpoint));
                if parent.is_coinbase() {
                    assert!(block_height(slot) - block_height(slot - 1) >= COINBASE_MATURITY);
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
