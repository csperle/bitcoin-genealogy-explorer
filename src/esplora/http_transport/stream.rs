//! TCP streams use the same validated endpoint and proxy policy as HTTP.
use super::*;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, rustls::pki_types::ServerName};

pub(crate) trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}
pub(crate) type Stream = BufReader<Box<dyn Duplex>>;

enum IoOutcome<T> {
    Completed(io::Result<T>),
    TimedOut,
    Cancelled,
}

impl HttpTransport {
    pub(crate) fn api_subdirectory(&self) -> Self {
        let mut other = self.clone();
        other.base_url.set_path("/api");
        other
    }

    fn run_io_outcome<T>(
        &self,
        cancelled: &AtomicBool,
        task: impl Future<Output = io::Result<T>>,
    ) -> IoOutcome<T> {
        self.network.runtime.block_on(async {
            let mut request = pin!(time::timeout(self.network.timeout, task));
            while !cancelled.load(Ordering::Relaxed) {
                if let Ok(result) = time::timeout(CANCEL_INTERVAL, request.as_mut()).await {
                    return match result {
                        Ok(result) => IoOutcome::Completed(result),
                        Err(_) => IoOutcome::TimedOut,
                    };
                }
            }
            IoOutcome::Cancelled
        })
    }

    pub(crate) fn run_io<T>(
        &self,
        cancelled: &AtomicBool,
        task: impl Future<Output = io::Result<T>>,
    ) -> Result<T, TransportError> {
        match self.run_io_outcome(cancelled, task) {
            IoOutcome::Completed(Ok(value)) => Ok(value),
            IoOutcome::Completed(Err(_)) | IoOutcome::TimedOut => Err(TransportError::Unavailable),
            IoOutcome::Cancelled => Err(TransportError::Cancelled),
        }
    }

    pub(crate) fn connect_stream(&self, cancelled: &AtomicBool) -> Result<Stream, TransportError> {
        let observation =
            matches!(self.network.route, HttpRoute::Tor(_)).then(|| self.network.socks.begin());
        match self.run_io_outcome(cancelled, self.open_stream()) {
            IoOutcome::Completed(Ok(stream)) => {
                if let Some(observation) = observation {
                    observation.finish(ResponsePhase::Responded);
                }
                Ok(stream)
            }
            IoOutcome::Completed(Err(_)) => {
                if let Some(observation) = observation {
                    observation.finish(ResponsePhase::ConnectFailed);
                }
                Err(TransportError::Unavailable)
            }
            IoOutcome::TimedOut => {
                if let Some(observation) = observation {
                    observation.finish(ResponsePhase::Unknown);
                }
                Err(TransportError::Unavailable)
            }
            IoOutcome::Cancelled => Err(TransportError::Cancelled),
        }
    }

    async fn open_stream(&self) -> io::Result<Stream> {
        let host = self.base_url.host_str().unwrap().trim_matches(['[', ']']);
        let port = self.base_url.port_or_known_default().unwrap();
        let stream = match self.network.route {
            HttpRoute::Tor(proxy) => {
                let mut stream = match TcpStream::connect(proxy.socket_addr()).await {
                    Ok(stream) => stream,
                    Err(error) => {
                        self.proxy_unreachable.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                };
                socks_connect(&mut stream, host, port).await?;
                stream
            }
            HttpRoute::Direct | HttpRoute::Lan(_) => TcpStream::connect((host, port)).await?,
        };
        let stream: Box<dyn Duplex> = if self.base_url.scheme() == "https" {
            let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
            Box::new(
                TlsConnector::from(Arc::clone(&self.network.tls))
                    .connect(name, stream)
                    .await?,
            )
        } else {
            Box::new(stream)
        };
        Ok(BufReader::new(stream))
    }
}

// SOCKS5 CONNECT with no authentication. Never resolve a target name locally.
async fn socks_connect(stream: &mut TcpStream, host: &str, port: u16) -> io::Result<()> {
    let invalid = || io::Error::other("SOCKS5 connection failed");
    stream.write_all(&[5, 1, 0]).await?;
    let mut auth = [0; 2];
    stream.read_exact(&mut auth).await?;
    if auth != [5, 0] {
        return Err(invalid());
    }
    let mut request = vec![5, 1, 0];
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            request.push(1);
            request.extend(ip.octets())
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            request.push(4);
            request.extend(ip.octets())
        }
        Err(_) => {
            request.extend([3, u8::try_from(host.len()).map_err(|_| invalid())?]);
            request.extend(host.as_bytes())
        }
    }
    request.extend(port.to_be_bytes());
    stream.write_all(&request).await?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await?;
    let length = match reply {
        [5, 0, 0, 1] => 4,
        [5, 0, 0, 4] => 16,
        [5, 0, 0, 3] => usize::from(stream.read_u8().await?),
        _ => return Err(invalid()),
    };
    stream.read_exact(&mut [0; 257][..length + 2]).await?;
    Ok(())
}
