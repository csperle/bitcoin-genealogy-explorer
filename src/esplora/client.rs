use std::collections::HashMap;

use crate::{
    HistoryIssue as Issue,
    HistoryStatus::{Interrupted, Unverifiable},
};

use super::{
    Hash, ReadResult,
    response::{BlockStatus, ScriptStats, Totals, Transaction, parse_hash},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    Unavailable,
    HttpStatus(u16),
}

/// Reads a successful Esplora response body from a path relative to the Mainnet API base.
/// An implementation must report unsuccessful HTTP status codes as errors.
pub trait Transport {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError>;
}

pub(super) struct Client<T> {
    transport: T,
}

impl<T: Transport> Client<T> {
    pub(super) fn new(transport: T) -> Self {
        Self { transport }
    }

    fn get(&mut self, path: &str) -> ReadResult<Vec<u8>> {
        self.transport.get(path).map_err(|error| match error {
            TransportError::Unavailable => Interrupted(Issue::Unavailable),
            TransportError::HttpStatus(code @ (408 | 429 | 500..=599)) => {
                Interrupted(Issue::HttpStatus(code))
            }
            TransportError::HttpStatus(code) => Unverifiable(Issue::HttpStatus(code)),
        })
    }

    fn json<R: serde::de::DeserializeOwned>(&mut self, path: &str) -> ReadResult<R> {
        serde_json::from_slice(&self.get(path)?).map_err(|_| Unverifiable(Issue::InvalidResponse))
    }

    fn text_hash(&mut self, path: &str) -> ReadResult<Hash> {
        let body = self.get(path)?;
        let text = std::str::from_utf8(&body).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
        parse_hash(text.trim())
    }

    pub(super) fn hash_at(&mut self, height: u32) -> ReadResult<Hash> {
        self.text_hash(&format!("/block-height/{height}"))
    }

    pub(super) fn tip(&mut self) -> ReadResult<Hash> {
        self.text_hash("/blocks/tip/hash")
    }

    pub(super) fn is_active(&mut self, hash: Hash) -> ReadResult<bool> {
        let status: BlockStatus = self.json(&format!("/block/{}/status", hex::encode(hash)))?;
        Ok(status.in_best_chain)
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

    pub(super) fn transaction_positions(&mut self, hash: Hash) -> ReadResult<HashMap<Hash, u32>> {
        let txids: Vec<String> = self.json(&format!("/block/{}/txids", hex::encode(hash)))?;
        let mut positions = HashMap::new();
        for (index, id) in txids.iter().enumerate() {
            let index = u32::try_from(index).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
            if positions.insert(parse_hash(id)?, index).is_some() {
                return Err(Unverifiable(Issue::InconsistentHistory));
            }
        }
        Ok(positions)
    }
}

fn script_path(script_hash: Hash) -> String {
    format!("/scripthash/{}", hex::encode(script_hash))
}
