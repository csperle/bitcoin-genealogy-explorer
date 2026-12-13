use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use bitcoin_genealogy_explorer::{Analysis, LayerProgress, Source};
use eframe::egui;

const PROGRESS_REPAINT_DELAY: Duration = Duration::from_millis(50);

pub(super) enum LayerTrace {
    Idle,
    Running {
        layer: usize,
        cancelled: Arc<AtomicBool>,
        progress: Arc<Mutex<Option<LayerProgress>>>,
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
    pub(super) layer: usize,
    pub(super) cancelled: Arc<AtomicBool>,
    pub(super) progress: Arc<Mutex<Option<LayerProgress>>>,
}

pub(super) struct LayerWorker {
    pub(super) requests: Sender<LayerRequest>,
    pub(super) results: Receiver<Arc<Analysis>>,
}

impl LayerWorker {
    pub(super) fn new(
        mut source: Box<dyn Source + Send>,
        context: egui::Context,
    ) -> std::io::Result<Self> {
        let (requests, pending) = mpsc::channel::<LayerRequest>();
        let (completed, results) = mpsc::channel();
        thread::Builder::new()
            .name("ancestry-layer".to_owned())
            .spawn(move || {
                for LayerRequest {
                    mut analysis,
                    layer,
                    cancelled,
                    progress,
                } in pending
                {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        Arc::make_mut(&mut analysis).trace_layer_with_progress(
                            layer,
                            &mut *source,
                            || !cancelled.load(Ordering::Relaxed),
                            |update| {
                                *progress.lock().expect("layer progress lock") = Some(update);
                                context.request_repaint_after(PROGRESS_REPAINT_DELAY);
                            },
                        );
                        analysis
                    }));
                    let Ok(analysis) = result else {
                        drop(completed);
                        context.request_repaint();
                        return;
                    };
                    if completed.send(analysis).is_err() {
                        return;
                    }
                    context.request_repaint();
                }
            })?;
        Ok(Self { requests, results })
    }
}
