use super::*;
use crate::esplora::{Stream, TransportError};
use serde::de::DeserializeOwned;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

const MAX_LINE: u64 = 16 * 1024 * 1024;

pub(super) struct Rpc {
    transport: HttpTransport,
    stream: Option<Stream>,
    id: u64,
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
            id: 0,
        }
    }

    pub(super) fn negotiate(&mut self, cancelled: &AtomicBool) -> Result<()> {
        self.stream = Some(
            self.transport
                .run_io(cancelled, self.transport.connect_stream())
                .map_err(transport_error)?,
        );
        let (_, version): (String, String) =
            self.exchange("server.version", json!(["Genealogy", "1.4"]), cancelled)?;
        if version != "1.4" {
            return Err(INVALID);
        }
        Ok(())
    }

    pub(super) fn check_network(&mut self, cancelled: &AtomicBool) -> Result<()> {
        let features: Value = self.exchange("server.features", json!([]), cancelled)?;
        let genesis = bitcoin::blockdata::constants::genesis_block(bitcoin::Network::Bitcoin);
        if features["genesis_hash"] != genesis.block_hash().to_string() {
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
        if self.stream.is_none()
            && let Err(error) = self
                .negotiate(cancelled)
                .and_then(|_| self.check_network(cancelled))
        {
            self.stream = None;
            return Err(error);
        }
        self.exchange(method, params, cancelled)
    }

    fn exchange<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
        cancelled: &AtomicBool,
    ) -> Result<T> {
        let mut stream = self.stream.take().ok_or(UNAVAILABLE)?;
        self.id += 1;
        let id = self.id;
        let request = format!(
            "{}\n",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        );
        let response = self
            .transport
            .run_io(cancelled, async {
                stream.write_all(request.as_bytes()).await?;
                loop {
                    let mut line = Vec::new();
                    (&mut stream)
                        .take(MAX_LINE)
                        .read_until(b'\n', &mut line)
                        .await?;
                    if line.last() != Some(&b'\n') {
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
            })
            .map_err(transport_error)??;
        self.stream = Some(stream);
        Ok(response)
    }
}
