//! Automatic protocol selection for a single approved provider endpoint.
mod history;
mod inputs;
mod rpc;
mod transactions;

use crate::{
    AddressHistory, AddressHistorySource, AnalysisHistorySource, ChainCutoff, HistoryError,
    HistoryIssue, HistoryProgress, Source,
    esplora::{Esplora, EsploraInputSource, HttpTransport},
};
use rpc::Rpc;
use serde_json::{Value, json};
use std::{
    io,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

type Result<T> = std::result::Result<T, HistoryError>;
const UNAVAILABLE: HistoryError = HistoryError::Interrupted(HistoryIssue::Unavailable);
const INVALID: HistoryError = HistoryError::Unverifiable(HistoryIssue::InvalidResponse);
const INCONSISTENT: HistoryError = HistoryError::Unverifiable(HistoryIssue::InconsistentHistory);

#[derive(Clone)]
enum Provider {
    Electrum,
    Esplora(Box<HttpTransport>),
}

/// Clones share the first successful selection, including the Esplora base path.
#[derive(Clone)]
pub struct AutoProvider {
    transport: HttpTransport,
    selected: Arc<OnceLock<Provider>>,
}

impl AutoProvider {
    pub fn new(transport: HttpTransport) -> Self {
        if transport.has_base_path() {
            return Self::esplora(transport);
        }
        Self {
            transport,
            selected: Arc::default(),
        }
    }

    /// A known Esplora preset needs no protocol probe, even at the server root.
    pub fn esplora(transport: HttpTransport) -> Self {
        Self {
            selected: Arc::new(OnceLock::from(Provider::Esplora(Box::new(
                transport.clone(),
            )))),
            transport,
        }
    }

    pub fn input_source(&self, cutoff: ChainCutoff) -> io::Result<Box<dyn Source>> {
        match self.selected.get() {
            Some(Provider::Esplora(http)) => Ok(Box::new(EsploraInputSource::new(
                http.as_ref().clone(),
                cutoff,
            ))),
            Some(Provider::Electrum) => Ok(Box::new(inputs::Inputs::new(
                self.transport.clone(),
                cutoff,
            ))),
            None => Err(io::Error::other("provider has not been identified")),
        }
    }
}

impl AnalysisHistorySource for AutoProvider {
    fn latest_cutoff(&mut self, cancelled: &AtomicBool) -> Result<ChainCutoff> {
        match self.selected.get() {
            Some(Provider::Esplora(http)) => {
                return Esplora::new(http.as_ref().clone()).latest_cutoff(cancelled);
            }
            Some(Provider::Electrum) => return Rpc::new(self.transport.clone()).tip(cancelled),
            None => {}
        }
        let mut rpc = Rpc::new(self.transport.clone());
        let (provider, cutoff) = if rpc.negotiate(cancelled).is_ok() {
            rpc.check_network(cancelled)?;
            (Provider::Electrum, rpc.tip(cancelled)?)
        } else {
            if cancelled.load(Ordering::Relaxed) {
                return Err(HistoryError::Interrupted(HistoryIssue::Cancelled));
            }
            let mut http = self.transport.clone();
            let tip = match Esplora::new(http.clone()).latest_cutoff(cancelled) {
                Err(HistoryError::Unverifiable(
                    HistoryIssue::HttpStatus(404) | HistoryIssue::InvalidResponse,
                )) => {
                    http = http.api_subdirectory();
                    Esplora::new(http.clone()).latest_cutoff(cancelled)?
                }
                result => result?,
            };
            (Provider::Esplora(Box::new(http)), tip)
        };
        self.selected.set(provider).map_err(|_| INCONSISTENT)?;
        Ok(cutoff)
    }
}

impl AddressHistorySource for AutoProvider {
    fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        self.history_cancellable(script, cutoff, &AtomicBool::new(false), &mut |_| {})
    }

    fn history_cancellable(
        &mut self,
        script: &[u8],
        cutoff: ChainCutoff,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(HistoryProgress),
    ) -> AddressHistory {
        match self.selected.get() {
            Some(Provider::Esplora(http)) => Esplora::new(http.as_ref().clone())
                .history_cancellable(script, cutoff, cancelled, report),
            Some(Provider::Electrum) => {
                Rpc::new(self.transport.clone()).history(script, cutoff, cancelled, report)
            }
            None => AddressHistory {
                cutoff,
                outputs: vec![],
                status: UNAVAILABLE.into(),
            },
        }
    }
}
