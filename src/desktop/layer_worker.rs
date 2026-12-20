use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::AtomicBool,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use bitcoin_genealogy_explorer::{
    Analysis, LayerInputProgress, LayerUpdate, esplora::TorSocksEndpoint,
};
use eframe::egui;

use super::run_types::RunId;
use crate::data_provider::DataProvider;

const PROGRESS_REPAINT_DELAY: Duration = Duration::from_millis(50);

#[derive(Clone, Copy)]
pub(super) enum TraceTarget {
    Layer(usize),
    Node(usize),
}

pub(super) enum LayerTrace {
    Idle,
    Running {
        layer: usize,
        target: TraceTarget,
        cancelled: Arc<AtomicBool>,
        progress: Option<LayerInputProgress>,
    },
    Unavailable,
    RouteChanged,
}

impl LayerTrace {
    pub(super) fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

pub(super) struct LayerRequest {
    pub(super) run: RunId,
    pub(super) analysis: Arc<Analysis>,
    pub(super) target: TraceTarget,
    pub(super) cancelled: Arc<AtomicBool>,
}

pub(super) enum LayerEvent {
    Finished {
        analysis: Arc<Analysis>,
        unreachable_proxy: Option<TorSocksEndpoint>,
    },
    SourceUnavailable,
}

pub(super) struct LayerWorker {
    requests: Sender<LayerRequest>,
    progress: Arc<Mutex<Option<LayerInputProgress>>>,
    pub(super) results: Receiver<(RunId, LayerEvent)>,
}

impl LayerWorker {
    pub(super) fn new(
        context: egui::Context,
        provider: Arc<DataProvider>,
    ) -> std::io::Result<Self> {
        let (requests, pending) = mpsc::channel::<LayerRequest>();
        let (completed, results) = mpsc::channel();
        let progress = Arc::new(Mutex::new(None));
        let latest_progress = Arc::clone(&progress);
        thread::Builder::new()
            .name("ancestry-layer".to_owned())
            .spawn(move || {
                let mut source = None;
                for LayerRequest {
                    run,
                    mut analysis,
                    target,
                    cancelled,
                } in pending
                {
                    provider.take_unreachable_proxy();
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        if source.is_none() {
                            source = provider.input_source(analysis.cutoff()).ok();
                        }
                        let Some(source) = source.as_deref_mut() else {
                            return LayerEvent::SourceUnavailable;
                        };
                        let report_update = |update| {
                            if let LayerUpdate::InputProgress(update) = update {
                                *latest_progress.lock().expect("layer progress lock") =
                                    Some(update);
                                context.request_repaint_after(PROGRESS_REPAINT_DELAY);
                            }
                        };
                        let analysis_mut = Arc::make_mut(&mut analysis);
                        match target {
                            TraceTarget::Layer(layer) => analysis_mut.trace_layer_with_updates(
                                layer,
                                source,
                                &cancelled,
                                report_update,
                            ),
                            TraceTarget::Node(index) => analysis_mut.trace_node_with_updates(
                                index,
                                source,
                                &cancelled,
                                report_update,
                            ),
                        };
                        LayerEvent::Finished {
                            analysis,
                            unreachable_proxy: provider.take_unreachable_proxy(),
                        }
                    }));
                    let Ok(event) = result else {
                        drop(completed);
                        context.request_repaint();
                        return;
                    };
                    if completed.send((run, event)).is_err() {
                        return;
                    }
                    context.request_repaint();
                }
            })?;
        Ok(Self {
            requests,
            results,
            progress,
        })
    }

    pub(super) fn submit(&self, request: LayerRequest) -> bool {
        *self.progress.lock().expect("layer progress lock") = None;
        self.requests.send(request).is_ok()
    }

    pub(super) fn progress(&self) -> Option<LayerInputProgress> {
        *self.progress.lock().expect("layer progress lock")
    }
}
