use std::sync::atomic::AtomicBool;

use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, Analysis, ChainCutoff, HistoricalTransaction,
    HistoryIssue, HistoryStatus, OpenReason, OutPoint, Output, OutputId, OutputMetadata, Source,
    TransactionIdentity,
};

const ADDRESS: &str = "bc1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsjg4mh7";
const CUTOFF: ChainCutoff = ChainCutoff {
    height: 3,
    hash: [3; 32],
};
const ROOT: Output = Output {
    id: OutputId {
        transaction: HistoricalTransaction {
            block_hash: CUTOFF.hash,
            position: 1,
        },
        index: 0,
    },
    txid: [4; 32],
    block_height: CUTOFF.height,
    coinbase: false,
    metadata: OutputMetadata {
        value_sat: None,
        script_pubkey: None,
        block_time: None,
        input_count: None,
        output_count: None,
        transaction_pattern: None,
        history_spend_status: bitcoin_genealogy_explorer::SpendStatus::Unknown,
    },
};

struct HistoryFixture(HistoryStatus);

impl AddressHistorySource for HistoryFixture {
    fn history(&mut self, _script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        assert_eq!(cutoff, CUTOFF);
        AddressHistory {
            cutoff,
            status: self.0,
            outputs: vec![ROOT],
        }
    }
}

#[derive(Default)]
struct AncestryFixture {
    calls: usize,
}

impl Source for AncestryFixture {
    fn inputs(
        &mut self,
        transaction: TransactionIdentity,
        _cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
    ) -> Result<Vec<OutPoint>, OpenReason> {
        assert_eq!(transaction.occurrence, ROOT.id.transaction);
        self.calls += 1;
        Ok(vec![OutPoint {
            txid: [2; 32],
            index: 0,
        }])
    }

    fn resolve(
        &mut self,
        _spending: TransactionIdentity,
        _input_index: usize,
        previous: OutPoint,
        _cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
    ) -> Result<Output, OpenReason> {
        self.calls += 1;
        Ok(Output {
            id: OutputId {
                transaction: HistoricalTransaction {
                    block_hash: [1; 32],
                    position: 0,
                },
                index: previous.index,
            },
            txid: previous.txid,
            block_height: 1,
            coinbase: true,
            metadata: OutputMetadata::default(),
        })
    }
}

#[test]
fn keeps_provisional_outputs_readable_without_calling_the_ancestry_source() {
    for status in [
        HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch),
        HistoryStatus::Interrupted(HistoryIssue::Unavailable),
    ] {
        let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut HistoryFixture(status)).unwrap();
        let mut source = AncestryFixture::default();

        assert_eq!(analysis.cutoff(), CUTOFF);
        assert_eq!(analysis.history_status(), status);
        assert_eq!(analysis.graph().nodes()[0].output, ROOT);
        assert!(!analysis.can_trace());
        assert!(!analysis.trace_layer_with_updates(
            0,
            &mut source,
            &AtomicBool::new(false),
            |_| {}
        ));
        assert_eq!(source.calls, 0);
        assert_eq!(analysis.graph().edges().count(), 0);
    }
}

struct EmptyHistoryFixture(HistoryStatus);

impl AddressHistorySource for EmptyHistoryFixture {
    fn history(&mut self, _script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        AddressHistory {
            cutoff,
            status: self.0,
            outputs: Vec::new(),
        }
    }
}

#[test]
fn reports_an_empty_history_as_complete_only_for_confirmed_coverage() {
    for (status, complete) in [
        (HistoryStatus::CompleteAccordingToSource, true),
        (
            HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch),
            false,
        ),
        (HistoryStatus::Interrupted(HistoryIssue::Unavailable), false),
    ] {
        let analysis = Analysis::load(ADDRESS, CUTOFF, &mut EmptyHistoryFixture(status)).unwrap();

        assert!(analysis.graph().nodes().is_empty());
        assert_eq!(analysis.is_complete(), complete, "{status:?}");
    }
}

#[test]
fn reports_a_confirmed_history_as_complete_only_after_its_paths_are_traced() {
    let mut history = HistoryFixture(HistoryStatus::CompleteAccordingToSource);
    let mut analysis = Analysis::load(ADDRESS, CUTOFF, &mut history).unwrap();

    assert!(analysis.can_trace());
    assert!(!analysis.is_complete());
    assert!(analysis.trace_layer_with_updates(
        0,
        &mut AncestryFixture::default(),
        &AtomicBool::new(false),
        |_| {}
    ));
    assert!(analysis.is_complete());
}

#[test]
fn traces_a_layer_using_the_supplied_source_after_coverage_is_confirmed() {
    let mut history = HistoryFixture(HistoryStatus::CompleteAccordingToSource);
    let mut analysis = Analysis::load(&format!(" {ADDRESS} "), CUTOFF, &mut history).unwrap();
    let mut source = AncestryFixture::default();

    assert_eq!(analysis.address(), ADDRESS);
    assert!(analysis.can_trace());
    assert!(analysis.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |_| {}));
    assert_eq!(source.calls, 2);
    assert_eq!(analysis.graph().edges().collect::<Vec<_>>(), [(0, 1)]);
    assert!(analysis.graph().paths_complete());
}
