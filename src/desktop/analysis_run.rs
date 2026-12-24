use super::{
    history_loader::{HistoryEvent, HistoryJob, HistoryLoader},
    layer_worker::{LayerEvent, LayerRequest, LayerTrace, LayerWorker, TraceTarget},
    run_types::{FailedStep, RouteId, RunId},
};
use crate::data_provider::DataProvider;
use bitcoin_genealogy_explorer::{
    Analysis, AnalysisStart, AnalysisStartProgress, ChainCutoff, HistoryProgress, HistoryStatus,
    esplora::TorSocksEndpoint,
};
use eframe::egui;
use std::sync::{Arc, atomic::AtomicBool, mpsc::TryRecvError};

pub(super) enum HistoryLoad {
    Idle,
    Running {
        loader: HistoryLoader,
        cancelled: Arc<AtomicBool>,
        cutoff: Option<ChainCutoff>,
        progress: Option<HistoryProgress>,
    },
    CutoffFailed(HistoryStatus),
    Unavailable,
}

impl HistoryLoad {
    pub(super) fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    pub(super) fn can_start(&self) -> bool {
        matches!(self, Self::Idle | Self::CutoffFailed(_) | Self::Unavailable)
    }
}

pub(super) struct AnalysisRun {
    pub(super) id: RunId,
    pub(super) label: String,
    pub(super) example: bool,
}

pub(super) struct AnalysisSession {
    pub(super) route_id: RouteId,
    next_run: u64,
    pub(super) run: Option<AnalysisRun>,
    pub(super) analysis: Option<Arc<Analysis>>,
    pub(super) history_load: HistoryLoad,
    pub(super) layer_trace: LayerTrace,
    pub(super) layer_worker: Option<LayerWorker>,
}

pub(super) enum Completion {
    Finished(FailedStep, Option<TorSocksEndpoint>),
    Unavailable,
}

impl Default for AnalysisSession {
    fn default() -> Self {
        Self {
            route_id: RouteId(0),
            next_run: 0,
            run: None,
            analysis: None,
            history_load: HistoryLoad::Idle,
            layer_worker: None,
            layer_trace: LayerTrace::Idle,
        }
    }
}

impl AnalysisSession {
    pub(super) fn busy(&self) -> bool {
        self.history_load.is_running() || self.layer_trace.is_running()
    }

    pub(super) fn change_route(&mut self) {
        self.route_id.0 += 1;
        if self.run.as_ref().is_some_and(|run| run.id.route.is_some()) {
            self.layer_worker = None;
            if self.analysis.is_some() {
                self.layer_trace = LayerTrace::RouteChanged;
            }
            if matches!(
                self.history_load,
                HistoryLoad::CutoffFailed(_) | HistoryLoad::Unavailable
            ) {
                self.history_load = HistoryLoad::Idle;
            }
        }
    }

    fn allows_fetch(&self, route: Option<RouteId>, blocked: bool) -> bool {
        self.route_is_current(route) && (route.is_none() || !blocked)
    }

    fn route_is_current(&self, route: Option<RouteId>) -> bool {
        route.is_none_or(|route| route == self.route_id)
    }

    fn current_id(&self) -> Option<RunId> {
        self.run
            .as_ref()
            .map(|run| run.id)
            .filter(|id| self.route_is_current(id.route))
    }

    pub(super) fn accepts_event(&self, id: RunId) -> bool {
        self.current_id() == Some(id)
    }

    pub(super) fn start(
        &mut self,
        request: AnalysisStart,
        provider: Arc<DataProvider>,
        route: Option<RouteId>,
        blocked: bool,
        context: &egui::Context,
    ) -> bool {
        if !self.allows_fetch(route, blocked) || self.busy() || !self.history_load.can_start() {
            return false;
        }
        let id = RunId {
            sequence: self.next_run,
            route,
        };
        self.next_run += 1;
        self.analysis = None;
        self.layer_worker = LayerWorker::new(context.clone(), Arc::clone(&provider)).ok();
        self.layer_trace = if self.layer_worker.is_some() {
            LayerTrace::Idle
        } else {
            LayerTrace::Unavailable
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        self.run = Some(AnalysisRun {
            id,
            label: provider.label().to_owned(),
            example: provider.example_address().is_some(),
        });
        let job = HistoryJob {
            run: id,
            request,
            cancelled: Arc::clone(&cancelled),
        };
        self.history_load = if let Ok(loader) = HistoryLoader::start(context.clone(), provider, job)
        {
            HistoryLoad::Running {
                loader,
                cancelled,
                cutoff: None,
                progress: None,
            }
        } else {
            HistoryLoad::Unavailable
        };
        true
    }

    pub(super) fn poll(&mut self) -> Option<Completion> {
        if self.history_load.is_running() {
            self.poll_history()
        } else {
            self.poll_layer()
        }
    }

    fn poll_history(&mut self) -> Option<Completion> {
        let current = self.current_id();
        let HistoryLoad::Running {
            loader,
            cutoff,
            progress,
            ..
        } = &mut self.history_load
        else {
            return None;
        };
        loop {
            match loader.events.try_recv() {
                Ok((id, event)) if Some(id) == current => match event {
                    HistoryEvent::Progress(update) => match update {
                        AnalysisStartProgress::CutoffResolved(block) => *cutoff = Some(block),
                        AnalysisStartProgress::History(update) => *progress = Some(update),
                    },
                    HistoryEvent::Finished {
                        result,
                        unreachable_proxy,
                    } => {
                        let step = if result.is_ok() {
                            FailedStep::History
                        } else {
                            FailedStep::Cutoff
                        };
                        self.history_load = match result {
                            Ok(analysis) => {
                                self.analysis = Some(analysis);
                                HistoryLoad::Idle
                            }
                            Err(status) => HistoryLoad::CutoffFailed(status),
                        };
                        return Some(Completion::Finished(step, unreachable_proxy));
                    }
                },
                Ok(_) => {}
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.history_load = HistoryLoad::Unavailable;
                    return Some(Completion::Unavailable);
                }
            }
        }
    }

    fn trace_inputs(&self, blocked: bool) -> Option<(RunId, &Arc<Analysis>, &LayerWorker)> {
        if !matches!(self.layer_trace, LayerTrace::Idle) || self.busy() {
            return None;
        }
        let run = self.run.as_ref()?;
        let analysis = self.analysis.as_ref()?;
        if !self.allows_fetch(run.id.route, blocked) || !analysis.can_trace() {
            return None;
        }
        Some((run.id, analysis, self.layer_worker.as_ref()?))
    }

    pub(super) fn can_trace(&self, blocked: bool) -> bool {
        self.trace_inputs(blocked).is_some()
    }

    pub(super) fn trace(&mut self, target: TraceTarget, blocked: bool) -> bool {
        let Some((id, analysis, worker)) = self.trace_inputs(blocked) else {
            return false;
        };
        let layer = match target {
            TraceTarget::Layer(layer) => layer,
            TraceTarget::Node(index) => {
                let Some(node) = analysis.graph().nodes().get(index) else {
                    return false;
                };
                if node.inspection.is_complete() {
                    return false;
                }
                node.layer
            }
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let request = LayerRequest {
            run: id,
            analysis: Arc::clone(analysis),
            target,
            cancelled: Arc::clone(&cancelled),
        };
        self.layer_trace = if worker.submit(request) {
            LayerTrace::Running {
                layer,
                target,
                cancelled,
                progress: None,
            }
        } else {
            LayerTrace::Unavailable
        };
        true
    }

    fn poll_layer(&mut self) -> Option<Completion> {
        let LayerTrace::Running {
            layer,
            target,
            ref mut progress,
            ..
        } = self.layer_trace
        else {
            return None;
        };
        let worker = self.layer_worker.as_ref()?;
        *progress = worker.progress();
        loop {
            match worker.results.try_recv() {
                Ok((id, _)) if !self.accepts_event(id) => {}
                Ok((
                    _,
                    LayerEvent::Finished {
                        analysis,
                        unreachable_proxy,
                    },
                )) => {
                    self.analysis = Some(analysis);
                    self.layer_trace = LayerTrace::Idle;
                    return Some(Completion::Finished(
                        match target {
                            TraceTarget::Layer(_) => FailedStep::Layer(layer),
                            TraceTarget::Node(_) => FailedStep::Node(layer),
                        },
                        unreachable_proxy,
                    ));
                }
                Err(TryRecvError::Empty) => return None,
                Ok((_, LayerEvent::SourceUnavailable)) | Err(TryRecvError::Disconnected) => {
                    self.layer_trace = LayerTrace::Unavailable;
                    return Some(Completion::Unavailable);
                }
            }
        }
    }
}
