use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

use bitcoin::ScriptBuf;

use crate::{
    AddressHistory, AddressHistorySource, Ancestry, ChainCutoff, CoinbaseDistribution,
    CoinbaseSummary, GraphStatistics, HistoryIssue, HistoryProgress, HistoryStatus, LayerProgress,
    LayerUpdate, MainnetAddressError, Source, address_history::mainnet_output_script,
};

/// Supplies the cutoff and address history for a new analysis.
pub trait AnalysisHistorySource: AddressHistorySource {
    fn latest_cutoff(&mut self, cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryStatus>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisStartProgress {
    CutoffResolved(ChainCutoff),
    History(HistoryProgress),
}

/// A validated new analysis with its age reference captured before any source lookup.
pub struct AnalysisStart {
    address: String,
    script: ScriptBuf,
    started_at: SystemTime,
}

impl AnalysisStart {
    pub fn new(address: &str) -> Result<Self, MainnetAddressError> {
        let started_at = SystemTime::now();
        let address = address.trim();
        Ok(Self {
            address: address.to_owned(),
            script: mainnet_output_script(address)?,
            started_at,
        })
    }

    /// Resolves the cutoff and loads layer zero on the calling worker.
    /// An error here means the cutoff could not be established.
    pub fn load_cancellable(
        self,
        source: &mut dyn AnalysisHistorySource,
        cancelled: &AtomicBool,
        mut report_progress: impl FnMut(AnalysisStartProgress),
    ) -> Result<Analysis, HistoryStatus> {
        let cancelled_status = HistoryStatus::Interrupted(HistoryIssue::Cancelled);
        if cancelled.load(Ordering::Relaxed) {
            return Err(cancelled_status);
        }
        let cutoff = source.latest_cutoff(cancelled);
        if cancelled.load(Ordering::Relaxed) {
            return Err(cancelled_status);
        }
        let cutoff = cutoff?;
        report_progress(AnalysisStartProgress::CutoffResolved(cutoff));
        Ok(HistoryRequest {
            start: self,
            cutoff,
        }
        .load_cancellable(source, cancelled, |progress| {
            report_progress(AnalysisStartProgress::History(progress));
        }))
    }
}

/// A validated history request that retains its cutoff and age reference while queued.
pub struct HistoryRequest {
    start: AnalysisStart,
    cutoff: ChainCutoff,
}

impl HistoryRequest {
    pub fn new(address: &str, cutoff: ChainCutoff) -> Result<Self, MainnetAddressError> {
        Ok(Self {
            start: AnalysisStart::new(address)?,
            cutoff,
        })
    }

    pub fn load(self, source: &mut dyn AddressHistorySource) -> Analysis {
        let history = source.history(self.start.script.as_bytes(), self.cutoff);
        self.into_analysis(history)
    }

    pub fn load_cancellable(
        self,
        source: &mut dyn AddressHistorySource,
        cancelled: &AtomicBool,
        mut report_progress: impl FnMut(HistoryProgress),
    ) -> Analysis {
        let history = source.history_cancellable(
            self.start.script.as_bytes(),
            self.cutoff,
            cancelled,
            &mut report_progress,
        );
        self.into_analysis(history)
    }

    fn into_analysis(self, history: AddressHistory) -> Analysis {
        let graph = Ancestry::new(history.outputs);
        Analysis {
            address: self.start.address,
            cutoff: history.cutoff,
            history_status: history.status,
            started_at: self.start.started_at,
            statistics: graph.statistics(),
            coinbase_summary: graph.coinbase_summary(),
            graph,
        }
    }
}

/// The state and commands for one analysis at a fixed chain cutoff.
#[derive(Clone)]
pub struct Analysis {
    address: String,
    cutoff: ChainCutoff,
    history_status: HistoryStatus,
    started_at: SystemTime,
    graph: Ancestry,
    statistics: GraphStatistics,
    coinbase_summary: CoinbaseSummary,
}

impl Analysis {
    pub fn load(
        address: &str,
        cutoff: ChainCutoff,
        source: &mut dyn AddressHistorySource,
    ) -> Result<Self, MainnetAddressError> {
        Ok(HistoryRequest::new(address, cutoff)?.load(source))
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn cutoff(&self) -> ChainCutoff {
        self.cutoff
    }

    pub fn history_status(&self) -> HistoryStatus {
        self.history_status
    }

    pub fn started_at(&self) -> SystemTime {
        self.started_at
    }

    pub fn can_trace(&self) -> bool {
        self.history_status.permits_tracing()
    }

    pub fn graph(&self) -> &Ancestry {
        &self.graph
    }

    pub fn statistics(&self) -> &GraphStatistics {
        &self.statistics
    }

    pub fn coinbase_distribution(&self) -> &CoinbaseDistribution {
        &self.coinbase_summary.distribution
    }

    pub fn coinbase_summary(&self) -> &CoinbaseSummary {
        &self.coinbase_summary
    }

    /// Runs the requested layer when history coverage permits tracing.
    /// Returns whether the command was accepted.
    pub fn trace_layer(&mut self, layer: usize, source: &mut dyn Source) -> bool {
        self.trace_layer_while(layer, source, || true)
    }

    /// Runs the requested layer while permitted to start another output.
    /// Returns whether history coverage allowed the command.
    pub fn trace_layer_while(
        &mut self,
        layer: usize,
        source: &mut dyn Source,
        should_continue: impl FnMut() -> bool,
    ) -> bool {
        self.trace_layer_with_progress(layer, source, should_continue, |_| {})
    }

    /// Reports progress when history coverage permits tracing the requested layer.
    /// Returns whether the command was accepted.
    pub fn trace_layer_with_progress(
        &mut self,
        layer: usize,
        source: &mut dyn Source,
        should_continue: impl FnMut() -> bool,
        report_progress: impl FnMut(LayerProgress),
    ) -> bool {
        self.trace(|graph| {
            graph.trace_layer_with_progress(layer, source, should_continue, report_progress);
        })
    }

    /// Reports progress and passes the cancellation signal to ancestry lookups.
    /// Returns whether history coverage allowed the command.
    pub fn trace_layer_cancellable(
        &mut self,
        layer: usize,
        source: &mut dyn Source,
        cancelled: &AtomicBool,
        report_progress: impl FnMut(LayerProgress),
    ) -> bool {
        self.trace(|graph| graph.trace_layer_cancellable(layer, source, cancelled, report_progress))
    }

    /// Reports output and input progress and fetch phases when history coverage permits tracing.
    pub fn trace_layer_with_updates(
        &mut self,
        layer: usize,
        source: &mut dyn Source,
        cancelled: &AtomicBool,
        report_update: impl FnMut(LayerUpdate),
    ) -> bool {
        self.trace(|graph| graph.trace_layer_with_updates(layer, source, cancelled, report_update))
    }

    /// Traces only the open inputs of the output at the given stable graph index.
    /// Returns whether the index, inspection status and history coverage permit tracing.
    pub fn trace_node_with_updates(
        &mut self,
        index: usize,
        source: &mut dyn Source,
        cancelled: &AtomicBool,
        report_update: impl FnMut(LayerUpdate),
    ) -> bool {
        let Some(node) = self.graph.nodes().get(index) else {
            return false;
        };
        if node.inspection.is_complete() {
            return false;
        }
        self.trace(|graph| graph.trace_node_with_updates(index, source, cancelled, report_update))
    }

    fn trace(&mut self, trace_graph: impl FnOnce(&mut Ancestry)) -> bool {
        if !self.can_trace() {
            return false;
        }
        trace_graph(&mut self.graph);
        self.statistics = self.graph.statistics();
        self.coinbase_summary = self.graph.coinbase_summary();
        true
    }
}
