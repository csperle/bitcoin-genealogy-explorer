use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use bitcoin::{
    Network,
    blockdata::constants::genesis_block,
    consensus::serialize,
    hashes::{Hash, sha256},
};
use bitcoin_genealogy_explorer::{
    AddressHistorySource, AnalysisHistorySource, HistoryError, HistoryIssue, HistoryStatus,
    SpendStatus,
    electrum::AutoProvider,
    esplora::{HttpNetwork, HttpRoute, HttpTransport, SocksStatus, TorSocksEndpoint},
};
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use serde_json::{Value, json};

#[path = "support/socks.rs"]
mod socks;

const CA: &[u8] = include_bytes!("fixtures/tor-check/ca.pem");
const CERT: &[u8] = include_bytes!("fixtures/tor-check/server.pem");
const KEY: &[u8] = include_bytes!("fixtures/tor-check/server-key.pem");
const TLS_HOST: &str = "check.torproject.org";
const TLS_PORT: u16 = 50002;

struct Electrs {
    address: String,
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Electrs {
    fn start(invalid_proof: bool) -> Self {
        Self::with_spend(invalid_proof, false)
    }

    fn with_spend(invalid_proof: bool, include_spend: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_requests = Arc::clone(&requests);
        let thread_stop = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            let block = genesis_block(Network::Bitcoin);
            let tx = &block.txdata[0];
            let txid = tx.compute_txid().to_string();
            let header = hex::encode(serialize(&block.header));
            let raw = hex::encode(serialize(tx));
            let mut spending = tx.clone();
            spending.input[0].previous_output = bitcoin::OutPoint::new(tx.compute_txid(), 0);
            let spending_id = spending.compute_txid().to_string();
            let spending_raw = hex::encode(serialize(&spending));
            let mut spending_header = block.header;
            spending_header.merkle_root = bitcoin::merkle_tree::calculate_root(
                [
                    tx.compute_txid().to_raw_hash(),
                    spending.compute_txid().to_raw_hash(),
                ]
                .into_iter(),
            )
            .unwrap()
            .into();
            let spending_hex = hex::encode(serialize(&spending_header));
            while !thread_stop.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("accept: {error}"),
                };
                stream
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            if thread_stop.load(Ordering::Relaxed) {
                                break;
                            }
                            continue;
                        }
                        Err(error) => panic!("read: {error}"),
                    }
                    let request: Value = serde_json::from_str(&line).unwrap();
                    thread_requests.lock().unwrap().push(request.clone());
                    let method = request["method"].as_str().unwrap();
                    let result = match method {
                        "server.version" => json!(["electrs", "1.4"]),
                        "server.features" => {
                            json!({"genesis_hash": block.block_hash().to_string(), "protocol_min": "1.4", "protocol_max": "1.4"})
                        }
                        "blockchain.headers.subscribe" => {
                            if include_spend {
                                json!({"height": 101, "hex": spending_hex})
                            } else {
                                json!({"height": 100, "hex": header})
                            }
                        }
                        "blockchain.block.header" => {
                            if include_spend && request["params"][0] == 101 {
                                json!(spending_hex)
                            } else {
                                json!(header)
                            }
                        }
                        "blockchain.scripthash.subscribe" => {
                            let mut status = format!("{txid}:100:");
                            if include_spend {
                                status.push_str(&format!("{spending_id}:101:"));
                            }
                            json!(sha256::Hash::hash(status.as_bytes()).to_string())
                        }
                        "blockchain.scripthash.get_history" => {
                            if include_spend {
                                json!([{"tx_hash":txid,"height":100},{"tx_hash":spending_id,"height":101}])
                            } else {
                                json!([{ "tx_hash": txid, "height": 100 }])
                            }
                        }
                        "blockchain.transaction.get" if request["params"][1] == json!(true) => {
                            json!({"hex": raw, "blockhash": block.block_hash().to_string(), "confirmations": if include_spend{2}else{1}})
                        }
                        "blockchain.transaction.get" => {
                            if include_spend && request["params"][0] == spending_id {
                                json!(spending_raw)
                            } else {
                                json!(raw)
                            }
                        }
                        "blockchain.transaction.get_merkle" => {
                            if request["params"][0] == spending_id {
                                json!({"block_height":101,"pos":1,"merkle":[txid]})
                            } else {
                                json!({"block_height": request["params"][1], "pos": 0, "merkle": if invalid_proof { vec!["11".repeat(32)] } else { vec![] }})
                            }
                        }
                        _ => panic!("unexpected method: {method}"),
                    };
                    let response = json!({"jsonrpc": "2.0", "id": request["id"], "result": result});
                    writeln!(stream, "{response}").unwrap();
                }
            }
        });
        Self {
            address,
            requests,
            stop,
            worker: Some(worker),
        }
    }

    fn provider(&self) -> AutoProvider {
        AutoProvider::new(
            HttpTransport::new(&format!("http://{}", self.address), Duration::from_secs(2))
                .unwrap(),
        )
    }
}

impl Drop for Electrs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.take().unwrap().join().unwrap();
    }
}

#[test]
fn electrum_history_verifies_proof_and_uses_reversed_script_hash() {
    let server = Electrs::start(false);
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    assert_eq!(cutoff.height, 100);
    let genesis = genesis_block(Network::Bitcoin);
    let script = &genesis.txdata[0].output[0].script_pubkey;
    let history = provider.history(script.as_bytes(), cutoff);
    assert_eq!(history.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(history.outputs.len(), 1);
    assert_eq!(
        history.outputs[0].metadata.history_spend_status,
        SpendStatus::Unspent
    );
    assert_eq!(history.outputs[0].block_height, 100);
    let mut digest = sha256::Hash::hash(script.as_bytes()).to_byte_array();
    digest.reverse();
    let requests = server.requests.lock().unwrap();
    let lookup = requests
        .iter()
        .find(|request| request["method"] == "blockchain.scripthash.get_history")
        .unwrap();
    assert_eq!(lookup["params"][0], hex::encode(digest));
}

#[test]
fn electrum_rejects_invalid_merkle_proof() {
    let server = Electrs::start(true);
    let mut provider = server.provider();
    let cutoff = provider.latest_cutoff(&AtomicBool::new(false)).unwrap();
    let genesis = genesis_block(Network::Bitcoin);
    let history = provider.history(genesis.txdata[0].output[0].script_pubkey.as_bytes(), cutoff);
    assert_ne!(history.status, HistoryStatus::CompleteAccordingToSource);
    assert!(history.starting_graph().is_none());
}

#[test]
fn electrum_respects_preexisting_cancellation() {
    let server = Electrs::start(false);
    let mut provider = server.provider();
    let result = provider.latest_cutoff(&AtomicBool::new(true));
    assert!(matches!(
        result,
        Err(bitcoin_genealogy_explorer::HistoryError::Interrupted(
            HistoryIssue::Cancelled
        ))
    ));
}

#[test]
fn electrum_spends_and_traces_at_the_selected_cutoff() {
    use bitcoin_genealogy_explorer::{ChainCutoff, TransactionIdentity};

    let server = Electrs::with_spend(false, true);
    let mut provider = server.provider();
    let latest = provider.latest_cutoff(&AtomicBool::new(false)).unwrap();
    assert_eq!(latest.height, 101);
    let genesis = genesis_block(Network::Bitcoin);
    let script = &genesis.txdata[0].output[0].script_pubkey;
    let older = ChainCutoff {
        height: 100,
        hash: hex::decode(genesis.block_hash().to_string())
            .unwrap()
            .try_into()
            .unwrap(),
    };
    let before = provider.history(script.as_bytes(), older);
    assert_eq!(before.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(before.outputs.len(), 1);
    assert_eq!(
        before.outputs[0].metadata.history_spend_status,
        SpendStatus::Unspent
    );
    let after = provider.history(script.as_bytes(), latest);
    assert_eq!(after.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(after.outputs.len(), 2);
    assert_eq!(
        after
            .outputs
            .iter()
            .find(|output| output.block_height == 100)
            .unwrap()
            .metadata
            .history_spend_status,
        SpendStatus::Spent
    );
    assert_eq!(
        after
            .outputs
            .iter()
            .find(|output| output.block_height == 101)
            .unwrap()
            .metadata
            .history_spend_status,
        SpendStatus::Unspent
    );

    let output = &after.outputs[1];
    let id = TransactionIdentity {
        occurrence: output.id.transaction,
        txid: output.txid,
        block_height: output.block_height,
    };
    let mut source = provider.input_source(latest).unwrap();
    let cancelled = AtomicBool::new(false);
    let inputs = source.inputs(id, &cancelled, &mut |_| {}).unwrap();
    assert_eq!(inputs.len(), 1);
    let parent = source
        .resolve(id, 0, inputs[0], &cancelled, &mut |_| {})
        .unwrap();
    assert_eq!(parent.id, after.outputs[0].id);
    assert!(parent.coinbase);
}

fn tls_server_config() -> ServerConfig {
    ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(CERT).unwrap()],
            PrivateKeyDer::from_pem_slice(KEY).unwrap(),
        )
        .unwrap()
}

struct TlsProbe {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<Value>>>,
    alerts: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

struct TlsProbeReport {
    requests: usize,
    alerts: Vec<String>,
}

impl TlsProbe {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let alerts = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_requests = Arc::clone(&requests);
        let thread_alerts = Arc::clone(&alerts);
        let thread_stop = Arc::clone(&stop);
        let config = Arc::new(tls_server_config());
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("accept: {error}"),
                };
                stream
                    .set_read_timeout(Some(Duration::from_millis(250)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_millis(250)))
                    .unwrap();
                if !complete_socks_handshake(&mut stream) {
                    continue;
                }
                let mut tls =
                    StreamOwned::new(ServerConnection::new(Arc::clone(&config)).unwrap(), stream);
                let mut reader = BufReader::new(&mut tls);
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(_) if !line.is_empty() => {
                        if let Ok(request) = serde_json::from_str::<Value>(&line) {
                            thread_requests.lock().unwrap().push(request);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        if let Some(alert) = received_alert(&error) {
                            thread_alerts.lock().unwrap().push(alert);
                        }
                    }
                }
            }
        });
        Self {
            address,
            requests,
            alerts,
            stop,
            worker: Some(worker),
        }
    }

    fn endpoint(&self) -> TorSocksEndpoint {
        TorSocksEndpoint::new(self.address.ip(), self.address.port()).unwrap()
    }

    fn finish(mut self) -> TlsProbeReport {
        self.stop();
        TlsProbeReport {
            requests: self.requests.lock().unwrap().len(),
            alerts: self.alerts.lock().unwrap().clone(),
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

impl Drop for TlsProbe {
    fn drop(&mut self) {
        self.stop();
    }
}

fn received_alert(error: &std::io::Error) -> Option<String> {
    if let Some(cause) = error.get_ref() {
        if let Some(rustls::Error::AlertReceived(description)) =
            cause.downcast_ref::<rustls::Error>()
        {
            return Some(format!("{description:?}"));
        }
        let mut source = cause.source();
        while let Some(cause) = source {
            if let Some(rustls::Error::AlertReceived(description)) =
                cause.downcast_ref::<rustls::Error>()
            {
                return Some(format!("{description:?}"));
            }
            source = cause.source();
        }
    }
    None
}

fn complete_socks_handshake(stream: &mut TcpStream) -> bool {
    let mut greeting = [0; 3];
    if stream.read_exact(&mut greeting).is_err() || greeting != [5, 1, 0] {
        return false;
    }
    if stream.write_all(&[5, 0]).is_err() {
        return false;
    }
    let mut header = [0; 5];
    if stream.read_exact(&mut header).is_err() || header[..4] != [5, 1, 0, 3] {
        return false;
    }
    let mut target = vec![0; usize::from(header[4]) + 2];
    if stream.read_exact(&mut target).is_err() {
        return false;
    }
    stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).is_ok()
}

#[test]
fn electrum_tls_reaches_the_server_with_a_trusted_root() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let socks = TorSocksEndpoint::new(address.ip(), address.port()).unwrap();
    let network = HttpNetwork::with_root_certificates(
        HttpRoute::Tor(socks),
        Duration::from_secs(3),
        [CertificateDer::from_pem_slice(CA).unwrap().to_vec()],
    )
    .unwrap();
    let transport = network
        .esplora(&format!("https://{TLS_HOST}:{TLS_PORT}"))
        .unwrap();
    let mut provider = AutoProvider::new(transport);
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        socks::read_named_socks_target(&mut stream, TLS_HOST, TLS_PORT);
        stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        let mut tls = StreamOwned::new(
            ServerConnection::new(Arc::new(tls_server_config())).unwrap(),
            stream,
        );
        let mut reader = BufReader::new(&mut tls);
        let block = genesis_block(Network::Bitcoin);
        let header = hex::encode(serialize(&block.header));
        let mut methods = Vec::new();
        for _ in 0..3 {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            let request: Value = serde_json::from_str(&line).unwrap();
            let method = request["method"].as_str().unwrap();
            methods.push(method.to_owned());
            let result = match method {
                "server.version" => json!(["electrs", "1.4"]),
                "server.features" => {
                    json!({"genesis_hash": block.block_hash().to_string()})
                }
                "blockchain.headers.subscribe" => json!({"height": 100, "hex": header}),
                method => panic!("unexpected method: {method}"),
            };
            let response = json!({"jsonrpc": "2.0", "id": request["id"], "result": result});
            writeln!(reader.get_mut(), "{response}").unwrap();
            reader.get_mut().flush().unwrap();
        }
        assert_eq!(
            methods,
            [
                "server.version",
                "server.features",
                "blockchain.headers.subscribe"
            ]
        );
    });
    let cutoff = provider.latest_cutoff(&AtomicBool::new(false)).unwrap();
    assert_eq!(cutoff.height, 100);
    assert_eq!(network.socks_status(), Some(SocksStatus::Responded));
    worker.join().unwrap();
}

#[test]
fn electrum_tls_rejects_a_wrong_server_name() {
    let server = TlsProbe::start();
    let network = HttpNetwork::with_root_certificates(
        HttpRoute::Tor(server.endpoint()),
        Duration::from_secs(2),
        [CertificateDer::from_pem_slice(CA).unwrap().to_vec()],
    )
    .unwrap();
    let transport = network.esplora("https://wrong-host.example:50002").unwrap();
    let mut provider = AutoProvider::new(transport);
    assert_eq!(
        provider.latest_cutoff(&AtomicBool::new(false)),
        Err(HistoryError::Interrupted(HistoryIssue::Unavailable))
    );
    let report = server.finish();
    assert_eq!(report.requests, 0);
    assert!(
        report.alerts.iter().any(|alert| alert == "BadCertificate"),
        "expected a TLS bad-certificate alert, got {:?}",
        report.alerts
    );
}

#[test]
fn electrum_tls_rejects_an_untrusted_certificate() {
    let server = TlsProbe::start();
    let network =
        HttpNetwork::new(HttpRoute::Tor(server.endpoint()), Duration::from_secs(2)).unwrap();
    let transport = network
        .esplora(&format!("https://{TLS_HOST}:{TLS_PORT}"))
        .unwrap();
    let mut provider = AutoProvider::new(transport);
    assert_eq!(
        provider.latest_cutoff(&AtomicBool::new(false)),
        Err(HistoryError::Interrupted(HistoryIssue::Unavailable))
    );
    let report = server.finish();
    assert_eq!(report.requests, 0);
    assert!(
        report.alerts.iter().any(|alert| alert == "UnknownCA"),
        "expected a TLS unknown-CA alert, got {:?}",
        report.alerts
    );
}

#[test]
fn cancellation_after_a_proven_spend_keeps_only_the_positive_evidence() {
    let server = Electrs::with_spend(false, true);
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    let genesis = genesis_block(Network::Bitcoin);
    let script = &genesis.txdata[0].output[0].script_pubkey;
    let history =
        provider.history_cancellable(script.as_bytes(), cutoff, &cancelled, &mut |progress| {
            if progress.starting_outputs == 2 {
                cancelled.store(true, Ordering::Relaxed)
            }
        });
    assert_eq!(
        history.status,
        HistoryStatus::Interrupted(HistoryIssue::Cancelled)
    );
    assert_eq!(
        history.outputs[0].metadata.history_spend_status,
        SpendStatus::Spent
    );
    assert_eq!(
        history.outputs[1].metadata.history_spend_status,
        SpendStatus::Unknown
    );
}
