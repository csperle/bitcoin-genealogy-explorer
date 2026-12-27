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
    Custom,
}

pub(crate) const CUSTOM_PROVIDER_LABEL: &str = "Eigener Anbieter";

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
    pub(crate) custom_endpoint: String,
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
                custom_endpoint: String::new(),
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
        if self.uses_custom_provider() {
            let url = normalize_endpoint(self.provider.custom_endpoint.trim())
                .map_err(|_| ProviderSelectionError::InvalidCustomUrl)?;
            if matches!(self.route, Some(HttpRoute::Direct | HttpRoute::Lan(_))) {
                self.route =
                    Some(LanApiEndpoint::parse(&url).map_or(HttpRoute::Direct, HttpRoute::Lan));
            }
            self.provider.custom_endpoint = url;
        } else {
            self.provider.custom_endpoint = previous.provider.custom_endpoint.clone();
        }
        if let Some(HttpRoute::Tor(endpoint)) = self.route {
            self.last_tor_endpoint = Some(endpoint);
        }
        Ok(())
    }

    pub(crate) fn uses_custom_provider(&self) -> bool {
        self.route.is_some() && self.provider.selection == ProviderSelection::Custom
    }
}

fn normalize_endpoint(input: &str) -> std::io::Result<String> {
    let invalid = || std::io::Error::other("expected host:port");
    if input.contains("://") {
        return HttpTransport::normalize_api_url(input);
    }
    let (host, port) = input.rsplit_once(':').ok_or_else(invalid)?;
    if host.is_empty()
        || host.contains(['/', '\\', '@', '?', '#'])
        || host.chars().any(char::is_whitespace)
        || !port.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    let scheme = match port.parse::<u16>().map_err(|_| invalid())? {
        0 => return Err(invalid()),
        443 | 50002 => "https",
        _ => "http",
    };
    HttpTransport::normalize_api_url(&format!("{scheme}://{input}"))
}

#[cfg(test)]
mod tests {
    use super::normalize_endpoint;
    #[test]
    fn bare_endpoint_requires_a_host_and_valid_port() {
        for input in [
            "localhost",
            "127.0.0.1:0",
            "host:65536",
            "host:-1",
            ":80",
            "foo:12:34",
            "user@host:80",
            "host/path:80",
            "host:80?x",
            "host:80#x",
            "http://host:0",
        ] {
            assert!(normalize_endpoint(input).is_err(), "{input}");
        }
    }
}
