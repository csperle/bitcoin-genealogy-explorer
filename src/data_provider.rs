use std::{
    io,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use bitcoin_genealogy_explorer::{
    AnalysisHistorySource, ChainCutoff, Source,
    esplora::{Esplora, EsploraInputSource, HttpTransport},
};

use crate::example::{self, ExampleSource};

type InputSourceFactory = dyn FnMut(ChainCutoff) -> io::Result<Box<dyn Source>> + Send;

pub(crate) struct DataProvider {
    label: String,
    online_endpoint: Option<String>,
    example_address: Option<&'static str>,
    history: Mutex<Box<dyn AnalysisHistorySource + Send>>,
    inputs: Mutex<Box<InputSourceFactory>>,
}

impl DataProvider {
    pub(crate) const OFFLINE_LABEL: &str = "Offline-Beispieldaten";
    pub(crate) const CUSTOM_LABEL: &str = "Eigener Esplora-Anbieter";
    pub(crate) const CUSTOM_URL_HINT: &str = "https://esplora.example/api";
    const BLOCKSTREAM_LABEL: &str = "Blockstream";
    const BLOCKSTREAM_URL: &str = "https://blockstream.info/api/";

    pub(crate) fn presets() -> io::Result<(Self, impl IntoIterator<Item = Self>)> {
        Ok((Self::blockstream()?, [Self::offline_example()]))
    }

    pub(crate) fn blockstream() -> io::Result<Self> {
        Self::esplora(Self::BLOCKSTREAM_LABEL, Self::BLOCKSTREAM_URL)
    }

    pub(crate) fn offline_example() -> Self {
        Self::new(Self::OFFLINE_LABEL, None, ExampleSource::default(), |_| {
            Ok(Box::new(ExampleSource::default()))
        })
        .with_example_address(example::ADDRESS)
    }

    pub(crate) fn custom_esplora(endpoint: &str) -> io::Result<Self> {
        Self::esplora(Self::CUSTOM_LABEL, endpoint)
    }

    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn online_endpoint(&self) -> Option<&str> {
        self.online_endpoint.as_deref()
    }

    pub(crate) fn example_address(&self) -> Option<&'static str> {
        self.example_address
    }

    pub(crate) fn history(&self) -> MutexGuard<'_, Box<dyn AnalysisHistorySource + Send>> {
        self.history.lock().expect("provider history lock")
    }

    pub(crate) fn input_source(&self, cutoff: ChainCutoff) -> io::Result<Box<dyn Source>> {
        self.inputs.lock().expect("provider inputs lock")(cutoff)
    }

    pub(crate) fn new(
        label: impl Into<String>,
        online_endpoint: Option<String>,
        history: impl AnalysisHistorySource + Send + 'static,
        inputs: impl FnMut(ChainCutoff) -> io::Result<Box<dyn Source>> + Send + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            online_endpoint,
            example_address: None,
            history: Mutex::new(Box::new(history)),
            inputs: Mutex::new(Box::new(inputs)),
        }
    }

    pub(crate) fn with_example_address(mut self, address: &'static str) -> Self {
        self.example_address = Some(address);
        self
    }

    fn esplora(label: &str, endpoint: &str) -> io::Result<Self> {
        const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
        let transport = HttpTransport::new(endpoint.trim(), REQUEST_TIMEOUT)?;
        let endpoint = transport.base_url().trim_end_matches('/').to_owned();
        Ok(Self::new(
            label,
            Some(endpoint.clone()),
            Esplora::new(transport),
            move |cutoff| {
                let transport = HttpTransport::new(&endpoint, REQUEST_TIMEOUT)?;
                Ok(Box::new(EsploraInputSource::new(transport, cutoff)))
            },
        ))
    }
}
