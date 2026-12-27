use super::*;
use crate::{
    FetchPhase, OpenReason, OutPoint, Output, TransactionIdentity, has_ambiguous_mainnet_txid,
};
use serde::Deserialize;

pub(super) struct Inputs {
    rpc: Rpc,
    cutoff: ChainCutoff,
    spending: Option<(TransactionIdentity, Vec<OutPoint>)>,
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
    pub fn new(transport: HttpTransport, cutoff: ChainCutoff) -> Self {
        Self {
            rpc: Rpc::new(transport),
            cutoff,
            spending: None,
        }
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
        if self
            .checked_inputs(id, cancelled, report)
            .map_err(reason)?
            .get(index)
            != Some(&prev)
        {
            return Err(OpenReason::Inconsistent);
        }
        report(FetchPhase::PredecessorTransaction);
        // electrs forwards Bitcoin Core's verbose result. A concurrent tip change
        // cannot silently move the transaction: also check its block hash.
        let verbose: Verbose = self
            .rpc
            .call(
                "blockchain.transaction.get",
                json!([hex::encode(prev.txid), true]),
                cancelled,
            )
            .map_err(reason)?;
        if verbose.confirmations == 0 {
            return Err(OpenReason::Unavailable);
        }
        report(FetchPhase::PredecessorBlockPosition);
        let tip = self.rpc.tip(cancelled).map_err(reason)?;
        let height = tip
            .height
            .checked_sub(verbose.confirmations - 1)
            .ok_or(OpenReason::Inconsistent)?;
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
        tx.output(prev.index).map_err(reason)
    }
}
