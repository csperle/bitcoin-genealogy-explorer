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

const DEFAULT_PROVIDER_ID: &str = "blockstream";
const BLOCKSTREAM_LABEL: &str = "Blockstream";
const BLOCKSTREAM_URL: &str = "https://blockstream.info/api";
pub(crate) const LAN_LABEL: &str = "Esplora im LAN";

pub(crate) enum Preset {
    Offline(Arc<DataProvider>),
    Esplora { label: String, url: String },
}

/// Recovers provider state after a worker panic so later runs can retry.
fn lock_source<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) struct ProviderCatalog {
    presets: Vec<(ProviderId, Preset)>,
    create_network: NetworkFactory,
}

impl ProviderCatalog {
    pub(crate) fn built_in(create_network: NetworkFactory) -> Self {
        Self {
            presets: vec![
                (
                    ProviderId::new(DEFAULT_PROVIDER_ID),
                    Preset::Esplora {
                        label: BLOCKSTREAM_LABEL.to_owned(),
                        url: BLOCKSTREAM_URL.to_owned(),
                    },
                ),
                (
                    ProviderId::new("offline-example"),
                    Preset::Offline(Arc::new(DataProvider::offline_example())),
                ),
            ],
            create_network,
        }
    }

    #[cfg(test)]
    pub(crate) fn new(
        additional: impl IntoIterator<Item = (ProviderId, Preset)>,
        create_network: NetworkFactory,
    ) -> Self {
        let mut catalog = Self::built_in(create_network);
        let default = ProviderId::new(DEFAULT_PROVIDER_ID);
        catalog.presets.retain(|(id, _)| *id == default);
        catalog.presets.extend(additional);
        catalog
    }

    pub(crate) fn default_selection(&self) -> ProviderSelection {
        ProviderSelection::Preset(ProviderId::new(DEFAULT_PROVIDER_ID))
    }

    pub(crate) fn presets(&self) -> impl Iterator<Item = ProviderPreset> + '_ {
        self.presets.iter().map(|(id, preset)| match preset {
            Preset::Offline(provider) => ProviderPreset {
                id: id.clone(),
                label: provider.label.clone(),
                endpoint: None,
                offline: true,
            },
            Preset::Esplora { label, url } => ProviderPreset {
                id: id.clone(),
                label: label.clone(),
                endpoint: Some(url.clone()),
                offline: false,
            },
        })
    }

    pub(crate) fn network(&self, route: HttpRoute) -> Result<HttpNetwork, ProviderSelectionError> {
        (self.create_network)(route).map_err(|_| ProviderSelectionError::Unavailable)
    }

    pub(crate) fn resolve(
        &self,
        settings: &ProviderSettings,
        network: Option<&HttpNetwork>,
    ) -> Result<Arc<DataProvider>, ProviderSelectionError> {
        match &settings.selection {
            ProviderSelection::Preset(id) => {
                let (_, preset) = self
                    .presets
                    .iter()
                    .find(|(preset_id, _)| preset_id == id)
                    .ok_or(ProviderSelectionError::Unavailable)?;
                match preset {
                    Preset::Offline(provider) => {
                        if network.is_some() {
                            return Err(ProviderSelectionError::Unavailable);
                        }
                        Ok(Arc::clone(provider))
                    }
                    Preset::Esplora { label, url } => {
                        let network = network.ok_or(ProviderSelectionError::Unavailable)?;
                        if matches!(network.route(), HttpRoute::Lan(_)) {
                            return Err(ProviderSelectionError::Unavailable);
                        }
                        self.esplora_provider(network, label, url)
                    }
                }
            }
            ProviderSelection::CustomEsplora => {
                let network = network.ok_or(ProviderSelectionError::Unavailable)?;
                let route = network.route();
                let (label, api) = match route {
                    HttpRoute::Lan(endpoint)
                        if LanApiEndpoint::parse(&settings.custom_esplora_url)
                            .as_ref()
                            .ok()
                            == Some(endpoint) =>
                    {
                        (LAN_LABEL, endpoint.as_str())
                    }
                    HttpRoute::Lan(_) => return Err(ProviderSelectionError::Unavailable),
                    _ => (CUSTOM_ESPLORA_LABEL, settings.custom_esplora_url.trim()),
                };
                self.esplora_provider(network, label, api)
            }
        }
    }

    fn esplora_provider(
        &self,
        network: &HttpNetwork,
        label: &str,
        api: &str,
    ) -> Result<Arc<DataProvider>, ProviderSelectionError> {
        let route = network.route();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_additional_esplora_preset_on_direct_and_tor_routes() {
        let catalog = ProviderCatalog::new(
            [(
                ProviderId::new("second"),
                Preset::Esplora {
                    label: "Second".to_owned(),
                    url: "https://second.example/api".to_owned(),
                },
            )],
            crate::http_network,
        );
        let settings = ProviderSettings {
            selection: ProviderSelection::Preset(ProviderId::new("second")),
            custom_esplora_url: String::new(),
        };
        for route in [
            HttpRoute::Direct,
            HttpRoute::Tor(TorSocksEndpoint::new("127.0.0.1".parse().unwrap(), 9050).unwrap()),
        ] {
            let network = catalog.network(route).unwrap();
            let provider = catalog.resolve(&settings, Some(&network)).unwrap();
            assert_eq!(provider.label(), "Second");
            assert_eq!(
                provider.online_endpoint(),
                Some("https://second.example/api")
            );
        }
        let lan = HttpRoute::Lan(LanApiEndpoint::parse("http://192.168.1.20/api").unwrap());
        let network = catalog.network(lan).unwrap();
        assert!(matches!(
            catalog.resolve(&settings, Some(&network)),
            Err(ProviderSelectionError::Unavailable)
        ));
    }
}
