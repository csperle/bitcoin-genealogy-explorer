use std::fmt;

use bitcoin::{Address, Network, ScriptBuf};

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

impl HistoryStatus {
    pub(crate) fn permits_tracing(self) -> bool {
        self == Self::CompleteAccordingToSource
    }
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
        self.status
            .permits_tracing()
            .then(|| Ancestry::new(self.outputs.iter().cloned()))
    }
}

/// Looks up historical payments to a validated Mainnet output script.
/// Network-backed implementations run this operation outside the UI thread.
pub trait AddressHistorySource {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainnetAddressError {
    InvalidAddress,
    WrongNetwork,
}

impl fmt::Display for MainnetAddressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidAddress => "Invalid Bitcoin address",
            Self::WrongNetwork => "Address belongs to a network other than Bitcoin Mainnet",
        })
    }
}

impl std::error::Error for MainnetAddressError {}

/// Validates user input and loads the history for its exact Mainnet output script.
/// Surrounding whitespace is ignored. Source outcomes are reported in the history status.
/// Run this outside the UI thread when using a network-backed source.
pub fn load_address_history(
    address: &str,
    cutoff: ChainCutoff,
    source: &mut dyn AddressHistorySource,
) -> Result<AddressHistory, MainnetAddressError> {
    let script = mainnet_output_script(address)?;
    Ok(source.history(script.as_bytes(), cutoff))
}

pub(crate) fn mainnet_output_script(address: &str) -> Result<ScriptBuf, MainnetAddressError> {
    let address = address
        .trim()
        .parse::<Address<_>>()
        .map_err(|_| MainnetAddressError::InvalidAddress)?
        .require_network(Network::Bitcoin)
        .map_err(|_| MainnetAddressError::WrongNetwork)?;
    Ok(address.script_pubkey())
}
