use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use bitcoin_genealogy_explorer::{Analysis, AnalysisStart, AnalysisStartProgress, HistoryStatus};
use eframe::egui;

use super::DataProvider;

pub(super) struct HistoryJob {
    pub(super) request: AnalysisStart,
    pub(super) provider: Arc<DataProvider>,
    pub(super) cancelled: Arc<AtomicBool>,
}

pub(super) enum HistoryEvent {
    Progress(AnalysisStartProgress),
    Finished(Result<Arc<Analysis>, HistoryStatus>),
}

pub(super) struct HistoryLoader {
    pub(super) requests: Sender<HistoryJob>,
    pub(super) events: Receiver<HistoryEvent>,
}

impl HistoryLoader {
    pub(super) fn new(context: egui::Context) -> std::io::Result<Self> {
        let (requests, pending) = mpsc::channel::<HistoryJob>();
        let (updates, events) = mpsc::channel();
        thread::Builder::new()
            .name("address-history".to_owned())
            .spawn(move || {
                for HistoryJob {
                    request,
                    provider,
                    cancelled,
                } in pending
                {
                    let Ok(analysis) = catch_unwind(AssertUnwindSafe(|| {
                        let mut history = provider.history.lock().expect("provider history lock");
                        request.load_cancellable(&mut **history, &cancelled, |progress| {
                            if updates.send(HistoryEvent::Progress(progress)).is_ok() {
                                context.request_repaint();
                            }
                        })
                    })) else {
                        drop(updates);
                        context.request_repaint();
                        return;
                    };
                    if updates
                        .send(HistoryEvent::Finished(analysis.map(Arc::new)))
                        .is_err()
                    {
                        return;
                    }
                    context.request_repaint();
                }
            })?;
        Ok(Self { requests, events })
    }
}
