use bitcoin_genealogy_explorer::esplora::HttpRoute;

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
    InvalidLanApi,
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
}

impl AppSettings {
    pub(crate) fn new(provider: ProviderSelection) -> Self {
        Self {
            provider: ProviderSettings {
                selection: provider,
                custom_esplora_url: String::new(),
            },
            block_explorer: BlockExplorer::default(),
            route: None,
        }
    }
}
