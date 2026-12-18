use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    ChainCutoff, HistoryIssue as Issue,
    HistoryStatus::{Interrupted, Unverifiable},
};

use super::{
    Hash, ReadResult,
    response::{Block, ScriptStats, Totals, Transaction, parse_hash},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    Cancelled,
    Unavailable,
    HttpStatus(u16),
}

/// Reads a successful Esplora response body from a path relative to the Mainnet API base.
/// An implementation must report unsuccessful HTTP status codes as errors.
pub trait Transport {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError>;

    /// Cancellable transports observe the flag during the request and return `Cancelled`.
    fn get_cancellable(
        &mut self,
        path: &str,
        _cancelled: &AtomicBool,
    ) -> Result<Vec<u8>, TransportError> {
        self.get(path)
    }

    /// Preferred number of independent requests to prepare at once.
    fn batch_size(&self) -> usize {
        1
    }

    /// Reports exactly one result per path in path order unless cancelled or the
    /// callback returns false. The default performs one request at a time.
    fn get_many_cancellable(
        &mut self,
        paths: &[String],
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(Result<Vec<u8>, TransportError>) -> bool,
    ) {
        for path in paths {
            if cancelled.load(Ordering::Relaxed) || !report(self.get_cancellable(path, cancelled)) {
                break;
            }
        }
    }
}

pub(super) struct Client<'a, T> {
    transport: &'a mut T,
    pub(super) cancelled: &'a AtomicBool,
}

impl<'a, T: Transport> Client<'a, T> {
    pub(super) fn new(transport: &'a mut T, cancelled: &'a AtomicBool) -> Self {
        Self {
            transport,
            cancelled,
        }
    }

    pub(super) fn check_cancelled(&self) -> ReadResult<()> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(Interrupted(Issue::Cancelled));
        }
        Ok(())
    }

    fn get(&mut self, path: &str) -> ReadResult<Vec<u8>> {
        self.check_cancelled()?;
        let response = self.transport.get_cancellable(path, self.cancelled);
        self.check_cancelled()?;
        response.map_err(transport_status)
    }

    pub(super) fn batch_size(&self) -> usize {
        self.transport.batch_size().max(1)
    }

    pub(super) fn get_many(
        &mut self,
        paths: &[String],
        mut report: impl FnMut(ReadResult<Vec<u8>>) -> bool,
    ) -> ReadResult<()> {
        let mut remaining = paths.len();
        let mut stopped = false;
        let mut excess = false;
        self.transport
            .get_many_cancellable(paths, self.cancelled, &mut |result| {
                if stopped || self.cancelled.load(Ordering::Relaxed) {
                    return false;
                }
                if remaining == 0 {
                    excess = true;
                    return false;
                }
                remaining -= 1;
                stopped = !report(result.map_err(transport_status));
                !stopped
            });
        self.check_cancelled()?;
        if excess {
            return Err(Unverifiable(Issue::InvalidResponse));
        }
        if !stopped && remaining != 0 {
            return Err(Interrupted(Issue::Unavailable));
        }
        Ok(())
    }

    fn json<R: serde::de::DeserializeOwned>(&mut self, path: &str) -> ReadResult<R> {
        serde_json::from_slice(&self.get(path)?).map_err(|_| Unverifiable(Issue::InvalidResponse))
    }

    fn text_hash(&mut self, path: &str) -> ReadResult<Hash> {
        let body = self.get(path)?;
        let text = std::str::from_utf8(&body).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
        parse_hash(text.trim())
    }

    pub(super) fn latest_cutoff(&mut self) -> ReadResult<ChainCutoff> {
        let tip_hash = self.text_hash("/blocks/tip/hash")?;
        let block: Block = self.json(&format!("/block/{}", hex::encode(tip_hash)))?;
        let hash = parse_hash(&block.id)?;
        if hash != tip_hash {
            return Err(Unverifiable(Issue::InconsistentHistory));
        }
        self.check_cancelled()?;
        Ok(ChainCutoff {
            height: block.height,
            hash,
        })
    }

    pub(super) fn transaction_at(&mut self, block: Hash, position: u32) -> ReadResult<Hash> {
        self.text_hash(&format!("/block/{}/txid/{position}", hex::encode(block)))
    }

    pub(super) fn transaction(&mut self, txid: Hash) -> ReadResult<Transaction> {
        let body = self.get(&transaction_path(txid))?;
        parse_transaction(txid, &body)
    }

    pub(super) fn totals(&mut self, script_hash: Hash) -> ReadResult<Totals> {
        let stats: ScriptStats = self.json(&script_path(script_hash))?;
        if parse_hash(&stats.scripthash)? != script_hash {
            return Err(Unverifiable(Issue::InconsistentHistory));
        }
        Ok(stats.chain_stats)
    }

    pub(super) fn transaction_page(
        &mut self,
        script_hash: Hash,
        cursor: Option<Hash>,
    ) -> ReadResult<Vec<Transaction>> {
        let path = format!("{}/txs/chain", script_path(script_hash));
        match cursor {
            Some(txid) => self.json(&format!("{path}/{}", hex::encode(txid))),
            None => self.json(&path),
        }
    }
}

pub(super) fn positions_path(hash: Hash) -> String {
    format!("/block/{}/txids", hex::encode(hash))
}

pub(super) fn transaction_path(txid: Hash) -> String {
    format!("/tx/{}", hex::encode(txid))
}

pub(super) fn parse_transaction(txid: Hash, body: &[u8]) -> ReadResult<Transaction> {
    let transaction: Transaction =
        serde_json::from_slice(body).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
    if parse_hash(&transaction.txid)? != txid {
        return Err(Unverifiable(Issue::InconsistentHistory));
    }
    Ok(transaction)
}

pub(super) fn parse_positions(body: &[u8]) -> ReadResult<HashMap<Hash, u32>> {
    let txids: Vec<String> =
        serde_json::from_slice(body).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
    let mut positions = HashMap::new();
    for (index, id) in txids.iter().enumerate() {
        let index = u32::try_from(index).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
        if positions.insert(parse_hash(id)?, index).is_some() {
            return Err(Unverifiable(Issue::InconsistentHistory));
        }
    }
    Ok(positions)
}

fn transport_status(error: TransportError) -> crate::HistoryStatus {
    match error {
        TransportError::Cancelled => Interrupted(Issue::Cancelled),
        TransportError::Unavailable => Interrupted(Issue::Unavailable),
        TransportError::HttpStatus(code @ (408 | 429 | 500..=599)) => {
            Interrupted(Issue::HttpStatus(code))
        }
        TransportError::HttpStatus(code) => Unverifiable(Issue::HttpStatus(code)),
    }
}

fn script_path(script_hash: Hash) -> String {
    format!("/scripthash/{}", hex::encode(script_hash))
}
