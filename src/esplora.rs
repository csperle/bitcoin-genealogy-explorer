//! Esplora address-history adapter with an injectable HTTP transport.

mod client;
mod history;
mod response;

pub use client::{Transport, TransportError};

use crate::HistoryStatus;

use client::Client;

type Hash = [u8; 32];
type ReadResult<T> = Result<T, HistoryStatus>;

pub struct Esplora<T> {
    client: Client<T>,
}

impl<T: Transport> Esplora<T> {
    pub fn new(transport: T) -> Self {
        Self {
            client: Client::new(transport),
        }
    }
}
