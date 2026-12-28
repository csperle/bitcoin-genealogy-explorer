use super::{
    rpc::{FETCH_GROUP_SIZE, Prefetched, Request},
    *,
};
use crate::{HistoryStatus, OutPoint, SpendStatus, has_ambiguous_mainnet_txid};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct Entry {
    height: i64,
    tx_hash: String,
}

impl Rpc {
    pub(crate) fn history(
        &mut self,
        script: &[u8],
        cutoff: ChainCutoff,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(HistoryProgress),
    ) -> AddressHistory {
        let mut history = AddressHistory {
            cutoff,
            outputs: vec![],
            status: HistoryStatus::CompleteAccordingToSource,
        };
        if let Err(error) = self.scan(script, &mut history, cancelled, report) {
            history.status = error.into();
        }
        history
    }

    fn scan(
        &mut self,
        script: &[u8],
        history: &mut AddressHistory,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(HistoryProgress),
    ) -> Result<()> {
        let cutoff = history.cutoff;
        let mut digest = Sha256::digest(script);
        digest.reverse();
        let script_hash = hex::encode(digest);
        let (status, entries): (_, Vec<Entry>) = self.script_history(&script_hash, cancelled)?;
        // The status covers the entire ordered response, including mempool entries.
        let expected = (!entries.is_empty()).then(|| {
            let mut hasher = Sha256::new();
            for entry in &entries {
                hasher.update(format!("{}:{}:", entry.tx_hash, entry.height));
            }
            hex::encode(hasher.finalize())
        });
        if status != expected {
            return Err(HistoryError::Unverifiable(HistoryIssue::CoverageMismatch));
        }
        let mut outputs = HashMap::<OutPoint, usize>::new();
        let mut spent = HashSet::new();
        let mut seen = HashSet::new();
        let mut previous = None;
        let mut transactions = entries.into_iter().filter_map(|entry| {
            if matches!(entry.height, -1 | 0) {
                return None;
            }
            match u32::try_from(entry.height) {
                Ok(height) if height > cutoff.height => None,
                Ok(height) => Some(transactions::hash(&entry.tx_hash).map(|txid| (txid, height))),
                Err(_) => Some(Err(INVALID)),
            }
        });
        loop {
            let group: Vec<_> = transactions.by_ref().take(FETCH_GROUP_SIZE).collect();
            if group.is_empty() {
                break;
            }
            let prefetched = if group.len() > 1 {
                let requests: Vec<_> = group
                    .iter()
                    .map_while(|entry| entry.as_ref().ok())
                    .flat_map(|&(txid, height)| {
                        [Request::Raw(txid)]
                            .into_iter()
                            .chain(self.verification_requests(txid, height))
                    })
                    .collect();
                self.prefetch(requests, cancelled)?
            } else {
                Prefetched::default()
            };
            for entry in group {
                let (txid, height) = entry?;
                let tx =
                    self.transaction_prefetched(txid, height, cutoff, &prefetched, cancelled)?;
                let occurrence = tx.identity.occurrence;
                if let Some((prior, h)) = previous
                    && !crate::HistoricalTransaction::precedes(prior, h, occurrence, height)
                {
                    return Err(INCONSISTENT);
                }
                previous = Some((occurrence, height));
                let ambiguous = has_ambiguous_mainnet_txid(tx.tx.is_coinbase(), height);
                if !seen.insert(txid) && !ambiguous {
                    return Err(INCONSISTENT);
                }
                let mut relevant = false;
                for input in tx.inputs()? {
                    if let Some(&index) = outputs.get(&input) {
                        relevant = true;
                        let output = &mut history.outputs[index];
                        if !spent.insert(index) {
                            output.metadata.history_spend_status = SpendStatus::Unknown;
                            return Err(INCONSISTENT);
                        }
                        if !has_ambiguous_mainnet_txid(output.coinbase, output.block_height) {
                            output.metadata.history_spend_status = SpendStatus::Spent;
                        }
                    }
                }
                for (i, out) in tx.tx.output.iter().enumerate() {
                    if out.script_pubkey.as_bytes() == script {
                        relevant = true;
                        let index = i as u32;
                        outputs.insert(OutPoint { txid, index }, history.outputs.len());
                        history.outputs.push(tx.output(index)?);
                    }
                }
                if !relevant {
                    return Err(INCONSISTENT);
                }
                report(HistoryProgress {
                    verified_pages: 0,
                    starting_outputs: history.outputs.len(),
                    block_lists: None,
                });
            }
        }
        if transactions::hash(
            &self
                .block(cutoff.height, cancelled)?
                .block_hash()
                .to_string(),
        )? != cutoff.hash
        {
            return Err(INCONSISTENT);
        }
        for (index, out) in history.outputs.iter_mut().enumerate() {
            if !spent.contains(&index)
                && !has_ambiguous_mainnet_txid(out.coinbase, out.block_height)
            {
                out.metadata.history_spend_status = SpendStatus::Unspent;
            }
        }
        report(HistoryProgress {
            verified_pages: 1,
            starting_outputs: history.outputs.len(),
            block_lists: None,
        });
        Ok(())
    }
}
