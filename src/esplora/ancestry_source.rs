use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::AtomicBool,
};

use crate::{
    ChainCutoff, FetchPhase, HistoricalTransaction, HistoryIssue, HistoryStatus, OpenReason,
    OutPoint, Output, OutputId, Source,
};

use super::{Hash, Transport, client::Client, response::Transaction};

const RESOLVED_OUTPUT_CACHE_CAPACITY: usize = 4096;

/// An Esplora ancestry source for one fixed Mainnet analysis cutoff.
pub struct EsploraInputSource<T> {
    transport: T,
    cutoff: ChainCutoff,
    spending: Option<SpendingTransaction>,
    resolved_outputs: HashMap<OutPoint, Output>,
    resolved_order: VecDeque<OutPoint>,
    block_positions: Option<(Hash, HashMap<Hash, u32>)>,
}

struct SpendingTransaction {
    id: HistoricalTransaction,
    height: u32,
    inputs: Vec<OutPoint>,
}

impl<T: Transport> EsploraInputSource<T> {
    pub fn new(transport: T, cutoff: ChainCutoff) -> Self {
        Self {
            transport,
            cutoff,
            spending: None,
            resolved_outputs: HashMap::new(),
            resolved_order: VecDeque::new(),
            block_positions: None,
        }
    }

    fn spending_transaction(
        &mut self,
        id: HistoricalTransaction,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Result<&SpendingTransaction, OpenReason> {
        let mut client = Client::new(&mut self.transport, cancelled);
        client.check_cancelled().map_err(open_reason)?;
        if self.spending.as_ref().is_none_or(|cached| cached.id != id) {
            report_fetch(FetchPhase::InputList);
            let txid = client
                .transaction_at(id.block_hash, id.position)
                .map_err(open_reason)?;
            let transaction = client.transaction(txid).map_err(open_reason)?;
            let (height, block_hash) = block_at_cutoff(&transaction, self.cutoff)?;
            if block_hash != id.block_hash || id.position == 0 || transaction.is_coinbase() {
                return Err(OpenReason::Inconsistent);
            }
            let inputs = transaction.outpoints().map_err(open_reason)?;
            self.spending = Some(SpendingTransaction { id, height, inputs });
        }
        self.spending.as_ref().ok_or(OpenReason::Unavailable)
    }
}

impl<T: Transport> Source for EsploraInputSource<T> {
    fn inputs(&mut self, transaction: HistoricalTransaction) -> Option<Vec<OutPoint>> {
        self.inputs_cancellable(transaction, &AtomicBool::new(false))
    }

    fn resolve(
        &mut self,
        spending: HistoricalTransaction,
        input_index: usize,
        previous: OutPoint,
    ) -> Result<Output, OpenReason> {
        self.resolve_cancellable(spending, input_index, previous, &AtomicBool::new(false))
    }

    fn inputs_cancellable(
        &mut self,
        transaction: HistoricalTransaction,
        cancelled: &AtomicBool,
    ) -> Option<Vec<OutPoint>> {
        self.inputs_with_fetch_progress(transaction, cancelled, &mut |_| {})
    }

    fn resolve_cancellable(
        &mut self,
        spending: HistoricalTransaction,
        input_index: usize,
        previous: OutPoint,
        cancelled: &AtomicBool,
    ) -> Result<Output, OpenReason> {
        self.resolve_with_fetch_progress(spending, input_index, previous, cancelled, &mut |_| {})
    }

    fn inputs_with_fetch_progress(
        &mut self,
        transaction: HistoricalTransaction,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Option<Vec<OutPoint>> {
        self.spending_transaction(transaction, cancelled, report_fetch)
            .ok()
            .map(|spending| spending.inputs.clone())
    }

    fn resolve_with_fetch_progress(
        &mut self,
        spending: HistoricalTransaction,
        input_index: usize,
        previous: OutPoint,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Result<Output, OpenReason> {
        let spender = self.spending_transaction(spending, cancelled, report_fetch)?;
        if spender.inputs.get(input_index) != Some(&previous) {
            return Err(OpenReason::Inconsistent);
        }
        let spending_height = spender.height;
        if let Some(output) = self.resolved_outputs.get(&previous) {
            return if output
                .id
                .transaction
                .precedes(output.block_height, spending, spending_height)
            {
                Ok(output.clone())
            } else {
                Err(OpenReason::Inconsistent)
            };
        }
        let mut client = Client::new(&mut self.transport, cancelled);
        report_fetch(FetchPhase::PredecessorTransaction);
        let candidate = client.transaction(previous.txid).map_err(open_reason)?;
        let (height, block_hash) = block_at_cutoff(&candidate, self.cutoff)?;
        candidate.check_shape().map_err(open_reason)?;
        let positions = match self.block_positions.take() {
            Some((cached_block, positions)) if cached_block == block_hash => positions,
            _ => {
                report_fetch(FetchPhase::PredecessorBlockPosition);
                client
                    .transaction_positions(block_hash)
                    .map_err(open_reason)?
            }
        };
        let &position = positions
            .get(&previous.txid)
            .ok_or(OpenReason::Inconsistent)?;
        let coinbase = candidate.is_coinbase();
        if coinbase != (position == 0) {
            return Err(OpenReason::Inconsistent);
        }
        // Mainnet BIP30 repeats and the two occurrences they overwrote. A TXID lookup
        // returning either occurrence does not establish which output this input spent.
        if crate::output::has_ambiguous_mainnet_txid(coinbase, height) {
            return Err(OpenReason::Ambiguous);
        }
        let transaction = HistoricalTransaction {
            block_hash,
            position,
        };
        if !transaction.precedes(height, spending, spending_height) {
            return Err(OpenReason::Inconsistent);
        }
        let script = candidate
            .output_script(previous.index)
            .map_err(open_reason)?;
        client.check_cancelled().map_err(open_reason)?;
        // Keep the list after a successful resolution so a retry can fetch questionable data again.
        self.block_positions = Some((block_hash, positions));
        let output = Output {
            id: OutputId {
                transaction,
                index: previous.index,
            },
            txid: previous.txid,
            block_height: height,
            coinbase,
            metadata: candidate.output_metadata(previous.index, &script),
        };
        if self.resolved_order.len() == RESOLVED_OUTPUT_CACHE_CAPACITY
            && let Some(oldest) = self.resolved_order.pop_front()
        {
            self.resolved_outputs.remove(&oldest);
        }
        self.resolved_order.push_back(previous);
        self.resolved_outputs.insert(previous, output.clone());
        Ok(output)
    }
}

fn block_at_cutoff(
    transaction: &Transaction,
    cutoff: ChainCutoff,
) -> Result<(u32, Hash), OpenReason> {
    if !transaction.is_confirmed() {
        return Err(OpenReason::Unavailable);
    }
    let (height, hash) = transaction.confirmed_block().map_err(open_reason)?;
    if height > cutoff.height || (height == cutoff.height && hash != cutoff.hash) {
        return Err(OpenReason::Inconsistent);
    }
    Ok((height, hash))
}

fn open_reason(status: HistoryStatus) -> OpenReason {
    match status {
        HistoryStatus::Interrupted(HistoryIssue::Cancelled) => OpenReason::Pending,
        HistoryStatus::Interrupted(_)
        | HistoryStatus::Unverifiable(HistoryIssue::HttpStatus(_)) => OpenReason::Unavailable,
        _ => OpenReason::Inconsistent,
    }
}
