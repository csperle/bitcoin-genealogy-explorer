use std::{
    error::Error,
    future::{Future, poll_fn},
    io,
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
use rustls_platform_verifier::ConfigVerifierExt;
use tokio::{runtime, time};
use tokio_rustls::rustls::{ClientConfig, RootCertStore, pki_types::CertificateDer};

use super::{Transport, TransportError};

const CANCEL_INTERVAL: Duration = Duration::from_millis(25);
const PARALLEL_REQUESTS: usize = 3;
const DEFAULT_COOLDOWN: Duration = Duration::from_secs(2);
const SERIAL_INTERVAL: Duration = Duration::from_millis(500);

type ResponseBody = Result<Vec<u8>, TransportError>;

mod route;
mod stream;
pub use route::{HttpRoute, LanApiEndpoint, TorSocksEndpoint};
pub(crate) use stream::Stream;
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

/// Owns the HTTP connection pool and runtime for one configured route.
#[derive(Clone)]
pub struct HttpNetwork {
    route: HttpRoute,
    client: Client,
    runtime: Arc<runtime::Runtime>,
    timeout: Duration,
    tls: Arc<ClientConfig>,
    socks: Arc<SocksObservations>,
}

impl HttpNetwork {
    pub fn new(route: HttpRoute, request_timeout: Duration) -> io::Result<Self> {
        let tls = platform_tls_config()?;
        Self::with_parts(route, client_builder(request_timeout), request_timeout, tls)
    }

    /// Builds a network that trusts only the given DER-encoded root certificates.
    /// The default constructor keeps the platform verifier.
    pub fn with_root_certificates(
        route: HttpRoute,
        request_timeout: Duration,
        roots: impl IntoIterator<Item = Vec<u8>>,
    ) -> io::Result<Self> {
        let mut certificates = Vec::new();
        let mut tls_roots = RootCertStore::empty();
        for root in roots {
            let certificate = reqwest::Certificate::from_der(&root).map_err(io::Error::other)?;
            certificates.push(certificate);
            tls_roots
                .add(CertificateDer::from(root))
                .map_err(io::Error::other)?;
        }
        let tls = ClientConfig::builder_with_provider(Arc::new(
            tokio_rustls::rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(tls_roots)
        .with_no_client_auth();
        let builder = client_builder(request_timeout).tls_certs_only(certificates);
        Self::with_parts(route, builder, request_timeout, tls)
    }

    fn with_parts(
        route: HttpRoute,
        builder: ClientBuilder,
        timeout: Duration,
        tls: ClientConfig,
    ) -> io::Result<Self> {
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
            timeout,
            tls: Arc::new(tls),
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
        Ok(self.transport(self.route.api_url(api)?))
    }

    fn transport(&self, base_url: Url) -> HttpTransport {
        HttpTransport {
            base_url,
            network: self.clone(),
            pace: Arc::default(),
            proxy_unreachable: Arc::default(),
        }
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
        Ok(HttpRoute::Direct
            .api_url(base_url)?
            .as_str()
            .trim_end_matches('/')
            .to_owned())
    }

    /// Uses the given API base URL and a deadline covering each entire HTTP request.
    pub fn new(base_url: &str, request_timeout: Duration) -> io::Result<Self> {
        Self::on_route(HttpRoute::Direct, base_url, request_timeout)
    }

    /// Uses only the given SOCKS endpoint, with API hostname resolution by the proxy.
    pub fn via_tor(
        base_url: &str,
        endpoint: TorSocksEndpoint,
        request_timeout: Duration,
    ) -> io::Result<Self> {
        Self::on_route(HttpRoute::Tor(endpoint), base_url, request_timeout)
    }

    /// Connects directly to a numeric RFC 1918 or IPv6 ULA API address.
    pub fn direct_lan(base_url: &str, request_timeout: Duration) -> io::Result<Self> {
        let endpoint = LanApiEndpoint::parse(base_url)?;
        Self::on_route(HttpRoute::Lan(endpoint), base_url, request_timeout)
    }

    fn on_route(route: HttpRoute, api: &str, timeout: Duration) -> io::Result<Self> {
        let url = route.api_url(api)?;
        Ok(HttpNetwork::new(route, timeout)?.transport(url))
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

    pub(crate) fn has_base_path(&self) -> bool {
        self.base_url.path() != "/"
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
        match self.pace.try_lock() {
            Ok(pace) if !pace.serial => PARALLEL_REQUESTS,
            Ok(_) | Err(TryLockError::WouldBlock) => 1,
            Err(TryLockError::Poisoned(poisoned)) => {
                let serial = poisoned.into_inner().serial;
                self.pace.clear_poison();
                if serial { 1 } else { PARALLEL_REQUESTS }
            }
        }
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
                Err(TryLockError::Poisoned(poisoned)) => {
                    let pace = poisoned.into_inner();
                    self.pace.clear_poison();
                    break pace;
                }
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

fn client_builder(request_timeout: Duration) -> ClientBuilder {
    Client::builder()
        .timeout(request_timeout)
        .redirect(Policy::none())
}

fn platform_tls_config() -> io::Result<ClientConfig> {
    ClientConfig::with_platform_verifier().map_err(io::Error::other)
}

struct RejectLocalDns;

impl Resolve for RejectLocalDns {
    fn resolve(&self, _: Name) -> Resolving {
        Box::pin(async { Err(io::Error::other("local DNS is disabled for this route").into()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_a_poisoned_request_pace_lock() {
        let mut transport =
            HttpTransport::new("https://127.0.0.1:1/api", Duration::from_secs(1)).unwrap();
        for recover_before_batch_size in [true, false] {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = transport.pace.lock().unwrap();
                panic!("poison request pace");
            }));
            if recover_before_batch_size {
                let mut report = |_: ResponseBody| true;
                transport.get_many_cancellable(&[], &AtomicBool::new(false), &mut report);
            }
            assert_eq!(transport.batch_size(), PARALLEL_REQUESTS);
            assert!(transport.pace.try_lock().is_ok());
        }
    }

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
