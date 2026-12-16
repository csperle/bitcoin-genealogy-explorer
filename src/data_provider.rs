use std::{
    io,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use bitcoin_genealogy_explorer::{
    AnalysisHistorySource, ChainCutoff, Source,
    esplora::{Esplora, EsploraInputSource, HttpTransport},
};

use crate::{
    example::{self, ExampleSource},
    preferences::{
        CUSTOM_ESPLORA_LABEL, ProviderId, ProviderPreset, ProviderSelection,
        ProviderSelectionError, ProviderSettings,
    },
};

type InputSourceFactory = dyn FnMut(ChainCutoff) -> io::Result<Box<dyn Source>> + Send;
type CustomProviderFactory = dyn Fn(&str) -> io::Result<DataProvider>;

pub(crate) struct ProviderCatalog {
    presets: Vec<(ProviderId, Arc<DataProvider>)>,
    create_custom: Box<CustomProviderFactory>,
}

impl ProviderCatalog {
    pub(crate) fn built_in() -> io::Result<Self> {
        Ok(Self::new(
            (ProviderId::new("blockstream"), DataProvider::blockstream()?),
            [(
                ProviderId::new("offline-example"),
                DataProvider::offline_example(),
            )],
            DataProvider::custom_esplora,
        ))
    }

    pub(crate) fn new(
        default: (ProviderId, DataProvider),
        additional: impl IntoIterator<Item = (ProviderId, DataProvider)>,
        create_custom: impl Fn(&str) -> io::Result<DataProvider> + 'static,
    ) -> Self {
        Self {
            presets: std::iter::once(default)
                .chain(additional)
                .map(|(id, provider)| (id, Arc::new(provider)))
                .collect(),
            create_custom: Box::new(create_custom),
        }
    }

    pub(crate) fn default_provider(&self) -> (ProviderSelection, Arc<DataProvider>) {
        let (id, provider) = &self.presets[0];
        (ProviderSelection::Preset(id.clone()), Arc::clone(provider))
    }

    pub(crate) fn presets(&self) -> impl Iterator<Item = ProviderPreset> + '_ {
        self.presets.iter().map(|(id, provider)| ProviderPreset {
            id: id.clone(),
            label: provider.label.clone(),
            endpoint: provider.online_endpoint.clone(),
        })
    }

    pub(crate) fn resolve(
        &self,
        settings: &ProviderSettings,
    ) -> Result<Arc<DataProvider>, ProviderSelectionError> {
        match &settings.selection {
            ProviderSelection::Preset(id) => self
                .presets
                .iter()
                .find(|(preset, _)| preset == id)
                .map(|(_, provider)| Arc::clone(provider))
                .ok_or(ProviderSelectionError::Unavailable),
            ProviderSelection::CustomEsplora => (self.create_custom)(&settings.custom_esplora_url)
                .map(Arc::new)
                .map_err(|error| match error.kind() {
                    io::ErrorKind::InvalidInput => ProviderSelectionError::InvalidCustomUrl,
                    _ => ProviderSelectionError::Unavailable,
                }),
        }
    }
}

pub(crate) struct DataProvider {
    label: String,
    online_endpoint: Option<String>,
    example_address: Option<&'static str>,
    history: Mutex<Box<dyn AnalysisHistorySource + Send>>,
    inputs: Mutex<Box<InputSourceFactory>>,
}

impl DataProvider {
    pub(crate) const OFFLINE_LABEL: &str = "Offline-Beispieldaten";
    const BLOCKSTREAM_LABEL: &str = "Blockstream";
    const BLOCKSTREAM_URL: &str = "https://blockstream.info/api/";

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
        Self::esplora(CUSTOM_ESPLORA_LABEL, endpoint)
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
