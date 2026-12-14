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

use bitcoin_genealogy_explorer::{Analysis, FetchPhase, LayerProgress, LayerUpdate};
use eframe::egui;

use super::DataProvider;

const PROGRESS_REPAINT_DELAY: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Default)]
pub(super) struct LayerActivity {
    pub(super) progress: Option<LayerProgress>,
    pub(super) fetch: Option<FetchPhase>,
}

pub(super) enum LayerTrace {
    Idle,
    Running {
        layer: usize,
        cancelled: Arc<AtomicBool>,
        activity: Arc<Mutex<LayerActivity>>,
    },
    Unavailable,
}

impl LayerTrace {
    pub(super) fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

pub(super) struct LayerRequest {
    pub(super) analysis: Arc<Analysis>,
    pub(super) provider: Arc<DataProvider>,
    pub(super) layer: usize,
    pub(super) cancelled: Arc<AtomicBool>,
    pub(super) activity: Arc<Mutex<LayerActivity>>,
}

pub(super) enum LayerCommand {
    ResetSource,
    Trace(LayerRequest),
}

pub(super) enum LayerEvent {
    Finished(Arc<Analysis>),
    SourceUnavailable,
}

pub(super) struct LayerWorker {
    pub(super) commands: Sender<LayerCommand>,
    pub(super) results: Receiver<LayerEvent>,
}

impl LayerWorker {
    pub(super) fn new(context: egui::Context) -> std::io::Result<Self> {
        let (commands, pending) = mpsc::channel();
        let (completed, results) = mpsc::channel();
        thread::Builder::new()
            .name("ancestry-layer".to_owned())
            .spawn(move || {
                let mut source = None;
                for command in pending {
                    let LayerCommand::Trace(LayerRequest {
                        mut analysis,
                        provider,
                        layer,
                        cancelled,
                        activity,
                    }) = command
                    else {
                        source = None;
                        continue;
                    };
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        if source.is_none() {
                            let mut inputs = provider.inputs.lock().expect("provider inputs lock");
                            source = inputs(analysis.cutoff()).ok();
                        }
                        let Some(source) = source.as_deref_mut() else {
                            return LayerEvent::SourceUnavailable;
                        };
                        Arc::make_mut(&mut analysis).trace_layer_with_updates(
                            layer,
                            source,
                            &cancelled,
                            |update| {
                                {
                                    let mut activity =
                                        activity.lock().expect("layer activity lock");
                                    match update {
                                        LayerUpdate::Progress(progress) => {
                                            activity.progress = Some(progress);
                                            activity.fetch = None;
                                        }
                                        LayerUpdate::Fetch(phase) => activity.fetch = Some(phase),
                                    }
                                }
                                context.request_repaint_after(PROGRESS_REPAINT_DELAY);
                            },
                        );
                        LayerEvent::Finished(analysis)
                    }));
                    let Ok(event) = result else {
                        drop(completed);
                        context.request_repaint();
                        return;
                    };
                    if completed.send(event).is_err() {
                        return;
                    }
                    context.request_repaint();
                }
            })?;
        Ok(Self { commands, results })
    }
}
