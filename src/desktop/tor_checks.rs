use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use bitcoin_genealogy_explorer::esplora::{TorCheckOutcome, TorCheckReport, TorSocksEndpoint};
use eframe::egui;

use super::run_types::RouteId;

#[derive(Clone, Copy)]
pub(super) struct CheckResult {
    pub(super) outcome: TorCheckOutcome,
    pub(super) unreachable_proxy: bool,
}

#[derive(Clone, Copy)]
pub(super) enum CheckStatus {
    Unchecked,
    Running,
    Finished(CheckResult),
}

#[derive(Default)]
pub(super) struct TorChecks {
    job: Option<CheckJob>,
    endpoints: HashMap<TorSocksEndpoint, CheckState>,
}

struct CheckJob {
    route: RouteId,
    endpoint: TorSocksEndpoint,
    reports: Receiver<TorCheckReport>,
}

#[derive(Default)]
struct CheckState {
    last: Option<CheckResult>,
    blocked: bool,
}

impl TorChecks {
    pub(super) fn is_running(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn clear(&mut self) {
        debug_assert!(!self.is_running());
        self.endpoints.clear();
    }

    pub(super) fn is_blocked(&self, endpoint: TorSocksEndpoint) -> bool {
        self.endpoints
            .get(&endpoint)
            .is_some_and(|state| state.blocked)
    }

    pub(super) fn status(&self, endpoint: TorSocksEndpoint) -> CheckStatus {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.endpoint == endpoint)
        {
            CheckStatus::Running
        } else {
            self.endpoints
                .get(&endpoint)
                .and_then(|state| state.last)
                .map_or(CheckStatus::Unchecked, CheckStatus::Finished)
        }
    }

    pub(super) fn start(
        &mut self,
        route: RouteId,
        endpoint: TorSocksEndpoint,
        operation: impl FnOnce() -> TorCheckReport + Send + 'static,
        context: egui::Context,
    ) {
        if self.is_running() {
            return;
        }
        let (send, reports) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("tor-check".to_owned())
            .spawn(move || {
                let _ = send.send(operation());
                context.request_repaint();
            });
        if worker.is_ok() {
            self.job = Some(CheckJob {
                route,
                endpoint,
                reports,
            });
        } else {
            self.record(
                endpoint,
                TorCheckReport {
                    outcome: TorCheckOutcome::Failed,
                    unreachable_proxy: None,
                },
            );
        }
    }

    pub(super) fn poll(&mut self, route: RouteId) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        let report = match job.reports.try_recv() {
            Ok(report) => report,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => TorCheckReport {
                outcome: TorCheckOutcome::Failed,
                unreachable_proxy: None,
            },
        };
        let job = self.job.take().expect("finished Tor check");
        if job.route != route {
            return;
        }
        self.record(job.endpoint, report);
    }

    fn record(&mut self, endpoint: TorSocksEndpoint, report: TorCheckReport) {
        let state = self.endpoints.entry(endpoint).or_default();
        state.last = Some(CheckResult {
            outcome: report.outcome,
            unreachable_proxy: report.unreachable_proxy.is_some(),
        });
        match report.outcome {
            TorCheckOutcome::Recognized => state.blocked = false,
            TorCheckOutcome::NotRecognized => state.blocked = true,
            TorCheckOutcome::Failed => {}
        }
    }
}
