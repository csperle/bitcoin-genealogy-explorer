#[path = "../../../tests/support/socks.rs"]
mod socks;
use socks::read_named_socks_target;

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};

use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use serde_json::{Value, json};

use super::*;
use crate::{
    AnalysisStart,
    esplora::{Esplora, EsploraInputSource},
};

const TIMEOUT: Duration = Duration::from_secs(3);
const API_HOST: &str = "esplora-route-test.invalid";

#[test]
fn validates_and_canonicalizes_route_addresses() {
    let socks = |ip: &str, port| TorSocksEndpoint::new(ip.parse().unwrap(), port);
    let endpoint = socks("127.0.0.1", 9050).unwrap();
    assert_eq!(socks("::ffff:7f00:1", 9050).unwrap(), endpoint);
    assert_eq!(endpoint.socket_addr().to_string(), "127.0.0.1:9050");
    assert_eq!(
        socks("0:0:0:0:0:0:0:1", 65535).unwrap(),
        socks("::1", 65535).unwrap()
    );
    for ip in [
        "10.1.2.3",
        "172.31.1.1",
        "192.168.1.1",
        "fc00::1",
        "fd00::1",
    ] {
        assert!(socks(ip, 1).is_ok(), "{ip}");
    }
    for ip in [
        "0.0.0.0",
        "8.8.8.8",
        "172.32.1.1",
        "169.254.1.1",
        "::",
        "fe80::1",
        "2001:4860::1",
    ] {
        assert!(socks(ip, 9050).is_err(), "{ip}");
    }
    assert!(socks("127.0.0.1", 0).is_err());

    for url in [
        "https://blockstream.info/api/",
        "http://example.com:3000/esplora",
        "http://example.onion/api/",
        "https://[2001:4860::1]/api/",
        "http://8.8.8.8/api/",
    ] {
        assert!(
            HttpTransport::via_tor(url, endpoint, TIMEOUT).is_ok(),
            "{url}"
        );
        assert!(HttpTransport::direct_lan(url, TIMEOUT).is_err(), "{url}");
        assert!(HttpTransport::new(url, TIMEOUT).is_ok(), "{url}");
    }

    for (input, canonical) in [
        ("http://10.1.2.3/api/", "http://10.1.2.3/api/"),
        ("http://172.16.1.2/api/", "http://172.16.1.2/api/"),
        ("http://172.31.1.2/api/", "http://172.31.1.2/api/"),
        (
            "http://0xc0a80114:3000/api/",
            "http://192.168.1.20:3000/api/",
        ),
        (
            "https://[::ffff:c0a8:114]/api/",
            "https://192.168.1.20/api/",
        ),
        ("http://[FC00:0:0:0:0:0:0:1]/api/", "http://[fc00::1]/api/"),
        ("http://[fd00::1]/api/", "http://[fd00::1]/api/"),
    ] {
        assert_eq!(
            HttpTransport::direct_lan(input, TIMEOUT)
                .unwrap()
                .base_url(),
            canonical
        );
        let Err(error) = HttpTransport::via_tor(input, endpoint, TIMEOUT) else {
            panic!("{input} was allowed through Tor");
        };
        assert!(error.to_string().contains("direct connection"));
    }
    assert_eq!(
        HttpTransport::via_tor("http://[::ffff:8.8.8.8]:8080/api/", endpoint, TIMEOUT)
            .unwrap()
            .base_url(),
        "http://8.8.8.8:8080/api/"
    );

    for host in [
        "localhost",
        "sub.localhost.",
        "%6cocalhost",
        "node.LOCAL.",
        "node.lan",
        "esplora.internal",
        "intranet",
        "home.arpa",
        "127.1",
        "[::1]",
        "[::ffff:127.0.0.1]",
        "0.0.0.0",
        "[fe80::1]",
        "169.254.169.254",
    ] {
        let url = format!("http://{host}/api/");
        assert!(
            HttpTransport::via_tor(&url, endpoint, TIMEOUT).is_err(),
            "{url}"
        );
        assert!(HttpTransport::direct_lan(&url, TIMEOUT).is_err(), "{url}");
    }

    for (invalid_tor, invalid_lan) in [
        ("ftp://example.com", "ftp://10.1.2.3"),
        ("example.com", "10.1.2.3"),
        ("https://user@example.com", "https://user@10.1.2.3"),
        ("http://example.com?", "http://10.1.2.3?"),
        ("http://example.com#", "http://10.1.2.3#"),
        ("http://example.com:65536", "http://10.1.2.3:65536"),
    ] {
        assert!(HttpTransport::via_tor(invalid_tor, endpoint, TIMEOUT).is_err());
        assert!(HttpTransport::direct_lan(invalid_lan, TIMEOUT).is_err());
    }
}

#[test]
fn tor_http_uses_ipv4_and_mapped_ipv4_proxy_routes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = TorSocksEndpoint::new(
        "::ffff:127.0.0.1".parse().unwrap(),
        listener.local_addr().unwrap().port(),
    )
    .unwrap();
    check_tor_http(listener, endpoint);
}

#[test]
fn tor_http_uses_ipv6_proxy_route() {
    let listener = TcpListener::bind("[::1]:0").unwrap();
    let endpoint = endpoint(&listener);
    check_tor_http(listener, endpoint);
}

#[test]
fn private_lan_listener_supports_both_routes() {
    let ip = match std::env::var("ESPLORA_TEST_LAN_IP") {
        Ok(ip) => {
            let address = ip.parse().expect("numeric ESPLORA_TEST_LAN_IP");
            assert!(
                route::is_private_lan(address),
                "ESPLORA_TEST_LAN_IP must be private"
            );
            address
        }
        Err(_) => {
            // Determine the interface address without sending a packet.
            let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
            match socket.connect("192.0.2.1:9") {
                Ok(()) => socket.local_addr().unwrap().ip(),
                Err(error) => {
                    eprintln!("LAN listener unavailable: {error}");
                    return;
                }
            }
        }
    };
    if !route::is_private_lan(ip) {
        eprintln!("No private LAN address detected: {ip}");
        return;
    }

    let socks = TcpListener::bind((ip, 0)).unwrap();
    let endpoint = endpoint(&socks);
    check_tor_http(socks, endpoint);

    let api = TcpListener::bind((ip, 0)).unwrap();
    let address = api.local_addr().unwrap();
    let mut transport =
        HttpTransport::direct_lan(&format!("http://{address}/api/"), TIMEOUT).unwrap();
    serve(
        api,
        |listener| {
            serve_esplora(listener, |_| {}, true);
            let mut stream = accept(listener);
            assert_eq!(request_line(&stream), "GET /api/redirect HTTP/1.1");
            redirect(&mut stream);
        },
        || {
            run_esplora(&transport);
            assert_eq!(
                transport.get("redirect"),
                Err(TransportError::HttpStatus(302))
            );
        },
    );
    assert_eq!(
        transport.get("blocks/tip/hash"),
        Err(TransportError::Unavailable)
    );
}

#[test]
fn requests_from_parallel_batch_and_retry_stay_on_tor() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut transport = tor_transport(&listener);
    serve(
        listener,
        |listener| {
            let mut requests = Vec::new();
            for _ in 0..3 {
                let mut stream = accept(listener);
                socks_handshake(&mut stream, 80);
                requests.push((request_line(&stream), stream));
            }
            for (line, mut stream) in requests {
                if line == "GET /api/tx/b HTTP/1.1" {
                    throttle(&mut stream);
                } else {
                    reply_ok(&mut stream);
                }
            }
            let mut retry = accept(listener);
            socks_handshake(&mut retry, 80);
            assert_eq!(request_line(&retry), "GET /api/tx/b HTTP/1.1");
            reply_ok(&mut retry);
        },
        || {
            let paths = ["tx/a", "tx/b", "tx/c"].map(str::to_owned);
            let mut results = Vec::new();
            transport.get_many_cancellable(&paths, &AtomicBool::new(false), &mut |result| {
                results.push(result);
                true
            });
            assert_eq!(results, vec![Ok(b"ok".to_vec()); 3]);
            assert_eq!(transport.batch_size(), 1);
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::Responded)
            );
        },
    );
}

#[test]
fn reqwest_distinguishes_connection_errors_and_response_headers_over_socks() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut transport = HttpNetwork::new(
        HttpRoute::Tor(endpoint(&listener)),
        Duration::from_millis(350),
    )
    .unwrap()
    .esplora(&format!("http://{API_HOST}/api"))
    .unwrap();
    let (finished, wait) = mpsc::channel();
    serve(
        listener,
        move |listener| {
            let mut stream = accept(listener);
            socks_handshake(&mut stream, 80);
            assert_eq!(request_line(&stream), "GET /api/ HTTP/1.1");
            stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
            assert_eq!(request_line(&stream), "GET /api/ HTTP/1.1");
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n")
                .unwrap();
            wait.recv_timeout(TIMEOUT).unwrap();
        },
        || {
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::Unchecked)
            );
            assert_eq!(transport.get(""), Err(TransportError::HttpStatus(404)));
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::Responded)
            );
            assert_eq!(transport.get(""), Err(TransportError::Unavailable));
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::Responded)
            );
            finished.send(()).unwrap();
        },
    );

    assert_eq!(transport.get(""), Err(TransportError::Unavailable));
    assert_eq!(
        transport.network.socks_status(),
        Some(SocksStatus::ConnectFailed)
    );
    assert!(transport.take_unreachable_proxy().is_some());
}

#[test]
fn https_sends_the_hostname_to_socks_and_reports_tls_failure_as_connect_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut transport = HttpTransport::via_tor(
        &format!("https://{API_HOST}/api/"),
        endpoint(&listener),
        TIMEOUT,
    )
    .unwrap();
    serve(
        listener,
        |listener| {
            let mut stream = accept(listener);
            socks_handshake(&mut stream, 443);
            let mut header = [0; 5];
            stream.read_exact(&mut header).unwrap();
            assert_eq!(header[0], 22); // TLS handshake record
            let mut handshake = vec![0; u16::from_be_bytes([header[3], header[4]]) as usize];
            stream.read_exact(&mut handshake).unwrap();
            assert!(
                handshake
                    .windows(API_HOST.len())
                    .any(|part| part == API_HOST.as_bytes())
            );
            // Fatal TLS handshake_failure alert after accepting the SOCKS tunnel.
            stream.write_all(&[21, 3, 3, 0, 2, 2, 40]).unwrap();
        },
        || {
            assert_eq!(transport.get(""), Err(TransportError::Unavailable));
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::ConnectFailed)
            );
            assert_eq!(transport.take_unreachable_proxy(), None);
        },
    );
}

#[test]
fn socks_rejecting_target_also_reports_connect_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let transport = tor_transport(&listener);
    serve(
        listener,
        |listener| {
            let mut stream = accept(listener);
            read_socks_target(&mut stream, 80);
            // The proxy accepted the TCP connection, then reported host unreachable.
            stream.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        },
        || {
            let error = transport
                .network
                .runtime
                .block_on(async {
                    transport
                        .network
                        .client
                        .get(transport.base_url.clone())
                        .send()
                        .await
                })
                .unwrap_err();
            assert!(error.is_connect());
            assert!(!error.is_timeout());
            assert!(!proxy_tcp_failed(&error));
        },
    );
}

#[test]
fn electrum_connect_timeout_marks_socks_observation_unknown() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let network = HttpNetwork::new(
        HttpRoute::Tor(endpoint(&listener)),
        Duration::from_millis(150),
    )
    .unwrap();
    let transport = network
        .esplora(&format!("http://{API_HOST}:50001"))
        .unwrap();
    let (finished, wait) = mpsc::channel();
    serve(
        listener,
        move |listener| {
            let mut stream = accept(listener);
            let mut greeting = [0; 3];
            stream.read_exact(&mut greeting).unwrap();
            assert_eq!(greeting, [5, 1, 0]);
            wait.recv_timeout(TIMEOUT).unwrap();
        },
        || {
            assert_eq!(
                transport.connect_stream(&AtomicBool::new(false)).err(),
                Some(TransportError::Unavailable)
            );
            assert_eq!(network.socks_status(), Some(SocksStatus::Unknown));
            finished.send(()).unwrap();
        },
    );
}

#[test]
fn electrum_connect_cancellation_keeps_the_last_socks_observation() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let network = HttpNetwork::new(HttpRoute::Tor(endpoint(&listener)), TIMEOUT).unwrap();
    let transport = network
        .esplora(&format!("http://{API_HOST}:50001"))
        .unwrap();
    let cancelled = AtomicBool::new(false);
    let (stalled, waiting) = mpsc::channel();
    let (finished, wait) = mpsc::channel();
    serve(
        listener,
        move |listener| {
            let mut first = accept(listener);
            socks_handshake(&mut first, 50001);
            drop(first);
            let mut second = accept(listener);
            let mut greeting = [0; 3];
            second.read_exact(&mut greeting).unwrap();
            assert_eq!(greeting, [5, 1, 0]);
            stalled.send(()).unwrap();
            wait.recv_timeout(TIMEOUT).unwrap();
        },
        || {
            let first = transport.connect_stream(&AtomicBool::new(false)).unwrap();
            drop(first);
            assert_eq!(network.socks_status(), Some(SocksStatus::Responded));
            let outcome = thread::scope(|scope| {
                let attempt = scope.spawn(|| transport.connect_stream(&cancelled));
                waiting.recv_timeout(TIMEOUT).unwrap();
                cancelled.store(true, Ordering::Relaxed);
                attempt.join().unwrap()
            });
            assert_eq!(outcome.err(), Some(TransportError::Cancelled));
            assert_eq!(network.socks_status(), Some(SocksStatus::Responded));
            finished.send(()).unwrap();
        },
    );
}

#[test]
fn timeout_before_headers_can_be_ambiguous() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut transport = HttpNetwork::new(
        HttpRoute::Tor(endpoint(&listener)),
        Duration::from_millis(350),
    )
    .unwrap()
    .esplora(&format!("http://{API_HOST}/api"))
    .unwrap();
    let (finished, wait) = mpsc::channel();
    serve(
        listener,
        move |listener| {
            let mut stream = accept(listener);
            socks_handshake(&mut stream, 80);
            request_line(&stream);
            wait.recv_timeout(TIMEOUT).unwrap();
        },
        || {
            assert_eq!(transport.get(""), Err(TransportError::Unavailable));
            assert_eq!(transport.network.socks_status(), Some(SocksStatus::Unknown));
            assert_eq!(transport.take_unreachable_proxy(), None);
            finished.send(()).unwrap();
        },
    );
}

fn check_tor_http(listener: TcpListener, endpoint: TorSocksEndpoint) {
    assert_eq!(endpoint.socket_addr(), listener.local_addr().unwrap());
    let mut transport =
        HttpTransport::via_tor(&format!("http://{API_HOST}/api/"), endpoint, TIMEOUT).unwrap();
    serve(
        listener,
        |listener| {
            serve_esplora(listener, |stream| socks_handshake(stream, 80), false);
            let mut stream = accept(listener);
            socks_handshake(&mut stream, 80);
            assert_eq!(request_line(&stream), "GET /api/redirect HTTP/1.1");
            redirect(&mut stream);
        },
        || {
            run_esplora(&transport);
            assert_eq!(
                transport.get("redirect"),
                Err(TransportError::HttpStatus(302))
            );
        },
    );
    assert_eq!(
        transport.get("blocks/tip/hash"),
        Err(TransportError::Unavailable)
    );
}

fn run_esplora(transport: &HttpTransport) {
    let mut analysis =
        AnalysisStart::new("bc1zzyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygsjg4mh7")
            .unwrap()
            .load_cancellable(
                &mut Esplora::new(transport.clone()),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
    assert_eq!(analysis.cutoff().height, 100);
    assert!(analysis.can_trace());
    assert_eq!(analysis.graph().nodes().len(), 3);
    let mut inputs = EsploraInputSource::new(transport.clone(), analysis.cutoff());
    assert!(analysis.trace_layer_with_updates(0, &mut inputs, &AtomicBool::new(false), |_| {}));
    assert_eq!(analysis.graph().edges().count(), 1);
}

fn serve_esplora(listener: &TcpListener, prepare: impl Fn(&mut TcpStream), mut throttle_tip: bool) {
    let [coinbase, mut spending]: [Value; 2] = serde_json::from_str(include_str!(
        "../../../tests/fixtures/esplora/transactions.json"
    ))
    .unwrap();
    spending["vout"] = json!([coinbase["vout"][0]]);
    let block = coinbase["status"]["block_hash"].as_str().unwrap();
    let coinbase_id = coinbase["txid"].as_str().unwrap();
    let spending_id = spending["txid"].as_str().unwrap();
    let mut stats: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/esplora/script-stats.json"
    ))
    .unwrap();
    stats["chain_stats"] = json!({
        "tx_count": 2, "funded_txo_count": 3, "funded_txo_sum": 3000,
        "spent_txo_count": 1, "spent_txo_sum": 1000
    });
    let script = stats["scripthash"].as_str().unwrap();
    let mut responses = HashMap::from([
        ("/blocks/tip/hash".to_owned(), (1, block.to_owned())),
        (
            format!("/block/{block}"),
            (1, json!({"id": block, "height": 100}).to_string()),
        ),
        (format!("/scripthash/{script}"), (2, stats.to_string())),
        (
            format!("/scripthash/{script}/txs/chain"),
            (1, json!([spending, coinbase]).to_string()),
        ),
        (
            format!("/block/{block}/txids"),
            (2, json!([coinbase_id, spending_id]).to_string()),
        ),
        (
            format!("/block/{block}/txid/1"),
            (1, spending_id.to_owned()),
        ),
        (format!("/tx/{spending_id}"), (1, spending.to_string())),
        (format!("/tx/{coinbase_id}"), (1, coinbase.to_string())),
    ]);
    while !responses.is_empty() {
        let mut stream = accept(listener);
        prepare(&mut stream);
        let line = request_line(&stream);
        let path = line
            .strip_prefix("GET /api")
            .unwrap()
            .strip_suffix(" HTTP/1.1")
            .unwrap();
        if path == "/blocks/tip/hash" && std::mem::take(&mut throttle_tip) {
            throttle(&mut stream);
            continue;
        }
        let (remaining, body) = responses
            .get_mut(path)
            .unwrap_or_else(|| panic!("unexpected request: {path}"));
        reply(&mut stream, body);
        *remaining -= 1;
        if *remaining == 0 {
            responses.remove(path);
        }
    }
}

fn endpoint(listener: &TcpListener) -> TorSocksEndpoint {
    let address = listener.local_addr().unwrap();
    TorSocksEndpoint::new(address.ip(), address.port()).unwrap()
}

fn tor_transport(listener: &TcpListener) -> HttpTransport {
    HttpTransport::via_tor(
        &format!("http://{API_HOST}/api/"),
        endpoint(listener),
        TIMEOUT,
    )
    .unwrap()
}

fn serve(listener: TcpListener, handle: impl FnOnce(&TcpListener) + Send, run: impl FnOnce()) {
    listener.set_nonblocking(true).unwrap();
    thread::scope(|scope| {
        scope.spawn(move || handle(&listener));
        run();
    });
}

fn accept(listener: &TcpListener) -> TcpStream {
    let until = Instant::now() + TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_read_timeout(Some(TIMEOUT)).unwrap();
                stream.set_write_timeout(Some(TIMEOUT)).unwrap();
                return stream;
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < until => {
                thread::sleep(Duration::from_millis(1));
            }
            Err(error) => panic!("missing expected connection: {error}"),
        }
    }
}

fn socks_handshake(stream: &mut TcpStream, port: u16) {
    read_socks_target(stream, port);
    stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).unwrap();
}

fn read_socks_target(stream: &mut TcpStream, port: u16) {
    read_named_socks_target(stream, API_HOST, port);
}

fn request_line(mut stream: &TcpStream) -> String {
    // Avoid buffering bytes belonging to another request on a reused connection.
    let mut reader = BufReader::new(&mut stream);
    let mut first = String::new();
    assert!(reader.read_line(&mut first).unwrap() > 0);
    loop {
        let mut header = String::new();
        assert!(reader.read_line(&mut header).unwrap() > 0);
        if header == "\r\n" {
            return first.trim_end().to_owned();
        }
    }
}

fn reply_ok(stream: &mut TcpStream) {
    reply(stream, "ok");
}

fn reply(stream: &mut TcpStream, body: &str) {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

fn redirect(stream: &mut TcpStream) {
    stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://redirect-esplora.invalid/api/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
}

fn throttle(stream: &mut TcpStream) {
    stream
        .write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .unwrap();
}

#[test]
fn connect_failure_wins_over_http_response_in_either_batch_order() {
    for reject_first in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut transport = tor_transport(&listener);
        serve(
            listener,
            move |listener| {
                for reject in [reject_first, !reject_first] {
                    let mut stream = accept(listener);
                    read_socks_target(&mut stream, 80);
                    if reject {
                        stream.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
                    } else {
                        stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).unwrap();
                        request_line(&stream);
                        reply_ok(&mut stream);
                    }
                }
            },
            || {
                let mut results = Vec::new();
                let paths = ["tx/a", "tx/b"].map(str::to_owned);
                transport.get_many_cancellable(&paths, &AtomicBool::new(false), &mut |result| {
                    results.push(result);
                    true
                });
                assert!(results.contains(&Ok(b"ok".to_vec())));
                assert!(results.contains(&Err(TransportError::Unavailable)));
                assert_eq!(
                    transport.network.socks_status(),
                    Some(SocksStatus::ConnectFailed)
                );
                assert_eq!(transport.take_unreachable_proxy(), None);
            },
        );
    }
}

#[test]
fn a_retry_replaces_the_original_http_response_in_the_observation() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut transport = tor_transport(&listener);
    serve(
        listener,
        |listener| {
            let mut first = accept(listener);
            socks_handshake(&mut first, 80);
            request_line(&first);
            throttle(&mut first);
            let mut retry = accept(listener);
            read_socks_target(&mut retry, 80);
            retry.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        },
        || {
            assert_eq!(transport.get("tx/a"), Err(TransportError::Unavailable));
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::ConnectFailed)
            );
        },
    );
}

#[test]
fn cancelled_group_keeps_the_last_published_observation() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut transport = tor_transport(&listener);
    let network = transport.network.clone();
    let cancelled = &AtomicBool::new(false);
    serve(
        listener,
        |listener| {
            let mut stream = accept(listener);
            socks_handshake(&mut stream, 80);
            request_line(&stream);
            reply_ok(&mut stream);
            let mut stream = accept(listener);
            read_socks_target(&mut stream, 80);
            stream.write_all(&[5, 4, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
            let mut held = accept(listener);
            socks_handshake(&mut held, 80);
            request_line(&held);
            assert_eq!(network.socks_status(), Some(SocksStatus::Responded));
            cancelled.store(true, Ordering::Relaxed);
        },
        || {
            assert_eq!(transport.get("first"), Ok(b"ok".to_vec()));
            transport.get_many_cancellable(
                &["second".to_owned(), "third".to_owned()],
                cancelled,
                &mut |_| true,
            );
            assert_eq!(
                transport.network.socks_status(),
                Some(SocksStatus::Responded)
            );
        },
    );
}

#[test]
fn tor_check_uses_https_get_through_the_shared_socks_route() {
    const CA: &[u8] = include_bytes!("../../../tests/fixtures/tor-check/ca.pem");
    const CERT: &[u8] = include_bytes!("../../../tests/fixtures/tor-check/server.pem");
    const KEY: &[u8] = include_bytes!("../../../tests/fixtures/tor-check/server-key.pem");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socks = endpoint(&listener);
    let network = HttpNetwork::with_root_certificates(
        HttpRoute::Tor(socks),
        Duration::from_millis(800),
        [CertificateDer::from_pem_slice(CA).unwrap().to_vec()],
    )
    .unwrap();
    let transport = network
        .esplora(&format!("http://{API_HOST}/private-api-path"))
        .unwrap();
    let server = Arc::new(
        ServerConfig::builder_with_provider(
            Arc::new(rustls::crypto::aws_lc_rs::default_provider()),
        )
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(CERT).unwrap()],
            PrivateKeyDer::from_pem_slice(KEY).unwrap(),
        )
        .unwrap(),
    );
    let cases = [
        (
            "200 OK",
            r#"{"IsTor":true,"IP":"192.0.2.5"}"#,
            TorCheckOutcome::Recognized,
        ),
        (
            "200 OK",
            r#"{"IsTor":false}"#,
            TorCheckOutcome::NotRecognized,
        ),
        ("200 OK", r#"{"IsTor":"true"}"#, TorCheckOutcome::Failed),
        (
            "503 Service Unavailable",
            r#"{"IsTor":true}"#,
            TorCheckOutcome::Failed,
        ),
        ("302 Found", r#"{"IsTor":true}"#, TorCheckOutcome::Failed),
    ];
    let (timed_out, wait) = mpsc::channel();
    let observed = network.clone();
    serve(
        listener,
        move |listener| {
            for (status, body, _) in cases {
                let mut stream = accept(listener);
                read_named_socks_target(&mut stream, "check.torproject.org", 443);
                assert!(matches!(
                    observed.socks_status(),
                    Some(SocksStatus::Connecting | SocksStatus::Responded)
                ));
                stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).unwrap();
                let mut tls =
                    StreamOwned::new(ServerConnection::new(Arc::clone(&server)).unwrap(), stream);
                let mut request = BufReader::new(&mut tls);
                let mut line = String::new();
                request.read_line(&mut line).unwrap();
                assert_eq!(line, "GET /api/ip HTTP/1.1\r\n");
                let mut host_seen = false;
                loop {
                    line.clear();
                    assert_ne!(request.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    let header = line.to_ascii_lowercase();
                    if header.starts_with("host:") {
                        assert_eq!(header, "host: check.torproject.org\r\n");
                        host_seen = true;
                    }
                    assert!(!header.starts_with("authorization:"));
                    assert!(!header.starts_with("referer:"));
                    assert!(!header.starts_with("transfer-encoding:"));
                    assert!(
                        !header.starts_with("content-length:") || header == "content-length: 0\r\n"
                    );
                    assert!(!header.contains("private-api-path"));
                }
                assert!(host_seen);
                write!(tls, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nLocation: https://elsewhere.test/\r\n\r\n{body}", body.len()).unwrap();
                tls.flush().unwrap();
            }
            let mut stream = accept(listener);
            read_named_socks_target(&mut stream, "check.torproject.org", 443);
            stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).unwrap();
            wait.recv_timeout(TIMEOUT).unwrap();
        },
        || {
            for (_, _, outcome) in cases {
                assert_eq!(
                    network.check_tor(),
                    TorCheckReport {
                        outcome,
                        unreachable_proxy: None
                    }
                );
                assert_eq!(
                    transport.network.socks_status(),
                    Some(SocksStatus::Responded)
                );
            }
            assert_eq!(network.check_tor().outcome, TorCheckOutcome::Failed);
            assert_eq!(transport.network.socks_status(), Some(SocksStatus::Unknown));
            timed_out.send(()).unwrap();
        },
    );
    assert_eq!(
        network.check_tor(),
        TorCheckReport {
            outcome: TorCheckOutcome::Failed,
            unreachable_proxy: Some(socks),
        }
    );
    assert_eq!(network.socks_status(), Some(SocksStatus::ConnectFailed));
}
