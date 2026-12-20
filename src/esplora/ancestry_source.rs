use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    ChainCutoff, FetchPhase, HistoricalTransaction, HistoryIssue, HistoryStatus, InputResolution,
    OpenReason, OutPoint, Output, OutputId, Source, TransactionIdentity,
    transaction_pattern::TransactionPattern,
};

use super::{
    Hash, ReadResult, Transport,
    client::{Client, parse_positions, parse_transaction, positions_path, transaction_path},
    response::Transaction,
};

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
    identity: TransactionIdentity,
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
        identity: TransactionIdentity,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Result<&SpendingTransaction, OpenReason> {
        let mut client = Client::new(&mut self.transport, cancelled);
        client.check_cancelled().map_err(open_reason)?;
        if self
            .spending
            .as_ref()
            .is_none_or(|cached| cached.identity != identity)
        {
            report_fetch(FetchPhase::InputList);
            let id = identity.occurrence;
            let txid = client
                .transaction_at(id.block_hash, id.position)
                .map_err(open_reason)?;
            if txid != identity.txid {
                return Err(OpenReason::Inconsistent);
            }
            let transaction = client.transaction(txid).map_err(open_reason)?;
            let (height, block_hash) = block_at_cutoff(&transaction, self.cutoff)?;
            if height != identity.block_height
                || block_hash != id.block_hash
                || id.position == 0
                || transaction.is_coinbase()
            {
                return Err(OpenReason::Inconsistent);
            }
            let inputs = transaction.outpoints().map_err(open_reason)?;
            self.spending = Some(SpendingTransaction { identity, inputs });
        }
        self.spending.as_ref().ok_or(OpenReason::Unavailable)
    }
}

impl<T: Transport> Source for EsploraInputSource<T> {
    fn inputs(&mut self, transaction: TransactionIdentity) -> Option<Vec<OutPoint>> {
        self.inputs_cancellable(transaction, &AtomicBool::new(false))
    }

    fn resolve(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
    ) -> Result<Output, OpenReason> {
        self.resolve_cancellable(spending, input_index, previous, &AtomicBool::new(false))
    }

    fn inputs_cancellable(
        &mut self,
        transaction: TransactionIdentity,
        cancelled: &AtomicBool,
    ) -> Option<Vec<OutPoint>> {
        self.inputs_with_fetch_progress(transaction, cancelled, &mut |_| {})
    }

    fn resolve_cancellable(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
        cancelled: &AtomicBool,
    ) -> Result<Output, OpenReason> {
        self.resolve_with_fetch_progress(spending, input_index, previous, cancelled, &mut |_| {})
    }

    fn inputs_with_fetch_progress(
        &mut self,
        transaction: TransactionIdentity,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Option<Vec<OutPoint>> {
        self.spending_transaction(transaction, cancelled, report_fetch)
            .ok()
            .map(|spending| spending.inputs.clone())
    }

    fn resolve_with_fetch_progress(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Result<Output, OpenReason> {
        let mut outcome = Err(OpenReason::Pending);
        self.resolve_inputs(
            spending,
            &[(input_index, previous)],
            cancelled,
            &mut |event| match event {
                InputResolution::Fetch(phase) => report_fetch(phase),
                InputResolution::Finished { result, .. } => outcome = result,
            },
        );
        outcome
    }

    fn resolve_inputs(
        &mut self,
        spending: TransactionIdentity,
        inputs: &[(usize, OutPoint)],
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(InputResolution),
    ) {
        let mut patterns = HashMap::new();
        let mut prefetched = HashMap::<Hash, ReadResult<Transaction>>::new();
        for (offset, &(input_index, previous)) in inputs.iter().enumerate() {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            // Publish the current result as soon as its position is known, even
            // while transactions for following inputs are still being fetched.
            let outcome = (|| -> Result<(), OpenReason> {
                let spender = self.spending_transaction(spending, cancelled, &mut |phase| {
                    report(InputResolution::Fetch(phase));
                })?;
                if spender.inputs.get(input_index) != Some(&previous) {
                    return Err(OpenReason::Inconsistent);
                }
                let publish = |result| InputResolution::Finished {
                    input_index,
                    result,
                };
                if let Some(output) = self.resolved_outputs.get(&previous) {
                    let result = if output.id.transaction.precedes(
                        output.block_height,
                        spending.occurrence,
                        spending.block_height,
                    ) {
                        Ok(output.clone())
                    } else {
                        Err(OpenReason::Inconsistent)
                    };
                    report(publish(result));
                    return Ok(());
                }

                let mut client = Client::new(&mut self.transport, cancelled);
                let candidate = match prefetched.remove(&previous.txid) {
                    Some(result) => result,
                    None => {
                        report(InputResolution::Fetch(FetchPhase::PredecessorTransaction));
                        client.transaction(previous.txid)
                    }
                }
                .map_err(open_reason)?;
                let (height, block_hash) = block_at_cutoff(&candidate, self.cutoff)?;
                candidate.check_shape().map_err(open_reason)?;
                let mut make_output = |positions: &HashMap<Hash, u32>| {
                    predecessor_output(
                        &candidate,
                        positions,
                        previous,
                        height,
                        block_hash,
                        spending,
                        &mut patterns,
                    )
                };

                let mut completed = None;
                if let Some((_, positions)) = self
                    .block_positions
                    .take()
                    .filter(|(block, _)| *block == block_hash)
                {
                    let output = make_output(&positions)?;
                    completed = Some((positions, output.clone()));
                    report(publish(Ok(output)));
                } else {
                    report(InputResolution::Fetch(FetchPhase::PredecessorBlockPosition));
                    let checked = &self.spending.as_ref().expect("checked spender").inputs;
                    let mut next_inputs = Vec::<(usize, Hash)>::new();
                    for &(next_index, next) in
                        inputs[offset + 1..].iter().take(client.batch_size() - 1)
                    {
                        if checked.get(next_index) == Some(&next)
                            && next.txid != previous.txid
                            && !self.resolved_outputs.contains_key(&next)
                            && !prefetched.contains_key(&next.txid)
                            && !next_inputs.iter().any(|&(_, txid)| txid == next.txid)
                        {
                            next_inputs.push((next_index, next.txid));
                        }
                    }
                    let paths: Vec<_> = std::iter::once(positions_path(block_hash))
                        .chain(next_inputs.iter().map(|&(_, txid)| transaction_path(txid)))
                        .collect();
                    let mut responses = 0;
                    let batch = client.get_many(&paths, |body| {
                        if responses == 0 {
                            let result = body
                                .and_then(|body| parse_positions(&body))
                                .map_err(open_reason)
                                .and_then(|positions| {
                                    let output = make_output(&positions)?;
                                    completed = Some((positions, output.clone()));
                                    Ok(output)
                                });
                            report(publish(result));
                            if !next_inputs.is_empty() {
                                report(InputResolution::Fetch(FetchPhase::PredecessorTransaction));
                            }
                        } else {
                            let (_, txid) = next_inputs[responses - 1];
                            prefetched
                                .insert(txid, body.and_then(|body| parse_transaction(txid, &body)));
                        }
                        responses += 1;
                        true
                    });
                    if responses == 0 {
                        batch.map_err(open_reason)?;
                    } else if cancelled.load(Ordering::Relaxed)
                        && let Some(&(next_index, _)) = next_inputs.get(responses - 1)
                        && Some(next_index) == inputs.get(offset + 1).map(|&(index, _)| index)
                    {
                        report(InputResolution::Finished {
                            input_index: next_index,
                            result: Err(OpenReason::Pending),
                        });
                    }
                }
                if let Some((positions, output)) = completed {
                    self.block_positions = Some((block_hash, positions));
                    if self.resolved_order.len() == RESOLVED_OUTPUT_CACHE_CAPACITY
                        && let Some(oldest) = self.resolved_order.pop_front()
                    {
                        self.resolved_outputs.remove(&oldest);
                    }
                    self.resolved_order.push_back(previous);
                    self.resolved_outputs.insert(previous, output);
                }
                Ok(())
            })();
            if let Err(reason) = outcome {
                report(InputResolution::Finished {
                    input_index,
                    result: Err(reason),
                });
            }
        }
    }
}

fn predecessor_output(
    candidate: &Transaction,
    positions: &HashMap<Hash, u32>,
    previous: OutPoint,
    height: u32,
    block_hash: Hash,
    spending: TransactionIdentity,
    patterns: &mut HashMap<HistoricalTransaction, Option<Arc<TransactionPattern>>>,
) -> Result<Output, OpenReason> {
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
    if !transaction.precedes(height, spending.occurrence, spending.block_height) {
        return Err(OpenReason::Inconsistent);
    }
    let script = candidate
        .output_script(previous.index)
        .map_err(open_reason)?;
    let pattern = patterns
        .entry(transaction)
        .or_insert_with(|| candidate.pattern());
    Ok(Output {
        id: OutputId {
            transaction,
            index: previous.index,
        },
        txid: previous.txid,
        block_height: height,
        coinbase,
        metadata: candidate.output_metadata(previous.index, &script, pattern.clone()),
    })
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
