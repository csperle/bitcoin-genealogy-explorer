use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use bitcoin_genealogy_explorer::{
    AnalysisHistorySource, HistoryError, HistoryIssue,
    electrum::AutoProvider,
    esplora::{HttpTransport, TorSocksEndpoint},
};
use serde_json::{Value, json};

#[path = "support/socks.rs"]
mod socks;

const TIMEOUT: Duration = Duration::from_secs(3);

fn probe(stream: &TcpStream) -> Value {
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[test]
fn detects_esplora_and_remembers_the_base_path() {
    for prefix in ["", "/api"] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let mut provider = AutoProvider::new(HttpTransport::new(&url, TIMEOUT).unwrap());
        let hash = "12".repeat(32);
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            assert_eq!(probe(&stream)["method"], "server.version");
            stream
                .write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n")
                .unwrap();
            drop(stream);
            let reply = |path: &str, status: &str, body: &str| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert_eq!(line, format!("GET {path} HTTP/1.1\r\n"));
                while line != "\r\n" {
                    line.clear();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                }
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            };
            if !prefix.is_empty() {
                reply("/blocks/tip/hash", "404 Not Found", "")
            }
            for _ in 0..2 {
                reply(&format!("{prefix}/blocks/tip/hash"), "200 OK", &hash);
                reply(
                    &format!("{prefix}/block/{hash}"),
                    "200 OK",
                    &json!({"height":321,"id":hash}).to_string(),
                );
            }
        });
        for _ in 0..2 {
            assert_eq!(
                provider
                    .latest_cutoff(&AtomicBool::new(false))
                    .unwrap()
                    .height,
                321
            );
        }
        worker.join().unwrap();
    }
}

#[test]
fn tor_probe_uses_remote_dns_and_rejects_the_wrong_chain_before_history() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let socks = TorSocksEndpoint::new(addr.ip(), addr.port()).unwrap();
    let mut provider = AutoProvider::new(
        HttpTransport::via_tor("http://electrum.example:50001", socks, TIMEOUT).unwrap(),
    );
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        socks::read_named_socks_target(&mut stream, "electrum.example", 50001);
        stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        for (method, result) in [
            ("server.version", json!(["electrs", "1.4"])),
            ("server.features", json!({"genesis_hash":"wrong"})),
        ] {
            let request = probe(&stream);
            assert_eq!(request["method"], method);
            writeln!(stream, "{}", json!({"result":result,"id":request["id"]})).unwrap();
        }
    });
    assert_eq!(
        provider.latest_cutoff(&AtomicBool::new(false)),
        Err(HistoryError::Unverifiable(
            HistoryIssue::InconsistentHistory
        ))
    );
    worker.join().unwrap();
}

#[test]
fn cancelling_during_negotiation_closes_the_stream_without_an_http_retry() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut provider = AutoProvider::new(HttpTransport::new(&url, TIMEOUT).unwrap());
    let cancelled = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let (stream, _) = listener.accept().unwrap();
            assert_eq!(probe(&stream)["method"], "server.version");
            cancelled.store(true, Ordering::Relaxed);
            assert_eq!(
                BufReader::new(stream)
                    .read_line(&mut String::new())
                    .unwrap(),
                0
            );
        });
        assert_eq!(
            provider.latest_cutoff(&cancelled),
            Err(HistoryError::Interrupted(HistoryIssue::Cancelled))
        );
    });
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
}

#[test]
fn empty_history_requires_a_matching_subscription_status() {
    use bitcoin::{Network, blockdata::constants::genesis_block, consensus::serialize};
    use bitcoin_genealogy_explorer::{AddressHistorySource, HistoryStatus};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut provider = AutoProvider::new(HttpTransport::new(&url, TIMEOUT).unwrap());
    let worker = thread::spawn(move || {
        let block = genesis_block(Network::Bitcoin);
        let header = hex::encode(serialize(&block.header));
        for i in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            loop {
                let request = probe(&stream);
                let method = request["method"].as_str().unwrap();
                let result = match method {
                    "server.version" => json!(["electrs", "1.4"]),
                    "server.features" => json!({"genesis_hash":block.block_hash().to_string()}),
                    "blockchain.headers.subscribe" => json!({"height":100,"hex":header}),
                    "blockchain.scripthash.subscribe" if i == 1 => Value::Null,
                    "blockchain.scripthash.subscribe" => json!("11".repeat(32)),
                    "blockchain.scripthash.get_history" => json!([]),
                    "blockchain.block.header" => json!(header),
                    _ => panic!("Unexpected method {method}"),
                };
                writeln!(stream, "{}", json!({"result":result,"id":request["id"]})).unwrap();
                if matches!(
                    method,
                    "blockchain.headers.subscribe" | "blockchain.block.header"
                ) || (i == 2 && method == "blockchain.scripthash.get_history")
                {
                    break;
                }
            }
        }
    });
    let cutoff = provider.latest_cutoff(&AtomicBool::new(false)).unwrap();
    assert_eq!(
        provider.history(&[0x51], cutoff).status,
        HistoryStatus::CompleteAccordingToSource
    );
    assert_eq!(
        provider.history(&[0x51], cutoff).status,
        HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch)
    );
    worker.join().unwrap();
}

#[test]
fn tor_target_rejection_after_detection_replaces_success_without_blaming_the_proxy() {
    use bitcoin::{Network, blockdata::constants::genesis_block, consensus::serialize};
    use bitcoin_genealogy_explorer::esplora::{HttpNetwork, HttpRoute, SocksStatus};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let socks = TorSocksEndpoint::new(addr.ip(), addr.port()).unwrap();
    let network = HttpNetwork::new(HttpRoute::Tor(socks), TIMEOUT).unwrap();
    let transport = network.esplora("http://electrum.example:50001").unwrap();
    let mut provider = AutoProvider::new(transport.clone());
    let worker = thread::spawn(move || {
        let block = genesis_block(Network::Bitcoin);
        let (mut stream, _) = listener.accept().unwrap();
        socks::read_named_socks_target(&mut stream, "electrum.example", 50001);
        stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        for result in [
            json!(["electrs", "1.4"]),
            json!({"genesis_hash":block.block_hash().to_string()}),
            json!({"height":1,"hex":hex::encode(serialize(&block.header))}),
        ] {
            let request = probe(&stream);
            writeln!(stream, "{}", json!({"result":result,"id":request["id"]})).unwrap();
        }
        let (mut stream, _) = listener.accept().unwrap();
        socks::read_named_socks_target(&mut stream, "electrum.example", 50001);
        stream.write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
    });
    let cancelled = AtomicBool::new(false);
    provider.latest_cutoff(&cancelled).unwrap();
    assert_eq!(network.socks_status(), Some(SocksStatus::Responded));
    assert_eq!(
        provider.latest_cutoff(&cancelled),
        Err(HistoryError::Interrupted(HistoryIssue::Unavailable))
    );
    assert_eq!(network.socks_status(), Some(SocksStatus::ConnectFailed));
    assert_eq!(transport.take_unreachable_proxy(), None);
    worker.join().unwrap();
}
