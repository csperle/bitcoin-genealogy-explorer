use super::*;
use crate::esplora::{Stream, TransportError};
use bitcoin::block::Header;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, VecDeque};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

const MAX_LINE: u64 = 16 * 1024 * 1024;
const HEADER_CACHE_CAPACITY: usize = 64;

pub(super) struct Rpc {
    transport: HttpTransport,
    stream: Option<Stream>,
    reused: bool,
    id: u64,
    headers: HashMap<u32, Header>,
    header_order: VecDeque<u32>,
}

enum ExchangeError {
    Transport,
    Cancelled,
    Protocol(HistoryError),
}

impl ExchangeError {
    fn into_history_error(self) -> HistoryError {
        match self {
            Self::Transport => UNAVAILABLE,
            Self::Cancelled => HistoryError::Interrupted(HistoryIssue::Cancelled),
            Self::Protocol(error) => error,
        }
    }
}

fn transport_error(error: TransportError) -> HistoryError {
    if error == TransportError::Cancelled {
        HistoryError::Interrupted(HistoryIssue::Cancelled)
    } else {
        UNAVAILABLE
    }
}

impl Rpc {
    pub(super) fn new(transport: HttpTransport) -> Self {
        Self {
            transport,
            stream: None,
            reused: false,
            id: 0,
            headers: HashMap::new(),
            header_order: VecDeque::new(),
        }
    }

    pub(super) fn cached_header(&self, height: u32) -> Option<Header> {
        self.headers.get(&height).copied()
    }

    pub(super) fn cache_header(&mut self, height: u32, header: Header) {
        if self.header_order.len() == HEADER_CACHE_CAPACITY
            && let Some(oldest) = self.header_order.pop_front()
        {
            self.headers.remove(&oldest);
        }
        self.header_order.push_back(height);
        self.headers.insert(height, header);
    }

    fn connect(&mut self, cancelled: &AtomicBool) -> Result<()> {
        self.stream = None;
        self.reused = false;
        self.negotiate(cancelled)?;
        self.check_network(cancelled)
    }

    pub(super) fn negotiate(&mut self, cancelled: &AtomicBool) -> Result<()> {
        self.stream = None;
        self.reused = false;
        self.stream = Some(
            self.transport
                .connect_stream(cancelled)
                .map_err(transport_error)?,
        );
        let params = json!(["Genealogy", "1.4"]);
        let (_, version): (String, String) = self
            .exchange("server.version", &params, cancelled)
            .map_err(ExchangeError::into_history_error)?;
        if version != "1.4" {
            self.stream = None;
            return Err(INVALID);
        }
        Ok(())
    }

    pub(super) fn check_network(&mut self, cancelled: &AtomicBool) -> Result<()> {
        let params = json!([]);
        let features: Value = self
            .exchange("server.features", &params, cancelled)
            .map_err(ExchangeError::into_history_error)?;
        let genesis = bitcoin::blockdata::constants::genesis_block(bitcoin::Network::Bitcoin);
        if features["genesis_hash"] != genesis.block_hash().to_string() {
            self.stream = None;
            self.reused = false;
            return Err(INCONSISTENT);
        }
        Ok(())
    }

    pub(super) fn call<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
        cancelled: &AtomicBool,
    ) -> Result<T> {
        let reused = self.reused;
        if self.stream.is_none() {
            self.connect(cancelled)?;
        }
        match self.exchange(method, &params, cancelled) {
            Ok(response) => {
                self.reused = true;
                Ok(response)
            }
            // Only a connection that already served a request is re-established
            // once on an I/O failure. Cancellation, protocol errors, and a fresh
            // connection failure are not retried.
            Err(ExchangeError::Transport) if reused => {
                self.connect(cancelled)?;
                let response = self
                    .exchange(method, &params, cancelled)
                    .map_err(ExchangeError::into_history_error)?;
                self.reused = true;
                Ok(response)
            }
            Err(error) => Err(error.into_history_error()),
        }
    }

    fn exchange<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: &Value,
        cancelled: &AtomicBool,
    ) -> std::result::Result<T, ExchangeError> {
        let mut stream = self
            .stream
            .take()
            .ok_or(ExchangeError::Protocol(UNAVAILABLE))?;
        self.id += 1;
        let id = self.id;
        let request = format!(
            "{}\n",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        );
        let result: std::result::Result<std::result::Result<T, HistoryError>, TransportError> =
            self.transport.run_io(cancelled, async {
                stream.write_all(request.as_bytes()).await?;
                stream.flush().await?;
                loop {
                    let mut line = Vec::new();
                    (&mut stream)
                        .take(MAX_LINE)
                        .read_until(b'\n', &mut line)
                        .await?;
                    if line.last() != Some(&b'\n') {
                        if line.len() as u64 == MAX_LINE {
                            return Ok(Err(INVALID));
                        }
                        return Err(io::Error::other("incomplete response"));
                    }
                    let Ok(reply) = serde_json::from_slice::<Value>(&line) else {
                        return Ok(Err(INVALID));
                    };
                    if reply["id"].is_null()
                        && matches!(
                            reply["method"].as_str(),
                            Some(
                                "blockchain.headers.subscribe" | "blockchain.scripthash.subscribe"
                            )
                        )
                    {
                        continue;
                    }
                    if reply["id"] != id {
                        return Ok(Err(INVALID));
                    }
                    if !reply["error"].is_null() {
                        return Ok(Err(UNAVAILABLE));
                    }
                    let Some(result) = reply.get("result") else {
                        return Ok(Err(INVALID));
                    };
                    return Ok(T::deserialize(result).map_err(|_| INVALID));
                }
            });
        match result {
            Ok(Ok(response)) => {
                self.stream = Some(stream);
                Ok(response)
            }
            Ok(Err(error)) => {
                self.reused = false;
                Err(ExchangeError::Protocol(error))
            }
            Err(TransportError::Cancelled) => {
                self.reused = false;
                Err(ExchangeError::Cancelled)
            }
            Err(_) => {
                self.reused = false;
                Err(ExchangeError::Transport)
            }
        }
    }
}
