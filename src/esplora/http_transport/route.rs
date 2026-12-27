use reqwest::Url;
use std::{
    io,
    net::{IpAddr, SocketAddr},
};

/// A validated numeric SOCKS endpoint, with IPv4-mapped IPv6 addresses stored as IPv4.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TorSocksEndpoint(SocketAddr);

impl TorSocksEndpoint {
    /// Accepts loopback, RFC 1918 or IPv6 ULA addresses and nonzero ports.
    pub fn new(ip: IpAddr, port: u16) -> io::Result<Self> {
        let ip = ip.to_canonical();
        if port == 0 || !(ip.is_loopback() || is_private_lan(ip)) {
            return Err(invalid_input(
                "expected a loopback or private LAN SOCKS address and a port from 1 to 65535",
            ));
        }
        Ok(Self(SocketAddr::new(ip, port)))
    }

    /// Returns the canonical address used for the connection.
    pub fn socket_addr(self) -> SocketAddr {
        self.0
    }
}

/// A validated and canonical HTTP(S) endpoint in a private LAN.
#[derive(Clone, Debug, Eq)]
pub struct LanApiEndpoint(Url);

impl LanApiEndpoint {
    pub fn parse(input: &str) -> io::Result<Self> {
        let mut url = parse_base_url(input)?;
        if !canonical_host_ip(&mut url)?.is_some_and(is_private_lan) {
            return Err(invalid_input(
                "expected a numeric private LAN API address (RFC 1918 or IPv6 ULA)",
            ));
        }
        Ok(Self(url))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl PartialEq for LanApiEndpoint {
    fn eq(&self, other: &Self) -> bool {
        // Esplora joins API paths after removing trailing slashes.
        self.as_str().trim_end_matches('/') == other.as_str().trim_end_matches('/')
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HttpRoute {
    Direct,
    Tor(TorSocksEndpoint),
    Lan(LanApiEndpoint),
}

impl HttpRoute {
    pub(super) fn api_url(&self, api: &str) -> io::Result<Url> {
        match self {
            Self::Tor(_) => parse_tor_api_url(api),
            Self::Lan(endpoint) => Ok(endpoint.0.clone()),
            Self::Direct => parse_base_url(api),
        }
    }
}

fn parse_base_url(input: &str) -> io::Result<Url> {
    let explicit_scheme = input.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    });
    let url = Url::parse(input).map_err(invalid_input)?;
    if !explicit_scheme
        || !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.port() == Some(0)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid_input(
            "expected an HTTP(S) URL without credentials, query or fragment",
        ));
    }
    Ok(url)
}

fn parse_tor_api_url(base_url: &str) -> io::Result<Url> {
    let mut url = parse_base_url(base_url)?;
    let ip = canonical_host_ip(&mut url)?;
    let internal = match ip {
        Some(ip) => is_internal_ip(ip),
        None => {
            let name = url
                .host_str()
                .expect("validated API host")
                .trim_end_matches('.');
            !name.contains('.')
                || name == "home.arpa"
                || [".localhost", ".local", ".home.arpa", ".lan", ".internal"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
    };
    if internal {
        return Err(invalid_input(
            "Tor requires an external API target. Use a direct connection for a private LAN API.",
        ));
    }
    Ok(url)
}

fn canonical_host_ip(url: &mut Url) -> io::Result<Option<IpAddr>> {
    // URL parsing already normalizes IPv4 and IPv6 literals individually.
    let Some(ip) = url
        .host_str()
        .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
    else {
        return Ok(None);
    };
    let canonical = ip.to_canonical();
    if ip != canonical {
        url.set_ip_host(canonical)
            .map_err(|()| invalid_input("invalid API IP address"))?;
    }
    Ok(Some(canonical))
}

pub(super) fn is_private_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private(),
        IpAddr::V6(ip) => ip.is_unique_local(),
    }
}

fn is_internal_ip(ip: IpAddr) -> bool {
    is_private_lan(ip)
        || ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || match ip {
            IpAddr::V4(ip) => ip.is_link_local() || ip.is_broadcast(),
            IpAddr::V6(ip) => ip.is_unicast_link_local(),
        }
}

fn invalid_input(reason: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}
