use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, Receiver},
    },
    thread,
};

use bitcoin_genealogy_explorer::{
    Analysis, AnalysisStart, AnalysisStartProgress, HistoryStatus, esplora::TorSocksEndpoint,
};
use eframe::egui;

use super::run_types::RunId;
use crate::data_provider::DataProvider;

pub(super) struct HistoryJob {
    pub(super) run: RunId,
    pub(super) request: AnalysisStart,
    pub(super) cancelled: Arc<AtomicBool>,
}

pub(super) enum HistoryEvent {
    Progress(AnalysisStartProgress),
    Finished {
        result: Result<Arc<Analysis>, HistoryStatus>,
        unreachable_proxy: Option<TorSocksEndpoint>,
    },
}

pub(super) struct HistoryLoader {
    pub(super) events: Receiver<(RunId, HistoryEvent)>,
}

impl HistoryLoader {
    pub(super) fn start(
        context: egui::Context,
        provider: Arc<DataProvider>,
        job: HistoryJob,
    ) -> std::io::Result<Self> {
        let (updates, events) = mpsc::channel();
        thread::Builder::new()
            .name("address-history".to_owned())
            .spawn(move || {
                provider.take_unreachable_proxy();
                let result = catch_unwind(AssertUnwindSafe(|| {
                    let mut history = provider.history();
                    job.request
                        .load_cancellable(&mut **history, &job.cancelled, |progress| {
                            if updates
                                .send((job.run, HistoryEvent::Progress(progress)))
                                .is_ok()
                            {
                                context.request_repaint();
                            }
                        })
                }));
                if let Ok(analysis) = result {
                    let event = HistoryEvent::Finished {
                        result: analysis.map(Arc::new),
                        unreachable_proxy: provider.take_unreachable_proxy(),
                    };
                    drop(provider);
                    let _ = updates.send((job.run, event));
                }
                drop(updates);
                context.request_repaint();
            })?;
        Ok(Self { events })
    }
}
