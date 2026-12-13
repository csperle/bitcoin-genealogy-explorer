use std::collections::HashMap;

use bitcoin::{
    Address, Amount, Network, ScriptBuf, Sequence, Transaction, TxIn, TxOut, Txid, Witness,
    absolute, hashes::Hash, script::Builder, transaction,
};
use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, ChainCutoff, HistoricalTransaction, HistoryIssue,
    HistoryStatus, OpenReason, OutPoint, Output, OutputId, OutputMetadata, Source, SpendStatus,
};

pub(crate) const ADDRESS: &str = "bc1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsjg4mh7";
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
    fn output(&self, slot: usize, index: u32) -> Option<Output> {
        let transaction = &self.transactions[slot];
        let output = transaction.output.get(index as usize)?;
        let txid = transaction.compute_txid();
        let outpoint = bitcoin::OutPoint::new(txid, index);
        let spent = self.transactions[slot + 1..]
            .iter()
            .flat_map(|spender| &spender.input)
            .any(|input| input.previous_output == outpoint);
        Some(Output {
            id: OutputId {
                transaction: occurrence(slot),
                index,
            },
            txid: txid_bytes(txid),
            block_height: block_height(slot),
            coinbase: transaction.is_coinbase(),
            metadata: OutputMetadata {
                value_sat: Some(output.value.to_sat()),
                script_pubkey: Some(output.script_pubkey.clone()),
                block_time: Some(COINBASE_TIME + (block_height(slot) - COINBASE_HEIGHT) * 600),
                input_count: Some(transaction.input.len()),
                output_count: Some(transaction.output.len()),
                spend_status: if spent {
                    SpendStatus::Spent
                } else {
                    SpendStatus::Unspent
                },
            },
        })
    }
}

#[cfg(test)]
pub(crate) fn graph() -> bitcoin_genealogy_explorer::Ancestry {
    let source = ExampleSource::default();
    bitcoin_genealogy_explorer::Ancestry::new((0..2).filter_map(|index| source.output(2, index)))
}

pub(crate) fn output_labels() -> HashMap<OutputId, &'static str> {
    [
        (2, 0, "Ausgang A"),
        (2, 1, "Ausgang B"),
        (1, 0, "Gemeinsamer Vorfahr"),
        (1, 1, "Weiterer Vorfahr"),
        (0, 0, "Coinbase"),
    ]
    .map(|(slot, index, label)| {
        (
            OutputId {
                transaction: occurrence(slot),
                index,
            },
            label,
        )
    })
    .into()
}

impl Source for ExampleSource {
    fn inputs(&mut self, transaction: HistoricalTransaction) -> Option<Vec<OutPoint>> {
        let slot = (1..self.transactions.len()).find(|&slot| occurrence(slot) == transaction)?;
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
        spending: HistoricalTransaction,
        input_index: usize,
        previous: OutPoint,
    ) -> Result<Output, OpenReason> {
        let slot = (1..self.transactions.len())
            .find(|&slot| occurrence(slot) == spending)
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bitcoin::blockdata::constants::COINBASE_MATURITY;

    use super::*;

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
