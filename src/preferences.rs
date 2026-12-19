use bitcoin_genealogy_explorer::esplora::{
    HttpRoute, HttpTransport, LanApiEndpoint, TorSocksEndpoint,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProviderId(String);

impl ProviderId {
    pub(crate) fn new(id: &str) -> Self {
        Self(id.to_owned())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProviderSelection {
    Preset(ProviderId),
    CustomEsplora,
}

pub(crate) const CUSTOM_ESPLORA_LABEL: &str = "Eigener Esplora-Anbieter";

pub(crate) struct ProviderPreset {
    pub(crate) id: ProviderId,
    pub(crate) label: String,
    pub(crate) endpoint: Option<String>,
    pub(crate) offline: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderSelectionError {
    InvalidCustomUrl,
    InternalTorApi,
    InvalidSocks,
    NetworkBusy,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BlockExplorer {
    #[default]
    MempoolSpace,
}

impl BlockExplorer {
    pub(crate) const OPTIONS: [Self; 1] = [Self::MempoolSpace];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::MempoolSpace => "mempool.space",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProviderSettings {
    pub(crate) selection: ProviderSelection,
    pub(crate) custom_esplora_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AppSettings {
    pub(crate) provider: ProviderSettings,
    pub(crate) block_explorer: BlockExplorer,
    pub(crate) route: Option<HttpRoute>,
    pub(crate) last_tor_endpoint: Option<TorSocksEndpoint>,
}

impl AppSettings {
    pub(crate) fn new(provider: ProviderSelection) -> Self {
        Self {
            provider: ProviderSettings {
                selection: provider,
                custom_esplora_url: String::new(),
            },
            block_explorer: BlockExplorer::default(),
            route: Some(HttpRoute::Direct),
            last_tor_endpoint: None,
        }
    }

    pub(crate) fn normalize_provider(
        &mut self,
        previous: &Self,
    ) -> Result<(), ProviderSelectionError> {
        if self.uses_custom_esplora() {
            let url = HttpTransport::normalize_api_url(self.provider.custom_esplora_url.trim())
                .map_err(|_| ProviderSelectionError::InvalidCustomUrl)?;
            if matches!(self.route, Some(HttpRoute::Direct | HttpRoute::Lan(_))) {
                self.route =
                    Some(LanApiEndpoint::parse(&url).map_or(HttpRoute::Direct, HttpRoute::Lan));
            }
            self.provider.custom_esplora_url = url;
        } else {
            self.provider.custom_esplora_url = previous.provider.custom_esplora_url.clone();
        }
        if let Some(HttpRoute::Tor(endpoint)) = self.route {
            self.last_tor_endpoint = Some(endpoint);
        }
        Ok(())
    }

    pub(crate) fn uses_custom_esplora(&self) -> bool {
        self.route.is_some() && self.provider.selection == ProviderSelection::CustomEsplora
    }
}
