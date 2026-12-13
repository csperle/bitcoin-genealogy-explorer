use crate::{Ancestry, Output};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainCutoff {
    pub height: u32,
    pub hash: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryIssue {
    Unavailable,
    HttpStatus(u16),
    InvalidResponse,
    InconsistentHistory,
    CoverageMismatch,
    AmbiguousCursor,
    ChainChangedAboveCutoff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryStatus {
    CompleteAccordingToSource,
    Unverifiable(HistoryIssue),
    Interrupted(HistoryIssue),
    Superseded,
}

#[derive(Debug)]
pub struct AddressHistory {
    pub cutoff: ChainCutoff,
    pub outputs: Vec<Output>,
    pub status: HistoryStatus,
}

impl AddressHistory {
    /// Opens the graph for regular tracing once the source's coverage has been established.
    pub fn starting_graph(&self) -> Option<Ancestry> {
        (self.status == HistoryStatus::CompleteAccordingToSource)
            .then(|| Ancestry::new(self.outputs.iter().copied()))
    }
}

/// Looks up historical payments to a validated Mainnet output script.
/// Network-backed implementations run this operation outside the UI thread.
pub trait AddressHistorySource {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory;
}
