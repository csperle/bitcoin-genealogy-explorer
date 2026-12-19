use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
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
                is_private_lan(address),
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
    if !is_private_lan(ip) {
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
        },
    );
}

#[test]
fn reqwest_distinguishes_connection_errors_and_response_headers_over_socks() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let transport = tor_transport(&listener);
    let url = transport.base_url.clone();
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
            transport.network.runtime.block_on(async {
                let response = transport
                    .network
                    .client
                    .get(url.clone())
                    .timeout(TIMEOUT)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::NOT_FOUND);
                response.bytes().await.unwrap();

                let response = transport
                    .network
                    .client
                    .get(url.clone())
                    .timeout(Duration::from_millis(250))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let error = response.bytes().await.unwrap_err();
                assert!(error.is_timeout());
                assert!(!error.is_connect());
            });
            finished.send(()).unwrap();
        },
    );

    let error = transport
        .network
        .runtime
        .block_on(async { transport.network.client.get(url).send().await })
        .unwrap_err();
    assert!(error.is_connect());
    assert!(!error.is_timeout());
    assert!(proxy_tcp_failed(&error));
}

#[test]
fn https_sends_the_hostname_to_socks_and_reports_tls_failure_as_connect_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let transport = HttpTransport::via_tor(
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
fn timeout_before_headers_can_be_ambiguous() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let transport = tor_transport(&listener);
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
            let error = transport
                .network
                .runtime
                .block_on(async {
                    transport
                        .network
                        .client
                        .get(transport.base_url.clone())
                        .timeout(Duration::from_millis(250))
                        .send()
                        .await
                })
                .unwrap_err();
            assert!(error.is_timeout());
            assert!(!error.is_connect());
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
    assert!(analysis.trace_layer(0, &mut inputs));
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
    let mut greeting = [0; 3];
    stream.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [5, 1, 0]);
    stream.write_all(&[5, 0]).unwrap();
    let mut header = [0; 5];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(header, [5, 1, 0, 3, API_HOST.len() as u8]);
    let mut target = vec![0; API_HOST.len() + 2];
    stream.read_exact(&mut target).unwrap();
    assert_eq!(&target[..API_HOST.len()], API_HOST.as_bytes());
    assert_eq!(&target[API_HOST.len()..], &port.to_be_bytes());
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
