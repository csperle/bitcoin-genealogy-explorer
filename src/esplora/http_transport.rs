use std::{
    io,
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use reqwest::{Client, Url, redirect::Policy};
use tokio::{runtime, time};

use super::{Transport, TransportError};

const CANCEL_INTERVAL: Duration = Duration::from_millis(25);

/// HTTP(S) transport for the synchronous Esplora adapter. Call from a blocking worker.
pub struct HttpTransport {
    base_url: Url,
    client: Client,
    runtime: runtime::Runtime,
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
            runtime,
        })
    }

    /// Returns the parsed API base URL used to build requests.
    pub fn base_url(&self) -> &str {
        self.base_url.as_str()
    }

    async fn read_response(&self, url: Url) -> Result<Vec<u8>, TransportError> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|_| TransportError::Unavailable)?;
        let status = response.status();
        if !status.is_success() {
            return Err(TransportError::HttpStatus(status.as_u16()));
        }
        let body = response
            .bytes()
            .await
            .map_err(|_| TransportError::Unavailable)?;
        Ok(body.to_vec())
    }
}

impl Transport for HttpTransport {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError> {
        self.get_cancellable(path, &AtomicBool::new(false))
    }

    fn get_cancellable(
        &mut self,
        path: &str,
        cancelled: &AtomicBool,
    ) -> Result<Vec<u8>, TransportError> {
        let mut url = self.base_url.clone();
        let base_path = self.base_url.path().trim_end_matches('/');
        url.set_path(&format!("{base_path}/{}", path.trim_start_matches('/')));

        self.runtime.block_on(async {
            let mut request = pin!(self.read_response(url));
            // Keep polling the same request between checks. Returning drops it.
            while !cancelled.load(Ordering::Relaxed) {
                if let Ok(result) = time::timeout(CANCEL_INTERVAL, request.as_mut()).await {
                    return if cancelled.load(Ordering::Relaxed) {
                        Err(TransportError::Cancelled)
                    } else {
                        result
                    };
                }
            }
            Err(TransportError::Cancelled)
        })
    }
}

fn invalid_base_url(reason: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}
