use super::{
    rpc::{FETCH_GROUP_SIZE, Prefetched, Request, check_cancelled},
    transactions::Confirmed,
    *,
};
use crate::{
    FetchPhase, InputResolution, OpenReason, OutPoint, Output, TransactionIdentity,
    has_ambiguous_mainnet_txid,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet, VecDeque};

const RESOLVED_OUTPUT_CACHE_CAPACITY: usize = 4096;

pub(crate) struct Inputs {
    rpc: Rpc,
    cutoff: ChainCutoff,
    spending: Option<Spending>,
    resolved_outputs: HashMap<OutPoint, Output>,
    resolved_order: VecDeque<OutPoint>,
}

struct Spending {
    id: TransactionIdentity,
    inputs: Vec<OutPoint>,
    by_parent: HashMap<[u8; 32], Vec<OutPoint>>,
}

#[derive(Deserialize)]
struct Verbose {
    hex: String,
    blockhash: String,
    confirmations: u32,
}

#[derive(Default)]
struct Group {
    verbose: HashMap<[u8; 32], Result<Verbose>>,
    tip: Option<ChainCutoff>,
    verification: Prefetched,
}

impl Verbose {
    fn height_at(&self, tip: ChainCutoff) -> Option<u32> {
        tip.height.checked_sub(self.confirmations.checked_sub(1)?)
    }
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
        if self.resolved_outputs.contains_key(&previous) {
            return;
        }
        if self.resolved_order.len() == RESOLVED_OUTPUT_CACHE_CAPACITY
            && let Some(oldest) = self.resolved_order.pop_front()
        {
            self.resolved_outputs.remove(&oldest);
        }
        self.resolved_order.push_back(previous);
        self.resolved_outputs.insert(previous, output);
    }

    fn prepare_group(
        &mut self,
        id: TransactionIdentity,
        inputs: &[(usize, OutPoint)],
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(InputResolution),
    ) -> Result<Group> {
        let mut group = Group::default();
        let Some(spending) = self.spending.as_ref().filter(|cached| cached.id == id) else {
            return Ok(group);
        };
        let mut seen = HashSet::new();
        let txids: Vec<_> = inputs
            .iter()
            .filter_map(|&(index, prev)| {
                (spending.inputs.get(index) == Some(&prev)
                    && !self.resolved_outputs.contains_key(&prev)
                    && seen.insert(prev.txid))
                .then_some(prev.txid)
            })
            .collect();
        if txids.len() < 2 {
            return Ok(group);
        }
        report(InputResolution::Fetch(FetchPhase::PredecessorTransaction));
        let verbose = self
            .rpc
            .prefetch(txids.iter().copied().map(Request::Verbose), cancelled)?;
        group
            .verbose
            .extend(txids.iter().copied().filter_map(|txid| {
                verbose
                    .get::<Verbose>(Request::Verbose(txid))
                    .map(|entry| (txid, entry))
            }));
        if group.verbose.values().any(|value| {
            value
                .as_ref()
                .is_ok_and(|verbose| verbose.confirmations > 0)
        }) {
            report(InputResolution::Fetch(FetchPhase::PredecessorBlockPosition));
            let tip = match self.rpc.tip(cancelled) {
                Ok(tip) => tip,
                Err(HistoryError::Interrupted(HistoryIssue::Cancelled)) => {
                    return Err(HistoryError::Interrupted(HistoryIssue::Cancelled));
                }
                // A later input can still use its verbose data with a fresh tip.
                Err(_) => return Ok(group),
            };
            group.tip = Some(tip);
            let requests: Vec<_> = txids
                .into_iter()
                .filter_map(|txid| {
                    let height = group.verbose.get(&txid)?.as_ref().ok()?.height_at(tip)?;
                    (height <= id.block_height).then_some((txid, height))
                })
                .flat_map(|(txid, height)| self.rpc.verification_requests(txid, height))
                .collect();
            group.verification = self.rpc.prefetch(requests, cancelled)?;
        }
        Ok(group)
    }

    fn load_predecessor(
        &mut self,
        txid: [u8; 32],
        group: &mut Group,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(FetchPhase),
    ) -> Result<Confirmed> {
        let mut verbose = match group.verbose.remove(&txid) {
            Some(result) => result?,
            None => {
                report(FetchPhase::PredecessorTransaction);
                self.rpc
                    .read(Request::Verbose(txid), &Prefetched::default(), cancelled)?
            }
        };
        report(FetchPhase::PredecessorBlockPosition);
        let empty = Prefetched::default();
        let mut prefetched = &group.verification;
        let mut tip = group.tip;
        for attempt in 0..2 {
            if verbose.confirmations == 0 {
                return Err(UNAVAILABLE);
            }
            let current_tip = match tip {
                Some(tip) => tip,
                None => self.rpc.tip(cancelled)?,
            };
            if let Some(height) = verbose.height_at(current_tip) {
                let header = self.rpc.block_prefetched(height, prefetched, cancelled)?;
                if header.block_hash().to_string() == verbose.blockhash {
                    return self.rpc.verify(
                        &verbose.hex,
                        txid,
                        height,
                        self.cutoff,
                        prefetched,
                        cancelled,
                    );
                }
            }
            if attempt == 0 {
                verbose = self.rpc.read(Request::Verbose(txid), &empty, cancelled)?;
                tip = None;
                prefetched = &empty;
            }
        }
        Err(UNAVAILABLE)
    }

    fn checked_inputs(
        &mut self,
        id: TransactionIdentity,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(FetchPhase),
    ) -> Result<&[OutPoint]> {
        if self.spending.as_ref().is_none_or(|cached| cached.id != id) {
            report(FetchPhase::InputList);
            let tx = self
                .rpc
                .transaction(id.txid, id.block_height, self.cutoff, cancelled)?;
            if tx.identity != id || tx.tx.is_coinbase() {
                return Err(INCONSISTENT);
            }
            let inputs = tx.inputs()?;
            let mut by_parent = HashMap::<_, Vec<_>>::new();
            for &input in &inputs {
                by_parent.entry(input.txid).or_default().push(input);
            }
            self.spending = Some(Spending {
                id,
                inputs,
                by_parent,
            });
        }
        Ok(&self.spending.as_ref().unwrap().inputs)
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
        self.resolve_group_member(
            id,
            (index, prev),
            &mut Ok(Group::default()),
            cancelled,
            report,
        )
    }

    fn resolve_inputs(
        &mut self,
        id: TransactionIdentity,
        inputs: &[(usize, OutPoint)],
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(InputResolution),
    ) {
        for inputs in inputs.chunks(FETCH_GROUP_SIZE) {
            let mut group = None;
            let mut single = Ok(Group::default());
            for (offset, &(index, previous)) in inputs.iter().enumerate() {
                if check_cancelled(cancelled).is_err() {
                    return;
                }
                if group.is_none()
                    && !self.resolved_outputs.contains_key(&previous)
                    && self.spending.as_ref().is_some_and(|spending| {
                        spending.id == id && spending.inputs.get(index) == Some(&previous)
                    })
                {
                    group = Some(self.prepare_group(id, &inputs[offset..], cancelled, report));
                    if check_cancelled(cancelled).is_err() {
                        return;
                    }
                }
                let result = self.resolve_group_member(
                    id,
                    (index, previous),
                    group.as_mut().unwrap_or(&mut single),
                    cancelled,
                    &mut |phase| {
                        report(InputResolution::Fetch(phase));
                    },
                );
                report(InputResolution::Finished {
                    input_index: index,
                    result,
                });
            }
        }
    }
}

impl Inputs {
    fn resolve_group_member(
        &mut self,
        id: TransactionIdentity,
        (index, prev): (usize, OutPoint),
        group: &mut Result<Group>,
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
        let group = group.as_mut().map_err(|error| reason(*error))?;
        let tx = self
            .load_predecessor(prev.txid, group, cancelled, report)
            .map_err(reason)?;
        let height = tx.identity.block_height;
        let occurrence = tx.identity.occurrence;
        if !occurrence.precedes(height, id.occurrence, id.block_height) {
            return Err(OpenReason::Inconsistent);
        }
        if has_ambiguous_mainnet_txid(tx.tx.is_coinbase(), height) {
            return Err(OpenReason::Ambiguous);
        }
        let output = tx.output(prev.index).map_err(reason)?;
        // All these outpoints came from the same verified spending input list.
        // Retain their outputs so later groups can reuse this verification.
        if let Some(siblings) = self
            .spending
            .as_ref()
            .and_then(|spending| spending.by_parent.get(&prev.txid))
        {
            let related: Vec<_> = siblings
                .iter()
                .filter(|input| **input != prev)
                .filter_map(|input| tx.output(input.index).ok().map(|output| (*input, output)))
                .take(RESOLVED_OUTPUT_CACHE_CAPACITY - 1)
                .collect();
            for (input, output) in related {
                self.cache_output(input, output);
            }
        }
        self.cache_output(prev, output.clone());
        Ok(output)
    }
}
