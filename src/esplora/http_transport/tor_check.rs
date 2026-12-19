use reqwest::{Response, Url};
use serde::Deserialize;

use super::{
    HttpNetwork, HttpRoute, ResponsePhase, TorSocksEndpoint, observe_error, proxy_tcp_failed,
};

const CHECK_URL: &str = "https://check.torproject.org/api/ip";
const MAX_RESPONSE_BYTES: usize = 4096;

/// The outcome of a single request to Tor Check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TorCheckOutcome {
    Recognized,
    NotRecognized,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TorCheckReport {
    pub outcome: TorCheckOutcome,
    pub unreachable_proxy: Option<TorSocksEndpoint>,
}

#[derive(Deserialize)]
struct CheckResponse {
    #[serde(rename = "IsTor")]
    is_tor: bool,
}

impl HttpNetwork {
    /// Checks the exit seen by Tor Check via this route's client. Call from a worker.
    /// Returns a failed check without sending a request on a non-Tor route.
    pub fn check_tor(&self) -> TorCheckReport {
        let mut report = TorCheckReport {
            outcome: TorCheckOutcome::Failed,
            unreachable_proxy: None,
        };
        let HttpRoute::Tor(endpoint) = self.route else {
            return report;
        };
        let url = Url::parse(CHECK_URL).expect("valid Tor Check URL");
        self.runtime.block_on(async {
            let group = self.socks.begin();
            match self.client.get(url).send().await {
                Ok(response) => {
                    report.outcome = read_check_response(response).await;
                    group.finish(ResponsePhase::Responded);
                }
                Err(error) => {
                    if proxy_tcp_failed(&error) {
                        report.unreachable_proxy = Some(endpoint);
                    }
                    group.finish(observe_error(&error));
                }
            }
        });
        report
    }
}

async fn read_check_response(mut response: Response) -> TorCheckOutcome {
    if !response.status().is_success() {
        return TorCheckOutcome::Failed;
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if chunk.len() <= MAX_RESPONSE_BYTES - body.len() => {
                body.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            _ => return TorCheckOutcome::Failed,
        }
    }
    match serde_json::from_slice::<CheckResponse>(&body) {
        Ok(check) if check.is_tor => TorCheckOutcome::Recognized,
        Ok(_) => TorCheckOutcome::NotRecognized,
        Err(_) => TorCheckOutcome::Failed,
    }
}
