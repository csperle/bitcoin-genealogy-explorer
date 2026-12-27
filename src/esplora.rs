//! Esplora cutoff, address history and ancestry lookups with an injectable HTTP transport.

mod ancestry_source;
mod client;
mod history;
mod http_transport;
pub(crate) use http_transport::Stream;
mod response;

pub use ancestry_source::EsploraInputSource;
pub use client::{Transport, TransportError};
pub use http_transport::{
    HttpNetwork, HttpRoute, HttpTransport, LanApiEndpoint, SocksStatus, TorCheckOutcome,
    TorCheckReport, TorSocksEndpoint,
};

use std::sync::atomic::AtomicBool;

use crate::{AnalysisHistorySource, ChainCutoff, HistoryError};

use self::client::Client;

type Hash = [u8; 32];
type ReadResult<T> = Result<T, HistoryError>;

pub struct Esplora<T> {
    transport: T,
}

impl<T: Transport> Esplora<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// Reads the latest confirmed block reported by the configured Mainnet API.
    /// Call once per new analysis. The history and layer lookups use that analysis's cutoff.
    /// Run outside the UI thread when using an HTTP transport.
    pub fn latest_cutoff(&mut self, cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryError> {
        Client::new(&mut self.transport, cancelled).latest_cutoff()
    }
}

impl<T: Transport> AnalysisHistorySource for Esplora<T> {
    fn latest_cutoff(&mut self, cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryError> {
        Esplora::latest_cutoff(self, cancelled)
    }
}
