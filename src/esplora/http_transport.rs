use std::{
    error::Error,
    future::{Future, poll_fn},
    io,
    net::{IpAddr, SocketAddr},
    pin::pin,
    sync::{
        Arc, Mutex, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
    thread,
    time::{Duration, Instant, SystemTime},
};

use reqwest::{
    Client, ClientBuilder, Proxy, StatusCode, Url,
    dns::{Name, Resolve, Resolving},
    header::RETRY_AFTER,
    redirect::Policy,
};
use tokio::{runtime, time};

use super::{Transport, TransportError};

const CANCEL_INTERVAL: Duration = Duration::from_millis(25);
const PARALLEL_REQUESTS: usize = 3;
const DEFAULT_COOLDOWN: Duration = Duration::from_secs(2);
const SERIAL_INTERVAL: Duration = Duration::from_millis(500);

type ResponseBody = Result<Vec<u8>, TransportError>;

mod socks_status;
mod tor_check;

pub use socks_status::SocksStatus;
pub use tor_check::{TorCheckOutcome, TorCheckReport};

use socks_status::{ResponsePhase, SocksObservations};

struct RequestResult {
    body: ResponseBody,
    cooldown: Option<Duration>,
    phase: ResponsePhase,
}

#[derive(Default)]
struct RequestPace {
    serial: bool,
    wait: Option<(Instant, Duration)>,
}

impl RequestPace {
    fn remaining(&self) -> Duration {
        self.wait.map_or(Duration::ZERO, |(since, delay)| {
            delay.saturating_sub(since.elapsed())
        })
    }

    fn pause(&mut self, delay: Duration) {
        self.wait = Some((Instant::now(), delay.max(self.remaining())));
    }
}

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

/// Owns the HTTP connection pool and runtime for one configured route.
#[derive(Clone)]
pub struct HttpNetwork {
    route: HttpRoute,
    client: Client,
    runtime: Arc<runtime::Runtime>,
    socks: Arc<SocksObservations>,
}

impl HttpNetwork {
    pub fn new(route: HttpRoute, request_timeout: Duration) -> io::Result<Self> {
        Self::with_builder(route, client_builder(request_timeout))
    }

    fn with_builder(route: HttpRoute, builder: ClientBuilder) -> io::Result<Self> {
        let builder = builder.no_proxy();
        let builder = match &route {
            HttpRoute::Direct => builder,
            HttpRoute::Lan(_) => builder.dns_resolver(RejectLocalDns),
            HttpRoute::Tor(endpoint) => {
                let proxy = Proxy::all(format!("socks5h://{}", endpoint.socket_addr()))
                    .map_err(io::Error::other)?;
                builder.dns_resolver(RejectLocalDns).proxy(proxy)
            }
        };
        let client = builder.build().map_err(io::Error::other)?;
        let runtime = runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(Self {
            route,
            client,
            runtime: Arc::new(runtime),
            socks: Arc::default(),
        })
    }

    /// Returns the route bound to this HTTP client.
    pub fn route(&self) -> &HttpRoute {
        &self.route
    }

    /// Returns a snapshot of this route's connection observations.
    pub fn socks_status(&self) -> Option<SocksStatus> {
        matches!(self.route, HttpRoute::Tor(_)).then(|| self.socks.status())
    }

    /// Uses the shared network with Esplora-specific API URL and throttling state.
    pub fn esplora(&self, api: &str) -> io::Result<HttpTransport> {
        let base_url = match &self.route {
            HttpRoute::Tor(_) => parse_tor_api_url(api)?,
            HttpRoute::Lan(endpoint) => endpoint.0.clone(),
            HttpRoute::Direct => parse_base_url(api)?,
        };
        Ok(HttpTransport {
            base_url,
            network: self.clone(),
            pace: Arc::default(),
            proxy_unreachable: Arc::default(),
        })
    }
}

/// HTTP(S) transport for the synchronous Esplora adapter. Call from a blocking worker.
#[derive(Clone)]
pub struct HttpTransport {
    base_url: Url,
    network: HttpNetwork,
    pace: Arc<Mutex<RequestPace>>,
    proxy_unreachable: Arc<AtomicBool>,
}

impl HttpTransport {
    /// Validates an API URL without building a client or making a request.
    pub fn normalize_api_url(base_url: &str) -> io::Result<String> {
        Ok(parse_base_url(base_url)?
            .as_str()
            .trim_end_matches('/')
            .to_owned())
    }

    /// Uses the given API base URL and a deadline covering each entire HTTP request.
    pub fn new(base_url: &str, request_timeout: Duration) -> io::Result<Self> {
        parse_base_url(base_url)?;
        HttpNetwork::new(HttpRoute::Direct, request_timeout)?.esplora(base_url)
    }

    /// Uses only the given SOCKS endpoint, with API hostname resolution by the proxy.
    pub fn via_tor(
        base_url: &str,
        endpoint: TorSocksEndpoint,
        request_timeout: Duration,
    ) -> io::Result<Self> {
        parse_tor_api_url(base_url)?;
        HttpNetwork::new(HttpRoute::Tor(endpoint), request_timeout)?.esplora(base_url)
    }

    /// Connects directly to a numeric RFC 1918 or IPv6 ULA API address.
    pub fn direct_lan(base_url: &str, request_timeout: Duration) -> io::Result<Self> {
        let endpoint = LanApiEndpoint::parse(base_url)?;
        HttpNetwork::new(HttpRoute::Lan(endpoint), request_timeout)?.esplora(base_url)
    }

    /// Takes the observed TCP connection failure to the configured proxy, if any.
    /// Read at the boundaries of a worker operation using this transport.
    pub fn take_unreachable_proxy(&self) -> Option<TorSocksEndpoint> {
        match self.network.route {
            HttpRoute::Tor(endpoint) if self.proxy_unreachable.swap(false, Ordering::Relaxed) => {
                Some(endpoint)
            }
            _ => None,
        }
    }

    /// Returns the parsed API base URL used to build requests.
    pub fn base_url(&self) -> &str {
        self.base_url.as_str()
    }

    async fn read_response(&self, path: &str) -> RequestResult {
        let mut url = self.base_url.clone();
        let base_path = self.base_url.path().trim_end_matches('/');
        url.set_path(&format!("{base_path}/{}", path.trim_start_matches('/')));
        let response = match self.network.client.get(url).send().await {
            Ok(response) => response,
            Err(error) => {
                if matches!(self.network.route, HttpRoute::Tor(_)) && proxy_tcp_failed(&error) {
                    self.proxy_unreachable.store(true, Ordering::Relaxed);
                }
                return RequestResult {
                    body: Err(TransportError::Unavailable),
                    cooldown: None,
                    phase: observe_error(&error),
                };
            }
        };
        let status = response.status();
        if !status.is_success() {
            let retry = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| retry_after(value.to_str().ok()?, SystemTime::now()));
            let cooldown = match status {
                StatusCode::TOO_MANY_REQUESTS => Some(retry.unwrap_or(DEFAULT_COOLDOWN)),
                StatusCode::SERVICE_UNAVAILABLE => retry,
                _ => None,
            };
            return RequestResult {
                body: Err(TransportError::HttpStatus(status.as_u16())),
                cooldown,
                phase: ResponsePhase::Responded,
            };
        }
        let body = response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|_| TransportError::Unavailable);
        RequestResult {
            body,
            cooldown: None,
            phase: ResponsePhase::Responded,
        }
    }

    async fn read_many(
        &self,
        paths: &[String],
        pace: &mut RequestPace,
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(ResponseBody) -> bool,
    ) {
        let mut paths = paths.iter();
        // Once throttled, finish already issued requests and retry throttled slots
        // in order. Keep their successful neighbours without sending them again.
        while let Some(first) = paths.next() {
            let width = if pace.serial { 1 } else { PARALLEL_REQUESTS };
            let mut slots = std::iter::once(first)
                .chain(paths.by_ref().take(width - 1))
                .map(|path| (path, Some(Box::pin(self.read_response(path))), None))
                .collect::<Vec<_>>();
            wait_for_pace(pace).await;
            let group =
                matches!(self.network.route, HttpRoute::Tor(_)).then(|| self.network.socks.begin());
            let mut phase = ResponsePhase::Unknown;
            let mut completed = true;
            let mut keep_going = true;
            for index in 0..slots.len() {
                poll_fn(|cx| {
                    for (_, pending, ready) in &mut slots[index..] {
                        if let Some(request) = pending
                            && let Poll::Ready(result) = request.as_mut().poll(cx)
                        {
                            if let Some(delay) = result.cooldown {
                                pace.serial = true;
                                pace.pause(delay.max(SERIAL_INTERVAL));
                            }
                            *ready = Some(result);
                            *pending = None;
                        }
                    }
                    match &slots[index].2 {
                        Some(result) if result.cooldown.is_none() => Poll::Ready(()),
                        Some(_)
                            if slots[index..]
                                .iter()
                                .all(|(_, pending, _)| pending.is_none()) =>
                        {
                            Poll::Ready(())
                        }
                        _ => Poll::Pending,
                    }
                })
                .await;

                // A retry is ready only once the other in-flight requests have finished.
                let mut result = slots[index].2.take().expect("completed response");
                if result.cooldown.is_some() {
                    wait_for_pace(pace).await;
                    result = self.read_response(slots[index].0).await;
                    pace.pause(
                        result
                            .cooldown
                            .unwrap_or(SERIAL_INTERVAL)
                            .max(SERIAL_INTERVAL),
                    );
                } else if pace.serial {
                    pace.pause(SERIAL_INTERVAL);
                }

                phase = phase.max(result.phase);
                if !report(result.body) {
                    keep_going = false;
                    // The consumer can stop on a failed result. Count any neighbours
                    // that already settled but discard the group if work is dropped.
                    completed = slots[index + 1..].iter().all(|(_, _, ready)| {
                        ready.as_ref().is_some_and(|result| {
                            phase = phase.max(result.phase);
                            result.cooldown.is_none()
                        })
                    });
                    break;
                }
            }
            if completed
                && !cancelled.load(Ordering::Relaxed)
                && let Some(group) = group
            {
                group.finish(phase);
            }
            if !keep_going {
                return;
            }
        }
    }
}

impl Transport for HttpTransport {
    fn get(&mut self, path: &str) -> ResponseBody {
        self.get_cancellable(path, &AtomicBool::new(false))
    }

    fn get_cancellable(&mut self, path: &str, cancelled: &AtomicBool) -> ResponseBody {
        let mut result = Err(TransportError::Cancelled);
        self.get_many_cancellable(&[path.to_owned()], cancelled, &mut |body| {
            result = body;
            true
        });
        result
    }

    fn batch_size(&self) -> usize {
        self.pace
            .try_lock()
            .ok()
            .filter(|pace| !pace.serial)
            .map_or(1, |_| PARALLEL_REQUESTS)
    }

    fn get_many_cancellable(
        &mut self,
        paths: &[String],
        cancelled: &AtomicBool,
        report: &mut dyn FnMut(ResponseBody) -> bool,
    ) {
        let mut pace = loop {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            match self.pace.try_lock() {
                Ok(pace) => break pace,
                Err(TryLockError::WouldBlock) => thread::sleep(CANCEL_INTERVAL),
                Err(TryLockError::Poisoned(_)) => panic!("HTTP request pace lock"),
            }
        };
        self.network.runtime.block_on(async {
            let mut report_active = |body| !cancelled.load(Ordering::Relaxed) && report(body);
            let mut batch = pin!(self.read_many(paths, &mut pace, cancelled, &mut report_active));
            // Dropping the batch cancels its in-flight requests and any cooldown wait.
            while !cancelled.load(Ordering::Relaxed) {
                if time::timeout(CANCEL_INTERVAL, batch.as_mut()).await.is_ok() {
                    break;
                }
            }
        });
    }
}

async fn wait_for_pace(pace: &RequestPace) {
    loop {
        let remaining = pace.remaining();
        if remaining.is_zero() {
            return;
        }
        // Sleep in bounded increments even for very large Retry-After values.
        time::sleep(remaining.min(Duration::from_secs(60))).await;
    }
}

fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return value.parse().ok().map(Duration::from_secs);
    }
    let date = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    Some(
        SystemTime::from(date)
            .duration_since(now)
            .unwrap_or_default(),
    )
}

fn parse_base_url(input: &str) -> io::Result<Url> {
    let explicit_scheme = input.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    });
    let url = Url::parse(input).map_err(invalid_input)?;
    if !explicit_scheme
        || !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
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

fn observe_error(error: &reqwest::Error) -> ResponsePhase {
    if error.is_connect() {
        ResponsePhase::ConnectFailed
    } else {
        ResponsePhase::Unknown
    }
}

fn proxy_tcp_failed(error: &reqwest::Error) -> bool {
    if !error.is_connect() {
        return false;
    }
    // hyper-util 0.1.22 distinguishes failure to open the connection to the
    // numeric proxy from SOCKS negotiation and target errors. Its SOCKS error
    // is private and does not expose the TCP error through Error::source.
    let mut source = error.source();
    while let Some(cause) = source {
        if cause.to_string() == "SOCKS error: failed to create underlying connection" {
            return true;
        }
        source = cause.source();
    }
    false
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

fn is_private_lan(ip: IpAddr) -> bool {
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

fn client_builder(request_timeout: Duration) -> ClientBuilder {
    Client::builder()
        .timeout(request_timeout)
        .redirect(Policy::none())
}

struct RejectLocalDns;

impl Resolve for RejectLocalDns {
    fn resolve(&self, _: Name) -> Resolving {
        Box::pin(async { Err(io::Error::other("local DNS is disabled for this route").into()) })
    }
}

fn invalid_input(reason: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_retry_after_seconds_and_http_dates() {
        let now =
            SystemTime::from(chrono::DateTime::parse_from_rfc3339("2026-12-18T12:00:00Z").unwrap());
        assert_eq!(retry_after("7", now), Some(Duration::from_secs(7)));
        assert_eq!(
            retry_after("Fri, 18 Dec 2026 12:00:12 GMT", now),
            Some(Duration::from_secs(12))
        );
        assert_eq!(
            retry_after("Fri, 18 Dec 2026 11:00:00 GMT", now),
            Some(Duration::ZERO)
        );
        assert_eq!(retry_after("tomorrow", now), None);
    }
}

#[cfg(test)]
mod route_tests;
