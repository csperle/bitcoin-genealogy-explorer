use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    ChainCutoff, FetchPhase, HistoricalTransaction, HistoryError, HistoryIssue, InputResolution,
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

#[derive(Default)]
struct ResolutionState {
    patterns: HashMap<HistoricalTransaction, Option<Arc<TransactionPattern>>>,
    prefetched: HashMap<Hash, ReadResult<Transaction>>,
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

    fn cached_output(
        &self,
        spending: TransactionIdentity,
        previous: OutPoint,
    ) -> Option<Result<Output, OpenReason>> {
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

    fn plan_predecessor_batch(
        &self,
        inputs: &[(usize, OutPoint)],
        offset: usize,
        previous: OutPoint,
        block_hash: Hash,
        prefetched: &HashMap<Hash, ReadResult<Transaction>>,
    ) -> (Vec<(usize, Hash)>, Vec<String>) {
        let checked = &self.spending.as_ref().expect("checked spender").inputs;
        let batch_size = self.transport.batch_size().max(1);
        let mut next_inputs = Vec::<(usize, Hash)>::new();
        for &(next_index, next) in inputs[offset + 1..]
            .iter()
            .take(batch_size.saturating_sub(1))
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
        let paths = std::iter::once(positions_path(block_hash))
            .chain(next_inputs.iter().map(|&(_, txid)| transaction_path(txid)))
            .collect();
        (next_inputs, paths)
    }

    fn resolve_input(
        &mut self,
        spending: TransactionIdentity,
        inputs: &[(usize, OutPoint)],
        offset: usize,
        state: &mut ResolutionState,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(InputResolution),
    ) -> Result<(), OpenReason> {
        let (input_index, previous) = inputs[offset];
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
        if let Some(result) = self.cached_output(spending, previous) {
            report(publish(result));
            return Ok(());
        }

        let candidate = match state.prefetched.remove(&previous.txid) {
            Some(result) => result,
            None => {
                report(InputResolution::Fetch(FetchPhase::PredecessorTransaction));
                Client::new(&mut self.transport, cancelled).transaction(previous.txid)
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
                &mut state.patterns,
            )
        };

        let cached_result = self
            .block_positions
            .as_ref()
            .filter(|(block, _)| *block == block_hash)
            .map(|(_, positions)| {
                let positions_valid =
                    checked_block_position(&candidate, positions, previous.txid).is_ok();
                (positions_valid, make_output(positions))
            });
        if let Some((positions_valid, result)) = cached_result {
            match result {
                Ok(output) => {
                    report(publish(Ok(output.clone())));
                    self.cache_output(previous, output);
                }
                Err(reason) => {
                    if !positions_valid {
                        self.block_positions = None;
                    }
                    report(publish(Err(reason)));
                }
            }
            return Ok(());
        }

        report(InputResolution::Fetch(FetchPhase::PredecessorBlockPosition));
        let (next_inputs, paths) =
            self.plan_predecessor_batch(inputs, offset, previous, block_hash, &state.prefetched);
        let mut client = Client::new(&mut self.transport, cancelled);
        let mut responses = 0;
        let mut fetched_positions = None;
        let mut completed_output = None;
        let batch = client.get_many(&paths, |body| {
            if responses == 0 {
                let result = body
                    .and_then(|body| parse_positions(&body))
                    .map_err(open_reason)
                    .and_then(|positions| {
                        let positions_valid =
                            checked_block_position(&candidate, &positions, previous.txid).is_ok();
                        let output = make_output(&positions);
                        if positions_valid {
                            fetched_positions = Some(positions);
                        }
                        if let Ok(output) = &output {
                            completed_output = Some(output.clone());
                        }
                        output
                    });
                report(publish(result));
                if !next_inputs.is_empty() {
                    report(InputResolution::Fetch(FetchPhase::PredecessorTransaction));
                }
            } else {
                let (_, txid) = next_inputs[responses - 1];
                state
                    .prefetched
                    .insert(txid, body.and_then(|body| parse_transaction(txid, &body)));
            }
            responses += 1;
            true
        });
        if let Some(positions) = fetched_positions {
            self.block_positions = Some((block_hash, positions));
        }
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
        if let Some(output) = completed_output {
            self.cache_output(previous, output);
        }
        Ok(())
    }
}

impl<T: Transport> Source for EsploraInputSource<T> {
    fn inputs(
        &mut self,
        transaction: TransactionIdentity,
        cancelled: &AtomicBool,
        report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Result<Vec<OutPoint>, OpenReason> {
        self.spending_transaction(transaction, cancelled, report_fetch)
            .map(|spending| spending.inputs.clone())
    }

    fn resolve(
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
        let mut state = ResolutionState::default();
        for (offset, &(input_index, _)) in inputs.iter().enumerate() {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            // Publish the current result as soon as its position is known, even
            // while transactions for following inputs are still being fetched.
            let outcome =
                self.resolve_input(spending, inputs, offset, &mut state, cancelled, report);
            if let Err(reason) = outcome {
                report(InputResolution::Finished {
                    input_index,
                    result: Err(reason),
                });
            }
        }
    }
}

fn checked_block_position(
    candidate: &Transaction,
    positions: &HashMap<Hash, u32>,
    txid: Hash,
) -> Result<(u32, bool), OpenReason> {
    let &position = positions.get(&txid).ok_or(OpenReason::Inconsistent)?;
    let coinbase = candidate.is_coinbase();
    if coinbase != (position == 0) {
        return Err(OpenReason::Inconsistent);
    }
    Ok((position, coinbase))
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
    let (position, coinbase) = checked_block_position(candidate, positions, previous.txid)?;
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

fn open_reason(error: HistoryError) -> OpenReason {
    match error {
        HistoryError::Interrupted(HistoryIssue::Cancelled) => OpenReason::Pending,
        HistoryError::Interrupted(_) | HistoryError::Unverifiable(HistoryIssue::HttpStatus(_)) => {
            OpenReason::Unavailable
        }
        HistoryError::Unverifiable(_) => OpenReason::Inconsistent,
    }
}
