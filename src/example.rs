use bitcoin_genealogy_explorer::{
    Ancestry, HistoricalTransaction, OpenReason, OutPoint, Output, OutputId, Source,
};

pub(crate) struct ExampleSource;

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

pub(crate) fn graph() -> Ancestry {
    Ancestry::new([OUTPUTS[0], OUTPUTS[1]])
}

pub(crate) fn label(output: &Output) -> &'static str {
    match (output.txid[0], output.id.index) {
        (0xa1, 0) => "Ausgang A",
        (0xa1, 1) => "Ausgang B",
        (0xc3, 0) => "Gemeinsamer Vorfahr",
        (0xc3, 2) => "Weiterer Vorfahr",
        (0xe5, 0) => "Coinbase",
        _ => "Output",
    }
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
