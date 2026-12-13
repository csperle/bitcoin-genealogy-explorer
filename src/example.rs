use std::collections::HashMap;

use bitcoin::{Address, Network};
use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, ChainCutoff, HistoricalTransaction, HistoryIssue,
    HistoryStatus, OpenReason, OutPoint, Output, OutputId, Source,
};

pub(crate) struct ExampleSource;

pub(crate) const ADDRESS: &str = "bc1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsjg4mh7";
pub(crate) const CUTOFF: ChainCutoff = ChainCutoff {
    height: 3,
    hash: [3; 32],
};

const OUTPUTS: [Output; 5] = [
    output(0xa1, 3, 0),
    output(0xa1, 3, 1),
    output(0xc3, 2, 0),
    output(0xc3, 2, 2),
    output(0xe5, 1, 0),
];

const fn output(byte: u8, height: u8, index: u32) -> Output {
    Output {
        id: OutputId {
            transaction: HistoricalTransaction {
                block_hash: [height; 32],
                position: if height == 1 { 0 } else { 1 },
            },
            index,
        },
        txid: [byte; 32],
        block_height: height as u32,
        coinbase: height == 1,
    }
}

#[cfg(test)]
pub(crate) fn graph() -> bitcoin_genealogy_explorer::Ancestry {
    bitcoin_genealogy_explorer::Ancestry::new(OUTPUTS[..2].iter().copied())
}

pub(crate) fn output_labels() -> HashMap<OutputId, &'static str> {
    [
        (OUTPUTS[0].id, "Ausgang A"),
        (OUTPUTS[1].id, "Ausgang B"),
        (OUTPUTS[2].id, "Gemeinsamer Vorfahr"),
        (OUTPUTS[3].id, "Weiterer Vorfahr"),
        (OUTPUTS[4].id, "Coinbase"),
    ]
    .into()
}

impl Source for ExampleSource {
    fn inputs(&mut self, transaction: HistoricalTransaction) -> Option<Vec<OutPoint>> {
        let ancestors = if transaction == OUTPUTS[0].id.transaction {
            &OUTPUTS[2..4]
        } else if transaction == OUTPUTS[2].id.transaction {
            &OUTPUTS[4..5]
        } else {
            return None;
        };
        Some(
            ancestors
                .iter()
                .map(|output| OutPoint {
                    txid: output.txid,
                    index: output.id.index,
                })
                .collect(),
        )
    }

    fn resolve(
        &mut self,
        _spending: HistoricalTransaction,
        _input_index: usize,
        previous: OutPoint,
    ) -> Result<Output, OpenReason> {
        OUTPUTS
            .into_iter()
            .find(|output| output.txid == previous.txid && output.id.index == previous.index)
            .ok_or(OpenReason::Unavailable)
    }
}

impl AddressHistorySource for ExampleSource {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        let example_script = ADDRESS
            .parse::<Address<_>>()
            .expect("the example address must be valid")
            .require_network(Network::Bitcoin)
            .expect("the example address must be on Mainnet")
            .script_pubkey();
        let (outputs, status) = if cutoff == CUTOFF && script_pubkey == example_script.as_bytes() {
            (
                OUTPUTS[..2].to_vec(),
                HistoryStatus::CompleteAccordingToSource,
            )
        } else {
            (
                Vec::new(),
                HistoryStatus::Unverifiable(HistoryIssue::Unavailable),
            )
        };
        AddressHistory {
            cutoff,
            outputs,
            status,
        }
    }
}
