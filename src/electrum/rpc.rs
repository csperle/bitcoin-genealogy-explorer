use super::*;
use crate::esplora::{Stream, TransportError};
use bitcoin::block::Header;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet, VecDeque};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

// Limit speculative work and response size for each group.
pub(super) const FETCH_GROUP_SIZE: usize = 4;
const BATCH_BACKOFF_GROUPS: usize = 4;
const MAX_LINE: u64 = 16 * 1024 * 1024;
const HEADER_CACHE_CAPACITY: usize = 64;

pub(crate) struct Rpc {
    transport: HttpTransport,
    stream: Option<Stream>,
    reused: bool,
    id: u64,
    headers: HashMap<u32, Header>,
    header_order: VecDeque<u32>,
    batches_rejected: bool,
    batch_backoff: usize,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Request {
    Raw([u8; 32]),
    Verbose([u8; 32]),
    Header(u32),
    Proof([u8; 32], u32),
}

impl Request {
    fn parts(self) -> (&'static str, Value) {
        match self {
            Self::Raw(txid) => (
                "blockchain.transaction.get",
                json!([hex::encode(txid), false]),
            ),
            Self::Verbose(txid) => (
                "blockchain.transaction.get",
                json!([hex::encode(txid), true]),
            ),
            Self::Header(height) => ("blockchain.block.header", json!([height])),
            Self::Proof(txid, height) => (
                "blockchain.transaction.get_merkle",
                json!([hex::encode(txid), height]),
            ),
        }
    }
}

#[derive(Default)]
pub(super) struct Prefetched(HashMap<Request, Result<Value>>);

impl Prefetched {
    pub(super) fn get<T: DeserializeOwned>(&self, request: Request) -> Option<Result<T>> {
        self.0.get(&request).map(|result| match result {
            Ok(value) => T::deserialize(value).map_err(|_| INVALID),
            Err(error) => Err(*error),
        })
    }
}

enum ExchangeError {
    Transport,
    BatchRejected,
    BatchTooLarge,
    Cancelled,
    Protocol(HistoryError),
}

impl ExchangeError {
    fn into_history_error(self) -> HistoryError {
        match self {
            Self::Transport | Self::BatchRejected | Self::BatchTooLarge => UNAVAILABLE,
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
    pub(crate) fn new(transport: HttpTransport) -> Self {
        Self {
            transport,
            stream: None,
            reused: false,
            id: 0,
            headers: HashMap::new(),
            header_order: VecDeque::new(),
            batches_rejected: false,
            batch_backoff: 0,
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

    pub(crate) fn negotiate(&mut self, cancelled: &AtomicBool) -> Result<()> {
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

    pub(crate) fn check_network(&mut self, cancelled: &AtomicBool) -> Result<()> {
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
        self.with_connection(cancelled, |rpc| rpc.exchange(method, &params, cancelled))
            .map_err(ExchangeError::into_history_error)
    }

    pub(super) fn script_history<T: DeserializeOwned>(
        &mut self,
        script_hash: &str,
        cancelled: &AtomicBool,
    ) -> Result<(Option<String>, T)> {
        let params = json!([script_hash]);
        self.with_connection(cancelled, |rpc| {
            let status = rpc.exchange("blockchain.scripthash.subscribe", &params, cancelled)?;
            // A reconnect must restore the subscription and obtain a new status.
            rpc.reused = true;
            let history = rpc.exchange("blockchain.scripthash.get_history", &params, cancelled)?;
            Ok((status, history))
        })
        .map_err(ExchangeError::into_history_error)
    }

    pub(super) fn read<T: DeserializeOwned>(
        &mut self,
        request: Request,
        prefetched: &Prefetched,
        cancelled: &AtomicBool,
    ) -> Result<T> {
        check_cancelled(cancelled)?;
        if let Some(result) = prefetched.get(request) {
            return result;
        }
        let (method, params) = request.parts();
        self.call(method, params, cancelled)
    }

    pub(super) fn prefetch(
        &mut self,
        requests: impl IntoIterator<Item = Request>,
        cancelled: &AtomicBool,
    ) -> Result<Prefetched> {
        check_cancelled(cancelled)?;
        if self.batches_rejected {
            return Ok(Prefetched::default());
        }
        let mut seen = HashSet::new();
        let requests: Vec<_> = requests
            .into_iter()
            .filter(|&request| seen.insert(request))
            .collect();
        if requests.len() < 2 {
            return Ok(Prefetched::default());
        }
        if self.batch_backoff > 0 {
            self.batch_backoff -= 1;
            return Ok(Prefetched::default());
        }
        match self.with_connection(cancelled, |rpc| rpc.exchange_batch(&requests, cancelled)) {
            Ok(results) => Ok(results),
            Err(ExchangeError::BatchRejected) => {
                self.batches_rejected = true;
                Ok(Prefetched::default())
            }
            // A disconnect can indicate unsupported batches or a temporary network problem.
            Err(ExchangeError::Transport) => {
                self.batch_backoff = BATCH_BACKOFF_GROUPS;
                Ok(Prefetched::default())
            }
            Err(ExchangeError::BatchTooLarge) => Ok(Prefetched::default()),
            Err(error) => Err(error.into_history_error()),
        }
    }

    fn with_connection<T>(
        &mut self,
        cancelled: &AtomicBool,
        mut exchange: impl FnMut(&mut Self) -> std::result::Result<T, ExchangeError>,
    ) -> std::result::Result<T, ExchangeError> {
        if self.stream.is_none() {
            self.connect(cancelled).map_err(ExchangeError::Protocol)?;
        }
        let mut result = exchange(self);
        // Replay read-only requests once after an I/O failure on a used connection.
        if matches!(result, Err(ExchangeError::Transport)) && self.reused {
            self.connect(cancelled).map_err(ExchangeError::Protocol)?;
            result = exchange(self);
        }
        self.reused = result.is_ok();
        result
    }

    fn exchange_batch(
        &mut self,
        requests: &[Request],
        cancelled: &AtomicBool,
    ) -> std::result::Result<Prefetched, ExchangeError> {
        let mut pending = HashMap::new();
        let batch: Vec<_> = requests
            .iter()
            .map(|&request| {
                let (method, params) = request.parts();
                self.id += 1;
                pending.insert(self.id, request);
                json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params})
            })
            .collect();
        self.exchange_message(json!(batch), cancelled, |reply| {
            let Value::Array(replies) = reply else {
                if reply["id"].is_null()
                    && matches!(
                        reply["error"]["code"].as_i64(),
                        Some(-32700 | -32600 | -32601)
                    )
                {
                    return Err(ExchangeError::BatchRejected);
                }
                return Err(ExchangeError::Protocol(INVALID));
            };
            let mut results = HashMap::new();
            for reply in replies {
                let request = reply["id"]
                    .as_u64()
                    .and_then(|id| pending.remove(&id))
                    .ok_or(ExchangeError::Protocol(INVALID))?;
                results.insert(request, response_value(reply));
            }
            if !pending.is_empty() {
                return Err(ExchangeError::Protocol(INVALID));
            }
            Ok(Prefetched(results))
        })
    }

    fn exchange<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: &Value,
        cancelled: &AtomicBool,
    ) -> std::result::Result<T, ExchangeError> {
        self.id += 1;
        let id = self.id;
        let request = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        self.exchange_message(request, cancelled, |reply| {
            if reply["id"] != id {
                return Err(ExchangeError::Protocol(INVALID));
            }
            let value = response_value(reply).map_err(ExchangeError::Protocol)?;
            T::deserialize(value).map_err(|_| ExchangeError::Protocol(INVALID))
        })
    }

    fn exchange_message<T>(
        &mut self,
        request: Value,
        cancelled: &AtomicBool,
        decode: impl FnOnce(Value) -> std::result::Result<T, ExchangeError>,
    ) -> std::result::Result<T, ExchangeError> {
        let mut stream = self
            .stream
            .take()
            .ok_or(ExchangeError::Protocol(UNAVAILABLE))?;
        let batch = request.is_array();
        let request = format!("{request}\n");
        let result: std::result::Result<_, TransportError> =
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
                            return Ok(Err(if batch {
                                ExchangeError::BatchTooLarge
                            } else {
                                ExchangeError::Protocol(INVALID)
                            }));
                        }
                        return Err(io::Error::other("incomplete response"));
                    }
                    let Ok(reply) = serde_json::from_slice::<Value>(&line) else {
                        return Ok(Err(ExchangeError::Protocol(INVALID)));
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
                    return Ok(decode(reply));
                }
            });
        match result {
            Ok(Ok(response)) => {
                self.stream = Some(stream);
                Ok(response)
            }
            Ok(Err(error)) => Err(error),
            Err(TransportError::Cancelled) => Err(ExchangeError::Cancelled),
            Err(_) => Err(ExchangeError::Transport),
        }
    }
}

fn response_value(mut reply: Value) -> Result<Value> {
    if !reply["error"].is_null() {
        return Err(UNAVAILABLE);
    }
    reply
        .as_object_mut()
        .and_then(|fields| fields.remove("result"))
        .ok_or(INVALID)
}

pub(super) fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        Err(HistoryError::Interrupted(HistoryIssue::Cancelled))
    } else {
        Ok(())
    }
}
