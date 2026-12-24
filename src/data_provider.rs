use std::{
    io,
    sync::{Arc, Mutex, MutexGuard},
};

use bitcoin_genealogy_explorer::{
    AnalysisHistorySource, ChainCutoff, Source,
    esplora::{
        Esplora, EsploraInputSource, HttpNetwork, HttpRoute, HttpTransport, LanApiEndpoint,
        TorSocksEndpoint,
    },
};

use crate::{
    example::{self, ExampleSource},
    preferences::{
        CUSTOM_ESPLORA_LABEL, ProviderId, ProviderPreset, ProviderSelection,
        ProviderSelectionError, ProviderSettings,
    },
};

type InputSourceFactory = dyn FnMut(ChainCutoff) -> io::Result<Box<dyn Source>> + Send;
type NetworkFactory = fn(HttpRoute) -> io::Result<HttpNetwork>;
#[cfg(test)]
type TestCustomProviderFactory = dyn Fn(&str) -> io::Result<DataProvider>;

const BLOCKSTREAM_LABEL: &str = "Blockstream";
const BLOCKSTREAM_URL: &str = "https://blockstream.info/api";
pub(crate) const LAN_LABEL: &str = "Esplora im LAN";

/// Recovers provider state after a worker panic so later runs can retry.
fn lock_source<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) struct ProviderCatalog {
    blockstream: ProviderId,
    presets: Vec<(ProviderId, Arc<DataProvider>)>,
    create_network: NetworkFactory,
    #[cfg(test)]
    create_test_custom: Option<Box<TestCustomProviderFactory>>,
}

impl ProviderCatalog {
    pub(crate) fn built_in(create_network: NetworkFactory) -> Self {
        Self {
            blockstream: ProviderId::new("blockstream"),
            presets: vec![(
                ProviderId::new("offline-example"),
                Arc::new(DataProvider::offline_example()),
            )],
            create_network,
            #[cfg(test)]
            create_test_custom: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn new(
        additional: impl IntoIterator<Item = (ProviderId, DataProvider)>,
        create_custom: impl Fn(&str) -> io::Result<DataProvider> + 'static,
    ) -> Self {
        let mut catalog = crate::provider_catalog();
        catalog.presets = additional
            .into_iter()
            .map(|(id, provider)| (id, Arc::new(provider)))
            .collect();
        catalog.create_test_custom = Some(Box::new(create_custom));
        catalog
    }

    pub(crate) fn default_selection(&self) -> ProviderSelection {
        ProviderSelection::Preset(self.blockstream.clone())
    }

    pub(crate) fn presets(&self) -> impl Iterator<Item = ProviderPreset> + '_ {
        std::iter::once(ProviderPreset {
            id: self.blockstream.clone(),
            label: BLOCKSTREAM_LABEL.to_owned(),
            endpoint: Some(BLOCKSTREAM_URL.to_owned()),
            offline: false,
        })
        .chain(self.presets.iter().map(|(id, provider)| ProviderPreset {
            id: id.clone(),
            label: provider.label.clone(),
            endpoint: provider.online_endpoint.clone(),
            offline: provider.online_endpoint.is_none(),
        }))
    }

    pub(crate) fn network(&self, route: HttpRoute) -> Result<HttpNetwork, ProviderSelectionError> {
        (self.create_network)(route).map_err(|_| ProviderSelectionError::Unavailable)
    }

    pub(crate) fn resolve(
        &self,
        settings: &ProviderSettings,
        network: Option<&HttpNetwork>,
    ) -> Result<Arc<DataProvider>, ProviderSelectionError> {
        if let ProviderSelection::Preset(id) = &settings.selection
            && *id != self.blockstream
        {
            return self
                .presets
                .iter()
                .find(|(preset, _)| preset == id)
                .filter(|(_, provider)| match provider.online_endpoint() {
                    None => network.is_none(),
                    Some(_) => matches!(network.map(HttpNetwork::route), Some(HttpRoute::Direct)),
                })
                .map(|(_, provider)| Arc::clone(provider))
                .ok_or(ProviderSelectionError::Unavailable);
        }

        #[cfg(test)]
        if matches!(network.map(HttpNetwork::route), Some(HttpRoute::Direct))
            && settings.selection == ProviderSelection::CustomEsplora
            && let Some(create_custom) = &self.create_test_custom
        {
            return create_custom(&settings.custom_esplora_url)
                .map(Arc::new)
                .map_err(|error| match error.kind() {
                    io::ErrorKind::InvalidInput => ProviderSelectionError::InvalidCustomUrl,
                    _ => ProviderSelectionError::Unavailable,
                });
        }

        let network = network.ok_or(ProviderSelectionError::Unavailable)?;
        let custom = settings.selection == ProviderSelection::CustomEsplora;
        let route = network.route();
        let (label, api) = match (route, custom) {
            (HttpRoute::Lan(endpoint), true)
                if LanApiEndpoint::parse(&settings.custom_esplora_url)
                    .as_ref()
                    .ok()
                    == Some(endpoint) =>
            {
                (LAN_LABEL, endpoint.as_str())
            }
            (HttpRoute::Lan(_), _) => return Err(ProviderSelectionError::Unavailable),
            (_, true) => (CUSTOM_ESPLORA_LABEL, settings.custom_esplora_url.trim()),
            (_, false) => (BLOCKSTREAM_LABEL, BLOCKSTREAM_URL),
        };
        let transport = network.esplora(api).map_err(|error| match error.kind() {
            io::ErrorKind::InvalidInput => match route {
                HttpRoute::Tor(_) => ProviderSelectionError::InternalTorApi,
                _ => ProviderSelectionError::InvalidCustomUrl,
            },
            _ => ProviderSelectionError::Unavailable,
        })?;
        Ok(Arc::new(DataProvider::esplora(label, transport)))
    }
}

pub(crate) struct DataProvider {
    label: String,
    online_endpoint: Option<String>,
    example_address: Option<&'static str>,
    history: Mutex<Box<dyn AnalysisHistorySource + Send>>,
    inputs: Mutex<Box<InputSourceFactory>>,
    http: Option<HttpTransport>,
}

impl DataProvider {
    pub(crate) const OFFLINE_LABEL: &str = "Offline-Beispieldaten";
    pub(crate) fn offline_example() -> Self {
        Self::new(Self::OFFLINE_LABEL, None, ExampleSource::default(), |_| {
            Ok(Box::new(ExampleSource::default()))
        })
        .with_example_address(example::ADDRESS)
    }

    #[cfg(test)]
    pub(crate) fn custom_esplora(endpoint: &str) -> io::Result<Self> {
        HttpTransport::new(endpoint.trim(), std::time::Duration::from_secs(15))
            .map(|transport| Self::esplora(CUSTOM_ESPLORA_LABEL, transport))
    }

    pub(crate) fn take_unreachable_proxy(&self) -> Option<TorSocksEndpoint> {
        self.http
            .as_ref()
            .and_then(HttpTransport::take_unreachable_proxy)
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
        lock_source(&self.history)
    }

    pub(crate) fn input_source(&self, cutoff: ChainCutoff) -> io::Result<Box<dyn Source>> {
        lock_source(&self.inputs)(cutoff)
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
            http: None,
        }
    }

    pub(crate) fn with_example_address(mut self, address: &'static str) -> Self {
        self.example_address = Some(address);
        self
    }

    fn esplora(label: &str, transport: HttpTransport) -> Self {
        let endpoint = transport.base_url().trim_end_matches('/').to_owned();
        let source_transport = transport.clone();
        let mut provider = Self::new(
            label,
            Some(endpoint),
            Esplora::new(transport.clone()),
            move |cutoff| {
                Ok(Box::new(EsploraInputSource::new(
                    source_transport.clone(),
                    cutoff,
                )))
            },
        );
        provider.http = Some(transport);
        provider
    }
}
