use super::{
    rpc::{Prefetched, Request, check_cancelled},
    *,
};
use crate::{
    HistoricalTransaction, OutPoint, Output, OutputId, OutputMetadata, TransactionIdentity,
    transaction_pattern::{self, TransactionPattern},
};
use bitcoin::{
    Transaction,
    block::Header,
    consensus::deserialize,
    hashes::{Hash, sha256d},
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Tip {
    height: u32,
    hex: String,
}
#[derive(Deserialize)]
struct Proof {
    block_height: u32,
    pos: u32,
    merkle: Vec<String>,
}

pub(super) struct Confirmed {
    pub identity: TransactionIdentity,
    pub tx: Transaction,
    time: u32,
    pattern: Option<Arc<TransactionPattern>>,
}

pub(super) fn hash(value: &str) -> Result<[u8; 32]> {
    hex::decode(value)
        .map_err(|_| INVALID)?
        .try_into()
        .map_err(|_| INVALID)
}

fn header(raw: &str) -> Result<Header> {
    deserialize(&hex::decode(raw).map_err(|_| INVALID)?).map_err(|_| INVALID)
}

impl Rpc {
    pub(crate) fn tip(&mut self, cancelled: &AtomicBool) -> Result<ChainCutoff> {
        let tip: Tip = self.call("blockchain.headers.subscribe", json!([]), cancelled)?;
        Ok(ChainCutoff {
            height: tip.height,
            hash: hash(&header(&tip.hex)?.block_hash().to_string())?,
        })
    }

    pub(super) fn block(&mut self, height: u32, cancelled: &AtomicBool) -> Result<Header> {
        self.block_prefetched(height, &Prefetched::default(), cancelled)
    }

    pub(super) fn block_prefetched(
        &mut self,
        height: u32,
        prefetched: &Prefetched,
        cancelled: &AtomicBool,
    ) -> Result<Header> {
        check_cancelled(cancelled)?;
        if let Some(header) = self.cached_header(height) {
            return Ok(header);
        }
        let raw: String = self.read(Request::Header(height), prefetched, cancelled)?;
        let header = header(&raw)?;
        self.cache_header(height, header);
        Ok(header)
    }

    pub(super) fn transaction(
        &mut self,
        txid: [u8; 32],
        height: u32,
        cutoff: ChainCutoff,
        cancelled: &AtomicBool,
    ) -> Result<Confirmed> {
        self.transaction_prefetched(txid, height, cutoff, &Prefetched::default(), cancelled)
    }

    pub(super) fn transaction_prefetched(
        &mut self,
        txid: [u8; 32],
        height: u32,
        cutoff: ChainCutoff,
        prefetched: &Prefetched,
        cancelled: &AtomicBool,
    ) -> Result<Confirmed> {
        let raw: String = self.read(Request::Raw(txid), prefetched, cancelled)?;
        self.verify(&raw, txid, height, cutoff, prefetched, cancelled)
    }

    pub(super) fn verification_requests(
        &self,
        txid: [u8; 32],
        height: u32,
    ) -> impl Iterator<Item = Request> + use<> {
        self.cached_header(height)
            .is_none()
            .then_some(Request::Header(height))
            .into_iter()
            .chain([Request::Proof(txid, height)])
    }

    pub(super) fn verify(
        &mut self,
        raw: &str,
        txid: [u8; 32],
        height: u32,
        cutoff: ChainCutoff,
        prefetched: &Prefetched,
        cancelled: &AtomicBool,
    ) -> Result<Confirmed> {
        let tx: Transaction =
            deserialize(&hex::decode(raw).map_err(|_| INVALID)?).map_err(|_| INVALID)?;
        if tx.input.is_empty()
            || tx.output.is_empty()
            || (!tx.is_coinbase() && tx.input.iter().any(|input| input.previous_output.is_null()))
            || tx.compute_txid().to_string() != hex::encode(txid)
            || height > cutoff.height
        {
            return Err(INCONSISTENT);
        }
        let header = self.block_prefetched(height, prefetched, cancelled)?;
        let block_hash = hash(&header.block_hash().to_string())?;
        if height == cutoff.height && block_hash != cutoff.hash {
            return Err(INCONSISTENT);
        }
        let proof: Proof = self.read(Request::Proof(txid, height), prefetched, cancelled)?;
        if proof.block_height != height
            || (proof.pos == 0) != tx.is_coinbase()
            || proof.merkle.len() > 32
        {
            return Err(INCONSISTENT);
        }
        let mut pos = proof.pos;
        let mut node = tx.compute_txid().to_byte_array();
        for sibling in proof.merkle {
            let mut other = hash(&sibling)?;
            other.reverse();
            let pair = if pos & 1 == 0 {
                [node, other]
            } else {
                [other, node]
            };
            node = sha256d::Hash::hash(pair.as_flattened()).to_byte_array();
            pos >>= 1;
        }
        if pos != 0 || node != header.merkle_root.to_byte_array() {
            return Err(INCONSISTENT);
        }
        let identity = TransactionIdentity {
            txid,
            block_height: height,
            occurrence: HistoricalTransaction {
                block_hash,
                position: proof.pos,
            },
        };
        let pattern = transaction_pattern::classify(tx.is_coinbase(), tx.input.len(), &tx.output)
            .map(Arc::new);
        Ok(Confirmed {
            identity,
            tx,
            time: header.time,
            pattern,
        })
    }
}

impl Confirmed {
    pub fn inputs(&self) -> Result<Vec<OutPoint>> {
        self.tx
            .input
            .iter()
            .filter(|input| !input.previous_output.is_null())
            .map(|input| {
                let prev = input.previous_output;
                Ok(OutPoint {
                    txid: hash(&prev.txid.to_string())?,
                    index: prev.vout,
                })
            })
            .collect()
    }

    pub fn output(&self, index: u32) -> Result<Output> {
        let out = self.tx.output.get(index as usize).ok_or(INCONSISTENT)?;
        Ok(Output {
            id: OutputId {
                transaction: self.identity.occurrence,
                index,
            },
            txid: self.identity.txid,
            block_height: self.identity.block_height,
            coinbase: self.tx.is_coinbase(),
            metadata: OutputMetadata {
                value_sat: Some(out.value.to_sat()),
                script_pubkey: Some(out.script_pubkey.clone()),
                block_time: Some(self.time),
                input_count: Some(self.tx.input.len()),
                output_count: Some(self.tx.output.len()),
                transaction_pattern: self.pattern.clone(),
                ..Default::default()
            },
        })
    }
}
