use super::*;
use crate::{
    FetchPhase, OpenReason, OutPoint, Output, TransactionIdentity, has_ambiguous_mainnet_txid,
};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};

const RESOLVED_OUTPUT_CACHE_CAPACITY: usize = 4096;

pub(crate) struct Inputs {
    rpc: Rpc,
    cutoff: ChainCutoff,
    spending: Option<(TransactionIdentity, Vec<OutPoint>)>,
    resolved_outputs: HashMap<OutPoint, Output>,
    resolved_order: VecDeque<OutPoint>,
}

#[derive(Deserialize)]
struct Verbose {
    hex: String,
    blockhash: String,
    confirmations: u32,
}

fn reason(error: HistoryError) -> OpenReason {
    match error {
        HistoryError::Interrupted(HistoryIssue::Cancelled) => OpenReason::Pending,
        HistoryError::Interrupted(_) => OpenReason::Unavailable,
        HistoryError::Unverifiable(_) => OpenReason::Inconsistent,
    }
}

impl Inputs {
    pub(crate) fn new(transport: HttpTransport, cutoff: ChainCutoff) -> Self {
        Self {
            rpc: Rpc::new(transport),
            cutoff,
            spending: None,
            resolved_outputs: HashMap::new(),
            resolved_order: VecDeque::new(),
        }
    }

    fn cached_output(
        &self,
        spending: TransactionIdentity,
        previous: OutPoint,
    ) -> Option<std::result::Result<Output, OpenReason>> {
        self.resolved_outputs.get(&previous).map(|output| {
            if output.id.transaction.precedes(
                output.block_height,
                spending.occurrence,
                spending.block_height,
            ) {
                Ok(output.clone())
            } else {
                Err(OpenReason::Inconsistent)
            }
        })
    }

    fn cache_output(&mut self, previous: OutPoint, output: Output) {
        if self.resolved_order.len() == RESOLVED_OUTPUT_CACHE_CAPACITY
            && let Some(oldest) = self.resolved_order.pop_front()
        {
            self.resolved_outputs.remove(&oldest);
        }
        self.resolved_order.push_back(previous);
        self.resolved_outputs.insert(previous, output);
    }

    fn predecessor_height(
        &mut self,
        verbose: &Verbose,
        cancelled: &AtomicBool,
    ) -> Result<Option<u32>> {
        let Some(confirmations) = verbose.confirmations.checked_sub(1) else {
            return Ok(None);
        };
        let tip = self.rpc.tip(cancelled)?;
        let Some(height) = tip.height.checked_sub(confirmations) else {
            return Ok(None);
        };
        let header = self.rpc.block(height, cancelled)?;
        Ok((header.block_hash().to_string() == verbose.blockhash).then_some(height))
    }

    fn checked_inputs(
        &mut self,
        id: TransactionIdentity,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(FetchPhase),
    ) -> Result<&[OutPoint]> {
        if self
            .spending
            .as_ref()
            .is_none_or(|(cached, _)| *cached != id)
        {
            report(FetchPhase::InputList);
            let tx = self
                .rpc
                .transaction(id.txid, id.block_height, self.cutoff, cancelled)?;
            if tx.identity != id || tx.tx.is_coinbase() {
                return Err(INCONSISTENT);
            }
            self.spending = Some((id, tx.inputs()?));
        }
        Ok(&self.spending.as_ref().unwrap().1)
    }
}

impl Source for Inputs {
    fn inputs(
        &mut self,
        id: TransactionIdentity,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(FetchPhase),
    ) -> std::result::Result<Vec<OutPoint>, OpenReason> {
        self.checked_inputs(id, cancelled, report)
            .map(<[_]>::to_vec)
            .map_err(reason)
    }

    fn resolve(
        &mut self,
        id: TransactionIdentity,
        index: usize,
        prev: OutPoint,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(FetchPhase),
    ) -> std::result::Result<Output, OpenReason> {
        if cancelled.load(Ordering::Relaxed) {
            return Err(OpenReason::Pending);
        }
        if self
            .checked_inputs(id, cancelled, report)
            .map_err(reason)?
            .get(index)
            != Some(&prev)
        {
            return Err(OpenReason::Inconsistent);
        }
        if let Some(result) = self.cached_output(id, prev) {
            return result;
        }
        report(FetchPhase::PredecessorTransaction);
        // electrs forwards Bitcoin Core's verbose result. A concurrent tip change
        // cannot silently move the transaction: also check its block hash.
        let fetch_verbose = |rpc: &mut Rpc| -> Result<Verbose> {
            rpc.call(
                "blockchain.transaction.get",
                json!([hex::encode(prev.txid), true]),
                cancelled,
            )
        };
        let mut verbose = fetch_verbose(&mut self.rpc).map_err(reason)?;
        if verbose.confirmations == 0 {
            return Err(OpenReason::Unavailable);
        }
        report(FetchPhase::PredecessorBlockPosition);
        let mut retried = false;
        let height = loop {
            let height = self
                .predecessor_height(&verbose, cancelled)
                .map_err(reason)?;
            if let Some(height) = height {
                break height;
            }
            if retried {
                return Err(OpenReason::Unavailable);
            }
            retried = true;
            verbose = fetch_verbose(&mut self.rpc).map_err(reason)?;
            if verbose.confirmations == 0 {
                return Err(OpenReason::Unavailable);
            }
        };
        let tx = self
            .rpc
            .verify(&verbose.hex, prev.txid, height, self.cutoff, cancelled)
            .map_err(reason)?;
        let occurrence = tx.identity.occurrence;
        if hex::encode(occurrence.block_hash) != verbose.blockhash
            || !occurrence.precedes(height, id.occurrence, id.block_height)
        {
            return Err(OpenReason::Inconsistent);
        }
        if has_ambiguous_mainnet_txid(tx.tx.is_coinbase(), height) {
            return Err(OpenReason::Ambiguous);
        }
        let output = tx.output(prev.index).map_err(reason)?;
        self.cache_output(prev, output.clone());
        Ok(output)
    }
}
