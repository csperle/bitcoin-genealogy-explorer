use std::{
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

use reqwest::{Client, StatusCode, Url, header::RETRY_AFTER, redirect::Policy};
use tokio::{runtime, time};

use super::{Transport, TransportError};

const CANCEL_INTERVAL: Duration = Duration::from_millis(25);
const PARALLEL_REQUESTS: usize = 3;
const DEFAULT_COOLDOWN: Duration = Duration::from_secs(2);
const SERIAL_INTERVAL: Duration = Duration::from_millis(500);

type ResponseBody = Result<Vec<u8>, TransportError>;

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

/// HTTP(S) transport for the synchronous Esplora adapter. Call from a blocking worker.
#[derive(Clone)]
pub struct HttpTransport {
    base_url: Url,
    client: Client,
    runtime: Arc<runtime::Runtime>,
    pace: Arc<Mutex<RequestPace>>,
}

impl HttpTransport {
    /// Uses the given API base URL and a deadline covering each entire HTTP request.
    pub fn new(base_url: &str, request_timeout: Duration) -> io::Result<Self> {
        let explicit_scheme = base_url.split_once("://").is_some_and(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
        });
        let base_url = Url::parse(base_url).map_err(invalid_base_url)?;
        if !explicit_scheme
            || !matches!(base_url.scheme(), "http" | "https")
            || base_url.host().is_none()
            || !base_url.username().is_empty()
            || base_url.password().is_some()
            || base_url.query().is_some()
            || base_url.fragment().is_some()
        {
            return Err(invalid_base_url(
                "expected an HTTP(S) URL without credentials, query or fragment",
            ));
        }
        let client = Client::builder()
            .timeout(request_timeout)
            .redirect(Policy::none())
            .build()
            .map_err(io::Error::other)?;
        let runtime = runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(Self {
            base_url,
            client,
            runtime: Arc::new(runtime),
            pace: Arc::default(),
        })
    }

    /// Returns the parsed API base URL used to build requests.
    pub fn base_url(&self) -> &str {
        self.base_url.as_str()
    }

    async fn read_response(&self, path: &str) -> (ResponseBody, Option<Duration>) {
        let mut url = self.base_url.clone();
        let base_path = self.base_url.path().trim_end_matches('/');
        url.set_path(&format!("{base_path}/{}", path.trim_start_matches('/')));
        let Ok(response) = self.client.get(url).send().await else {
            return (Err(TransportError::Unavailable), None);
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
            return (Err(TransportError::HttpStatus(status.as_u16())), cooldown);
        }
        let body = response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|_| TransportError::Unavailable);
        (body, None)
    }

    async fn read_many(
        &self,
        paths: &[String],
        pace: &mut RequestPace,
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
            for index in 0..slots.len() {
                poll_fn(|cx| {
                    for (_, pending, ready) in &mut slots[index..] {
                        if let Some(request) = pending
                            && let Poll::Ready((body, cooldown)) = request.as_mut().poll(cx)
                        {
                            if let Some(delay) = cooldown {
                                pace.serial = true;
                                pace.pause(delay.max(SERIAL_INTERVAL));
                            }
                            *ready = Some((body, cooldown.is_some()));
                            *pending = None;
                        }
                    }
                    match &slots[index].2 {
                        Some((_, false)) => Poll::Ready(()),
                        Some((_, true))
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
                let (mut body, retry) = slots[index].2.take().expect("completed response");
                if retry {
                    wait_for_pace(pace).await;
                    let (retried, cooldown) = self.read_response(slots[index].0).await;
                    body = retried;
                    pace.pause(cooldown.unwrap_or(SERIAL_INTERVAL).max(SERIAL_INTERVAL));
                } else if pace.serial {
                    pace.pause(SERIAL_INTERVAL);
                }

                if !report(body) {
                    return;
                }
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
        self.runtime.block_on(async {
            let mut report_active = |body| !cancelled.load(Ordering::Relaxed) && report(body);
            let mut batch = pin!(self.read_many(paths, &mut pace, &mut report_active));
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

fn invalid_base_url(reason: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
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
