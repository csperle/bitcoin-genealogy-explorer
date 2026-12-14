//! Esplora address history and ancestry sources with an injectable HTTP transport.

mod ancestry_source;
mod client;
mod history;
mod http_transport;
mod response;

pub use ancestry_source::EsploraInputSource;
pub use client::{Transport, TransportError};
pub use http_transport::HttpTransport;

use crate::HistoryStatus;

type Hash = [u8; 32];
type ReadResult<T> = Result<T, HistoryStatus>;

pub struct Esplora<T> {
    transport: T,
}

impl<T: Transport> Esplora<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }
}
