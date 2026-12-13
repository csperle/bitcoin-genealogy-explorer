use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

use bitcoin_genealogy_explorer::{AddressHistorySource, Analysis, HistoryRequest};
use eframe::egui;

pub(super) struct HistoryLoader {
    pub(super) requests: Sender<HistoryRequest>,
    pub(super) results: Receiver<Analysis>,
}

impl HistoryLoader {
    pub(super) fn new(
        mut source: Box<dyn AddressHistorySource + Send>,
        context: egui::Context,
    ) -> std::io::Result<Self> {
        let (requests, pending) = mpsc::channel::<HistoryRequest>();
        let (completed, results) = mpsc::channel();
        thread::Builder::new()
            .name("address-history".to_owned())
            .spawn(move || {
                for request in pending {
                    let Ok(analysis) =
                        catch_unwind(AssertUnwindSafe(|| request.load(&mut *source)))
                    else {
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
