use std::sync::Arc;

use bitcoin::{Amount, ScriptBuf, TxOut};
use serde::Deserialize;

use crate::{
    HistoryIssue as Issue,
    HistoryStatus::Unverifiable,
    OutPoint, OutputMetadata,
    transaction_pattern::{self, TransactionPattern},
};

use super::{Hash, ReadResult};

#[derive(Deserialize)]
pub(super) struct Block {
    pub(super) id: String,
    pub(super) height: u32,
}

#[derive(Deserialize)]
pub(super) struct ScriptStats {
    pub(super) scripthash: String,
    pub(super) chain_stats: Totals,
}

#[derive(Default, Deserialize, PartialEq, Eq)]
pub(super) struct Totals {
    pub(super) tx_count: u64,
    pub(super) funded_txo_count: u64,
    pub(super) funded_txo_sum: u64,
}

#[derive(Deserialize)]
pub(super) struct Transaction {
    pub(super) txid: String,
    vin: Vec<TxInput>,
    vout: Vec<TxOutput>,
    status: TransactionStatus,
}

impl Transaction {
    pub(super) fn is_confirmed(&self) -> bool {
        self.status.confirmed
    }

    pub(super) fn confirmed_block(&self) -> ReadResult<(u32, Hash)> {
        self.status.confirmed_block()
    }

    pub(super) fn is_coinbase(&self) -> bool {
        self.vin.first().is_some_and(|input| input.is_coinbase)
    }

    pub(super) fn output_value(&self, index: u32) -> u64 {
        self.vout[index as usize].value
    }

    pub(super) fn output_script(&self, index: u32) -> ReadResult<Vec<u8>> {
        self.vout
            .get(index as usize)
            .ok_or(Unverifiable(Issue::InconsistentHistory))?
            .script()
    }

    pub(super) fn pattern(&self) -> Option<Arc<TransactionPattern>> {
        if self.is_coinbase() {
            return None;
        }
        // A malformed sibling must not invalidate an otherwise usable predecessor.
        let outputs = self
            .vout
            .iter()
            .map(|output| {
                Some(TxOut {
                    value: Amount::from_sat(output.value),
                    script_pubkey: ScriptBuf::from_bytes(output.script().ok()?),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        transaction_pattern::classify(false, self.vin.len(), &outputs).map(Arc::new)
    }

    pub(super) fn output_metadata(
        &self,
        index: u32,
        script: &[u8],
        transaction_pattern: Option<Arc<TransactionPattern>>,
    ) -> OutputMetadata {
        OutputMetadata {
            value_sat: Some(self.output_value(index)),
            script_pubkey: Some(ScriptBuf::from_bytes(script.to_vec())),
            block_time: self.status.block_time,
            input_count: Some(self.vin.len()),
            output_count: Some(self.vout.len()),
            transaction_pattern,
            ..OutputMetadata::default()
        }
    }

    pub(super) fn check_shape(&self) -> ReadResult<()> {
        if self.vin.is_empty()
            || self.vout.is_empty()
            || (self.vin.len() != 1 && self.vin.iter().any(|input| input.is_coinbase))
        {
            return Err(Unverifiable(Issue::InvalidResponse));
        }
        Ok(())
    }

    pub(super) fn outpoints(&self) -> ReadResult<Vec<OutPoint>> {
        self.check_shape()?;
        self.vin.iter().map(TxInput::outpoint).collect()
    }

    pub(super) fn spend_references<'a>(
        &'a self,
        script: &'a [u8],
    ) -> impl Iterator<Item = ReadResult<(OutPoint, Option<u64>)>> + 'a {
        self.vin
            .iter()
            .filter(|input| !input.is_coinbase)
            .map(|input| {
                let outpoint = input.outpoint()?;
                let matching_value = match &input.prevout {
                    Some(previous) if previous.pays_to(script)? => Some(previous.value),
                    _ => None,
                };
                Ok((outpoint, matching_value))
            })
    }

    pub(super) fn matching_outputs(&self, script: &[u8]) -> ReadResult<Vec<u32>> {
        self.check_shape()?;
        let mut matches = Vec::new();
        for (index, output) in self.vout.iter().enumerate() {
            if output.pays_to(script)? {
                matches
                    .push(u32::try_from(index).map_err(|_| Unverifiable(Issue::InvalidResponse))?);
            }
        }
        if matches.is_empty() {
            for previous in self.vin.iter().filter_map(|input| input.prevout.as_ref()) {
                if previous.pays_to(script)? {
                    return Ok(matches);
                }
            }
            return Err(Unverifiable(Issue::InconsistentHistory));
        }
        Ok(matches)
    }
}

#[derive(Deserialize)]
struct TxInput {
    is_coinbase: bool,
    txid: Option<String>,
    vout: Option<u32>,
    prevout: Option<TxOutput>,
}

impl TxInput {
    fn outpoint(&self) -> ReadResult<OutPoint> {
        let (Some(txid), Some(index)) = (&self.txid, self.vout) else {
            return Err(Unverifiable(Issue::InvalidResponse));
        };
        Ok(OutPoint {
            txid: parse_hash(txid)?,
            index,
        })
    }
}

#[derive(Deserialize)]
struct TxOutput {
    scriptpubkey: String,
    value: u64,
}

impl TxOutput {
    fn script(&self) -> ReadResult<Vec<u8>> {
        hex::decode(&self.scriptpubkey).map_err(|_| Unverifiable(Issue::InvalidResponse))
    }

    fn pays_to(&self, script: &[u8]) -> ReadResult<bool> {
        Ok(self.script()? == script)
    }
}

#[derive(Deserialize)]
struct TransactionStatus {
    confirmed: bool,
    block_height: Option<u32>,
    block_hash: Option<String>,
    block_time: Option<u32>,
}

impl TransactionStatus {
    fn confirmed_block(&self) -> ReadResult<(u32, Hash)> {
        if let (true, Some(height), Some(hash)) =
            (self.confirmed, self.block_height, &self.block_hash)
        {
            return Ok((height, parse_hash(hash)?));
        }
        Err(Unverifiable(Issue::InconsistentHistory))
    }
}

pub(super) fn parse_hash(text: &str) -> ReadResult<Hash> {
    let mut hash = [0; 32];
    hex::decode_to_slice(text, &mut hash).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
    Ok(hash)
}
