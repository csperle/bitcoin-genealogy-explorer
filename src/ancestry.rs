use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{Output, SpendStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HistoricalTransaction {
    pub block_hash: [u8; 32],
    pub position: u32,
}

impl HistoricalTransaction {
    pub(crate) fn precedes(self, height: u32, other: Self, other_height: u32) -> bool {
        if self.block_hash == other.block_hash {
            height == other_height && self.position < other.position
        } else {
            height < other_height
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputId {
    pub transaction: HistoricalTransaction,
    pub index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutPoint {
    pub txid: [u8; 32],
    pub index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenReason {
    Pending,
    Unavailable,
    Ambiguous,
    Inconsistent,
}

/// The active fetch within an attempt to inspect an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchPhase {
    InputList,
    PredecessorTransaction,
    PredecessorBlockPosition,
}

/// Fetch phases and completed results for the open inputs of one transaction.
pub enum InputResolution {
    Fetch(FetchPhase),
    Finished {
        input_index: usize,
        result: Result<Output, OpenReason>,
    },
}

/// The occurrence and expected transaction data already known to the graph.
/// Sources must verify all three fields before using a spending transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionIdentity {
    pub occurrence: HistoricalTransaction,
    pub txid: [u8; 32],
    pub block_height: u32,
}

/// Supplies confirmed data from the same chain snapshot as the starting outputs.
pub trait Source {
    /// Returns all input references in transaction order, or None when unavailable.
    fn inputs(&mut self, transaction: TransactionIdentity) -> Option<Vec<OutPoint>>;

    /// Resolves a reference in the context of the spending transaction.
    fn resolve(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
    ) -> Result<Output, OpenReason>;

    /// Blocking adapters can observe the signal while fetching input references.
    /// The engine discards the result if the call returns after cancellation.
    fn inputs_cancellable(
        &mut self,
        transaction: TransactionIdentity,
        _cancelled: &AtomicBool,
    ) -> Option<Vec<OutPoint>> {
        self.inputs(transaction)
    }

    /// Blocking adapters can observe the signal while resolving a predecessor.
    /// The engine discards the result if the call returns after cancellation.
    fn resolve_cancellable(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
        _cancelled: &AtomicBool,
    ) -> Result<Output, OpenReason> {
        self.resolve(spending, input_index, previous)
    }

    /// Sources that expose fetch phases report them before starting the corresponding work.
    fn inputs_with_fetch_progress(
        &mut self,
        transaction: TransactionIdentity,
        cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Option<Vec<OutPoint>> {
        self.inputs_cancellable(transaction, cancelled)
    }

    /// Sources that expose fetch phases report them before starting the corresponding work.
    fn resolve_with_fetch_progress(
        &mut self,
        spending: TransactionIdentity,
        input_index: usize,
        previous: OutPoint,
        cancelled: &AtomicBool,
        _report_fetch: &mut dyn FnMut(FetchPhase),
    ) -> Result<Output, OpenReason> {
        self.resolve_cancellable(spending, input_index, previous, cancelled)
    }

    /// Resolves open inputs in order. Report each result once before moving on,
    /// and stop when cancelled. Implementations may fetch independent data early.
    fn resolve_inputs(
        &mut self,
        spending: TransactionIdentity,
        inputs: &[(usize, OutPoint)],
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(InputResolution),
    ) {
        for &(input_index, previous) in inputs {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let result = self.resolve_with_fetch_progress(
                spending,
                input_index,
                previous,
                cancelled,
                &mut |phase| report(InputResolution::Fetch(phase)),
            );
            report(InputResolution::Finished {
                input_index,
                result,
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub previous: OutPoint,
    /// A successful resolution holds the predecessor's stable index in the graph.
    pub predecessor: Result<usize, OpenReason>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inspection {
    Pending,
    Coinbase,
    Unavailable,
    Inconsistent,
    Inputs(Vec<Input>),
}

impl Inspection {
    pub fn is_complete(&self) -> bool {
        match self {
            Self::Coinbase => true,
            Self::Inputs(inputs) => inputs.iter().all(|input| input.predecessor.is_ok()),
            _ => false,
        }
    }
}

/// Progress through the fixed set of outputs selected at the start of a layer step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerProgress {
    pub total: usize,
    pub processed: usize,
    /// Processed outputs whose inspection is still incomplete.
    pub unresolved: usize,
}

/// Progress through the open inputs of the outputs selected for a layer step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerInputProgress {
    /// Unknown until every remaining input list has a count or has failed to load.
    pub total: Option<usize>,
    pub processed: usize,
    pub unresolved: usize,
    /// Outputs whose input lists could not be loaded and whose input counts are unknown.
    pub unavailable_outputs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerUpdate {
    /// Reports output counts before the first output or after an attempt.
    Progress(LayerProgress),
    /// Reports the input count and each completed input attempt.
    InputProgress(LayerInputProgress),
    Fetch(FetchPhase),
}

#[derive(Default)]
struct InputProgressTracker {
    known_total: usize,
    unknown_counts: usize,
    processed: usize,
    unresolved: usize,
    unavailable_outputs: usize,
}

impl InputProgressTracker {
    fn update_count(&mut self, expected: Option<usize>, actual: usize) {
        if let Some(expected) = expected {
            self.known_total -= expected;
        } else {
            self.unknown_counts -= 1;
        }
        self.known_total += actual;
    }

    fn report(&self, report_update: &mut impl FnMut(LayerUpdate)) {
        report_update(LayerUpdate::InputProgress(LayerInputProgress {
            total: (self.unknown_counts == 0).then_some(self.known_total),
            processed: self.processed,
            unresolved: self.unresolved,
            unavailable_outputs: self.unavailable_outputs,
        }));
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub output: Output,
    pub layer: usize,
    pub is_root: bool,
    pub inspection: Inspection,
    pub spend_status: SpendStatus,
}

impl Node {
    fn open_input_count(&self) -> Option<usize> {
        if let Some(inputs) = self.inputs() {
            Some(
                inputs
                    .iter()
                    .filter(|input| input.predecessor.is_err())
                    .count(),
            )
        } else {
            self.output.metadata.input_count.filter(|count| *count > 0)
        }
    }

    pub fn inputs(&self) -> Option<&[Input]> {
        match &self.inspection {
            Inspection::Inputs(inputs) => Some(inputs),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Ancestry {
    nodes: Vec<Node>,
    indices: HashMap<OutputId, usize>,
    root_count: usize,
}

impl Ancestry {
    /// Starts from the outputs of an already sufficiently complete address history.
    pub fn new(roots: impl IntoIterator<Item = Output>) -> Self {
        let mut graph = Self {
            nodes: Vec::new(),
            indices: HashMap::new(),
            root_count: 0,
        };
        for output in roots {
            graph.insert(output, true);
        }
        graph.root_count = graph.nodes.len();
        graph
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Finds all output indices matching a full Mainnet address or display-order TXID.
    pub fn search_outputs(&self, query: &str) -> Vec<usize> {
        let query = query.trim();
        let script = crate::address_history::mainnet_output_script(query).ok();
        let mut txid = [0; 32];
        let txid = hex::decode_to_slice(query, &mut txid).ok().map(|()| txid);
        if script.is_none() && txid.is_none() {
            return Vec::new();
        }

        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let output = &node.output;
                let matches_address = script
                    .as_ref()
                    .is_some_and(|script| output.metadata.script_pubkey.as_ref() == Some(script));
                (matches_address || txid == Some(output.txid)).then_some(index)
            })
            .collect()
    }

    pub fn edges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.nodes.iter().enumerate().flat_map(|(index, node)| {
            predecessors(node).map(move |predecessor| (index, predecessor))
        })
    }

    /// Offers the lowest layer with unattempted or interrupted work.
    /// Previously unsuccessful work remains available through explicit layer selection.
    pub fn next_layer(&self) -> Option<usize> {
        self.nodes
            .iter()
            .filter(|node| {
                node.inspection == Inspection::Pending
                    || node.inputs().is_some_and(|inputs| {
                        inputs
                            .iter()
                            .any(|input| input.predecessor == Err(OpenReason::Pending))
                    })
            })
            .map(|node| node.layer)
            .min()
    }

    pub fn open_layers(&self) -> Vec<usize> {
        let mut layers: Vec<_> = self
            .nodes
            .iter()
            .filter(|node| !node.inspection.is_complete())
            .map(|node| node.layer)
            .collect();
        layers.sort_unstable();
        layers.dedup();
        layers
    }

    pub fn paths_complete(&self) -> bool {
        self.nodes.iter().all(|node| node.inspection.is_complete())
    }

    pub fn trace_layer(&mut self, layer: usize, source: &mut (impl Source + ?Sized)) {
        self.trace_layer_while(layer, source, || true);
    }

    /// Checks before starting each output and retains the results of finished outputs.
    pub fn trace_layer_while(
        &mut self,
        layer: usize,
        source: &mut (impl Source + ?Sized),
        should_continue: impl FnMut() -> bool,
    ) {
        self.trace_layer_with_progress(layer, source, should_continue, |_| {});
    }

    /// Reports the work count before the first output and an update after each attempt.
    pub fn trace_layer_with_progress(
        &mut self,
        layer: usize,
        source: &mut (impl Source + ?Sized),
        should_continue: impl FnMut() -> bool,
        mut report_progress: impl FnMut(LayerProgress),
    ) {
        self.trace_layer_with_control(
            layer,
            source,
            &AtomicBool::new(false),
            should_continue,
            |update| {
                if let LayerUpdate::Progress(progress) = update {
                    report_progress(progress);
                }
            },
        );
    }

    /// Retains resolved inputs and leaves interrupted work pending for a retry.
    pub fn trace_layer_cancellable(
        &mut self,
        layer: usize,
        source: &mut (impl Source + ?Sized),
        cancelled: &AtomicBool,
        mut report_progress: impl FnMut(LayerProgress),
    ) {
        self.trace_layer_with_updates(layer, source, cancelled, |update| {
            if let LayerUpdate::Progress(progress) = update {
                report_progress(progress);
            }
        });
    }

    /// Reports output and input progress and any fetch phases exposed by the source.
    pub fn trace_layer_with_updates(
        &mut self,
        layer: usize,
        source: &mut (impl Source + ?Sized),
        cancelled: &AtomicBool,
        report_update: impl FnMut(LayerUpdate),
    ) {
        self.trace_layer_with_control(layer, source, cancelled, || true, report_update);
    }

    fn trace_layer_with_control(
        &mut self,
        layer: usize,
        source: &mut (impl Source + ?Sized),
        cancelled: &AtomicBool,
        should_continue: impl FnMut() -> bool,
        report_update: impl FnMut(LayerUpdate),
    ) {
        let work: Vec<_> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.layer == layer && !node.inspection.is_complete())
            .map(|(index, node)| (index, node.open_input_count()))
            .collect();
        self.trace_work(&work, source, cancelled, should_continue, report_update);
    }

    pub(crate) fn trace_node_with_updates(
        &mut self,
        index: usize,
        source: &mut dyn Source,
        cancelled: &AtomicBool,
        report_update: impl FnMut(LayerUpdate),
    ) {
        let work = [(index, self.nodes[index].open_input_count())];
        self.trace_work(&work, source, cancelled, || true, report_update);
    }

    fn trace_work(
        &mut self,
        work: &[(usize, Option<usize>)],
        source: &mut (impl Source + ?Sized),
        cancelled: &AtomicBool,
        mut should_continue: impl FnMut() -> bool,
        mut report_update: impl FnMut(LayerUpdate),
    ) {
        let mut progress = LayerProgress {
            total: work.len(),
            ..LayerProgress::default()
        };
        let mut input_progress = InputProgressTracker::default();
        for &(_, expected) in work {
            if let Some(count) = expected {
                input_progress.known_total += count;
            } else {
                input_progress.unknown_counts += 1;
            }
        }
        report_update(LayerUpdate::Progress(progress));
        input_progress.report(&mut report_update);
        for &(index, expected) in work {
            if cancelled.load(Ordering::Relaxed) || !should_continue() {
                break;
            }
            self.trace_node(
                index,
                expected,
                source,
                cancelled,
                &mut input_progress,
                &mut report_update,
            );
            progress.processed += 1;
            progress.unresolved += usize::from(!self.nodes[index].inspection.is_complete());
            report_update(LayerUpdate::Progress(progress));
        }
        if progress.processed != 0 {
            self.update_layers();
        }
    }

    fn trace_node(
        &mut self,
        index: usize,
        expected: Option<usize>,
        source: &mut (impl Source + ?Sized),
        cancelled: &AtomicBool,
        progress: &mut InputProgressTracker,
        report_update: &mut impl FnMut(LayerUpdate),
    ) {
        let output = &self.nodes[index].output;
        let spending = TransactionIdentity {
            occurrence: output.id.transaction,
            txid: output.txid,
            block_height: output.block_height,
        };
        let mut inputs = match &mut self.nodes[index].inspection {
            Inspection::Inputs(inputs) => std::mem::take(inputs),
            inspection => {
                let references =
                    source.inputs_with_fetch_progress(spending, cancelled, &mut |phase| {
                        report_update(LayerUpdate::Fetch(phase));
                    });
                if cancelled.load(Ordering::Relaxed) {
                    *inspection = Inspection::Pending;
                    return;
                }
                match references {
                    Some(references) if !references.is_empty() => {
                        if expected != Some(references.len()) {
                            progress.update_count(expected, references.len());
                            progress.report(report_update);
                        }
                        references
                            .into_iter()
                            .map(|previous| Input {
                                previous,
                                predecessor: Err(OpenReason::Pending),
                            })
                            .collect()
                    }
                    missing => {
                        *inspection = if missing.is_some() {
                            Inspection::Inconsistent
                        } else {
                            Inspection::Unavailable
                        };
                        if let Some(count) = expected {
                            progress.processed += count;
                            progress.unresolved += count;
                        } else {
                            progress.update_count(None, 0);
                            progress.unavailable_outputs += 1;
                        }
                        progress.report(report_update);
                        return;
                    }
                }
            }
        };

        let open: Vec<_> = inputs
            .iter()
            .enumerate()
            .filter(|(_, input)| input.predecessor.is_err())
            .map(|(index, input)| (index, input.previous))
            .collect();
        let mut expected = open.iter().peekable();
        source.resolve_inputs(spending, &open, cancelled, &mut |event| match event {
            InputResolution::Fetch(phase) => report_update(LayerUpdate::Fetch(phase)),
            InputResolution::Finished {
                input_index,
                result,
            } => {
                if expected
                    .peek()
                    .is_none_or(|(index, _)| *index != input_index)
                {
                    return;
                }
                expected.next();
                let input = &mut inputs[input_index];
                input.predecessor = if cancelled.load(Ordering::Relaxed) {
                    Err(OpenReason::Pending)
                } else {
                    result.and_then(|candidate| {
                        self.add_predecessor(index, input.previous, candidate)
                    })
                };
                progress.processed += 1;
                progress.unresolved += usize::from(input.predecessor.is_err());
                progress.report(report_update);
            }
        });
        self.nodes[index].inspection = Inspection::Inputs(inputs);
    }

    fn add_predecessor(
        &mut self,
        spending_index: usize,
        reference: OutPoint,
        candidate: Output,
    ) -> Result<usize, OpenReason> {
        let spending = &self.nodes[spending_index].output;
        let earlier = candidate.id.transaction.precedes(
            candidate.block_height,
            spending.id.transaction,
            spending.block_height,
        );
        if !earlier || reference.txid != candidate.txid || reference.index != candidate.id.index {
            return Err(OpenReason::Inconsistent);
        }
        let index = if let Some(&index) = self.indices.get(&candidate.id) {
            let output = &mut self.nodes[index].output;
            if output.txid != candidate.txid
                || output.block_height != candidate.block_height
                || output.coinbase != candidate.coinbase
            {
                return Err(OpenReason::Inconsistent);
            }
            output.metadata.fill_missing(candidate.metadata);
            index
        } else {
            self.insert(candidate, false)
        };
        self.nodes[index].spend_status = SpendStatus::Spent;
        Ok(index)
    }

    fn insert(&mut self, output: Output, is_root: bool) -> usize {
        *self.indices.entry(output.id).or_insert_with(|| {
            let index = self.nodes.len();
            self.nodes.push(Node {
                layer: if is_root { 0 } else { usize::MAX },
                is_root,
                inspection: if output.coinbase {
                    Inspection::Coinbase
                } else {
                    Inspection::Pending
                },
                spend_status: output.metadata.history_spend_status,
                output,
            });
            index
        })
    }

    fn update_layers(&mut self) {
        let mut distances = vec![usize::MAX; self.nodes.len()];
        distances[..self.root_count].fill(0);
        let mut queue: VecDeque<_> = (0..self.root_count).collect();
        while let Some(index) = queue.pop_front() {
            for target in predecessors(&self.nodes[index]) {
                if distances[target] == usize::MAX {
                    distances[target] = distances[index] + 1;
                    queue.push_back(target);
                }
            }
        }
        for (node, distance) in self.nodes.iter_mut().zip(distances) {
            node.layer = distance;
        }
    }
}

pub(crate) fn predecessors(node: &Node) -> impl Iterator<Item = usize> + '_ {
    node.inputs()
        .into_iter()
        .flatten()
        .filter_map(|input| input.predecessor.ok())
}
