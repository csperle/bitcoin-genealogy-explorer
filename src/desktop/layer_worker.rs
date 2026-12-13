use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use bitcoin_genealogy_explorer::{Analysis, Source};
use eframe::egui;

pub(super) enum LayerTrace {
    Idle,
    Running {
        layer: usize,
        cancelled: Arc<AtomicBool>,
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
                } in pending
                {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        Arc::make_mut(&mut analysis).trace_layer_while(layer, &mut *source, || {
                            !cancelled.load(Ordering::Relaxed)
                        });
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
