use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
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
    esplora::{HttpNetwork, HttpRoute, HttpTransport, SocksStatus, TorSocksEndpoint},
    provider::AutoProvider,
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
        Self::build(invalid_proof, include_spend, false)
    }

    fn with_wrong_id_response() -> Self {
        Self::build(false, true, true)
    }

    fn build(invalid_proof: bool, include_spend: bool, wrong_id_once: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_requests = Arc::clone(&requests);
        let thread_stop = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            let mut wrong_id_pending = wrong_id_once;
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
                    let message: Value = serde_json::from_str(&line).unwrap();
                    let requests = message
                        .as_array()
                        .map_or_else(|| std::slice::from_ref(&message), Vec::as_slice);
                    let mut responses = Vec::new();
                    for request in requests {
                        thread_requests.lock().unwrap().push(request.clone());
                        let method = request["method"].as_str().unwrap();
                        if wrong_id_pending
                            && method == "blockchain.transaction.get"
                            && request["params"][1] == json!(false)
                        {
                            wrong_id_pending = false;
                            let wrong = json!({
                                "jsonrpc": "2.0",
                                "id": request["id"].as_u64().unwrap() + 1000,
                                "result": raw.clone(),
                            });
                            writeln!(stream, "{wrong}").unwrap();
                        }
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
                        let response =
                            json!({"jsonrpc": "2.0", "id": request["id"], "result": result});
                        responses.push(response);
                    }
                    if message.is_array() {
                        responses.reverse();
                        writeln!(stream, "{}", json!(responses)).unwrap();
                    } else {
                        writeln!(stream, "{}", responses[0]).unwrap();
                    }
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

struct RpcServer {
    address: String,
    connections: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl RpcServer {
    fn start(
        mut handler: impl FnMut(usize, &mut BufReader<TcpStream>, &AtomicBool) + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let connections = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_connections = Arc::clone(&connections);
        let thread_stop = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                let (stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("accept: {error}"),
                };
                let index = thread_connections.fetch_add(1, Ordering::Relaxed);
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_millis(1000)))
                    .unwrap();
                let mut reader = BufReader::new(stream);
                handler(index, &mut reader, &thread_stop);
            }
            while listener.accept().is_ok() {
                thread_connections.fetch_add(1, Ordering::Relaxed);
            }
        });
        Self {
            address,
            connections,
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

    fn finish(mut self) -> usize {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
        self.connections.load(Ordering::Relaxed)
    }
}

impl Drop for RpcServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn next_request(reader: &mut BufReader<TcpStream>, stop: &AtomicBool) -> Option<Value> {
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => return None,
            Ok(_) => return Some(serde_json::from_str(&line).unwrap()),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if stop.load(Ordering::Relaxed) {
                    return None;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => panic!("read: {error}"),
        }
    }
}

fn reply(reader: &mut BufReader<TcpStream>, request: &Value, result: Value) {
    let response = json!({"jsonrpc": "2.0", "id": request["id"], "result": result});
    let stream = reader.get_mut();
    writeln!(stream, "{response}").unwrap();
    stream.flush().unwrap();
}

fn reply_error(reader: &mut BufReader<TcpStream>, request: &Value) {
    let response = json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "error": {"code": -1, "message": "failed"}
    });
    let stream = reader.get_mut();
    writeln!(stream, "{response}").unwrap();
    stream.flush().unwrap();
}

fn record_method(methods: &Arc<Mutex<Vec<String>>>, request: &Value) -> String {
    let method = request["method"].as_str().unwrap().to_owned();
    methods.lock().unwrap().push(method.clone());
    method
}

#[test]
fn electrum_reconnects_once_when_a_used_connection_closes() {
    let block = genesis_block(Network::Bitcoin);
    let header = hex::encode(serialize(&block.header));
    let genesis_hash = block.block_hash().to_string();
    let methods = Arc::new(Mutex::new(Vec::new()));
    let thread_methods = Arc::clone(&methods);
    let server = RpcServer::start(move |index, reader, stop| {
        let requests = match index {
            0 => 3,
            1 => 3,
            2 => 5,
            _ => panic!("unexpected connection {index}"),
        };
        for _ in 0..requests {
            let Some(request) = next_request(reader, stop) else {
                return;
            };
            match record_method(&thread_methods, &request).as_str() {
                "server.version" => reply(reader, &request, json!(["electrs", "1.4"])),
                "server.features" => reply(reader, &request, json!({"genesis_hash": genesis_hash})),
                "blockchain.headers.subscribe" if index == 0 => {
                    reply(reader, &request, json!({"height": 100, "hex": header}))
                }
                "blockchain.scripthash.subscribe" if index == 1 => {
                    // Only the second connection's status matches the returned history.
                    reply(reader, &request, json!("00".repeat(32)))
                }
                "blockchain.scripthash.subscribe" if index == 2 => {
                    reply(reader, &request, Value::Null)
                }
                "blockchain.scripthash.get_history" if index == 2 => {
                    reply(reader, &request, json!([]))
                }
                "blockchain.block.header" if index == 2 => reply(reader, &request, json!(header)),
                method => panic!("unexpected method on connection {index}: {method}"),
            }
        }
    });
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    assert_eq!(cutoff.height, 100);
    let history = provider.history(&[0x51], cutoff);
    assert_eq!(history.status, HistoryStatus::CompleteAccordingToSource);
    assert_eq!(server.finish(), 3);
    assert_eq!(
        *methods.lock().unwrap(),
        vec![
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.headers.subscribe".to_owned(),
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.scripthash.subscribe".to_owned(),
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.scripthash.subscribe".to_owned(),
            "blockchain.scripthash.get_history".to_owned(),
            "blockchain.block.header".to_owned(),
        ]
    );
}

#[test]
fn electrum_cancellation_on_a_reused_connection_does_not_reconnect() {
    let block = genesis_block(Network::Bitcoin);
    let header = hex::encode(serialize(&block.header));
    let genesis_hash = block.block_hash().to_string();
    let (seen_tx, seen_rx) = mpsc::channel();
    let methods = Arc::new(Mutex::new(Vec::new()));
    let thread_methods = Arc::clone(&methods);
    let server = RpcServer::start(move |index, reader, stop| {
        let requests = match index {
            0 => 3,
            1 => 4,
            _ => panic!("unexpected connection {index}"),
        };
        for _ in 0..requests {
            let Some(request) = next_request(reader, stop) else {
                return;
            };
            match record_method(&thread_methods, &request).as_str() {
                "server.version" => reply(reader, &request, json!(["electrs", "1.4"])),
                "server.features" => reply(reader, &request, json!({"genesis_hash": genesis_hash})),
                "blockchain.headers.subscribe" if index == 0 => {
                    reply(reader, &request, json!({"height": 100, "hex": header}))
                }
                "blockchain.scripthash.subscribe" if index == 1 => {
                    reply(reader, &request, Value::Null)
                }
                "blockchain.scripthash.get_history" if index == 1 => {
                    seen_tx.send(()).unwrap();
                    while !stop.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(5));
                    }
                    return;
                }
                method => panic!("unexpected method on connection {index}: {method}"),
            }
        }
    });
    let mut provider = server.provider();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cutoff = provider.latest_cutoff(cancelled.as_ref()).unwrap();
    let cancel_flag = Arc::clone(&cancelled);
    let canceller = thread::spawn(move || {
        seen_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        cancel_flag.store(true, Ordering::Relaxed);
    });
    let history = provider.history_cancellable(&[0x51], cutoff, cancelled.as_ref(), &mut |_| {});
    assert_eq!(
        history.status,
        HistoryStatus::Interrupted(HistoryIssue::Cancelled)
    );
    canceller.join().unwrap();
    assert_eq!(server.finish(), 2);
    assert_eq!(
        *methods.lock().unwrap(),
        vec![
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.headers.subscribe".to_owned(),
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.scripthash.subscribe".to_owned(),
            "blockchain.scripthash.get_history".to_owned(),
        ]
    );
}

#[test]
fn electrum_cancellation_during_reconnect_does_not_retry_again() {
    let block = genesis_block(Network::Bitcoin);
    let header = hex::encode(serialize(&block.header));
    let genesis_hash = block.block_hash().to_string();
    let (seen_tx, seen_rx) = mpsc::channel();
    let methods = Arc::new(Mutex::new(Vec::new()));
    let thread_methods = Arc::clone(&methods);
    let server = RpcServer::start(move |index, reader, stop| {
        let requests = match index {
            0 => 3,
            1 => 3,
            2 => 4,
            _ => panic!("unexpected connection {index}"),
        };
        for _ in 0..requests {
            let Some(request) = next_request(reader, stop) else {
                return;
            };
            match record_method(&thread_methods, &request).as_str() {
                "server.version" => reply(reader, &request, json!(["electrs", "1.4"])),
                "server.features" => reply(reader, &request, json!({"genesis_hash": genesis_hash})),
                "blockchain.headers.subscribe" if index == 0 => {
                    reply(reader, &request, json!({"height": 100, "hex": header}))
                }
                "blockchain.scripthash.subscribe" if index != 0 => {
                    reply(reader, &request, Value::Null)
                }
                "blockchain.scripthash.get_history" if index == 2 => {
                    seen_tx.send(()).unwrap();
                    while !stop.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(5));
                    }
                    return;
                }
                method => panic!("unexpected method on connection {index}: {method}"),
            }
        }
    });
    let mut provider = server.provider();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cutoff = provider.latest_cutoff(cancelled.as_ref()).unwrap();
    let cancel_flag = Arc::clone(&cancelled);
    let canceller = thread::spawn(move || {
        seen_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        cancel_flag.store(true, Ordering::Relaxed);
    });
    let history = provider.history_cancellable(&[0x51], cutoff, cancelled.as_ref(), &mut |_| {});
    assert_eq!(
        history.status,
        HistoryStatus::Interrupted(HistoryIssue::Cancelled)
    );
    canceller.join().unwrap();
    assert_eq!(server.finish(), 3);
    assert_eq!(
        *methods.lock().unwrap(),
        vec![
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.headers.subscribe".to_owned(),
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.scripthash.subscribe".to_owned(),
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.scripthash.subscribe".to_owned(),
            "blockchain.scripthash.get_history".to_owned(),
        ]
    );
}

#[test]
fn electrum_json_rpc_error_does_not_trigger_a_reconnect() {
    let block = genesis_block(Network::Bitcoin);
    let header = hex::encode(serialize(&block.header));
    let genesis_hash = block.block_hash().to_string();
    let methods = Arc::new(Mutex::new(Vec::new()));
    let thread_methods = Arc::clone(&methods);
    let server = RpcServer::start(move |index, reader, stop| {
        let requests = match index {
            0 => 3,
            1 => 4,
            _ => panic!("unexpected connection {index}"),
        };
        for _ in 0..requests {
            let Some(request) = next_request(reader, stop) else {
                return;
            };
            match record_method(&thread_methods, &request).as_str() {
                "server.version" => reply(reader, &request, json!(["electrs", "1.4"])),
                "server.features" => reply(reader, &request, json!({"genesis_hash": genesis_hash})),
                "blockchain.headers.subscribe" if index == 0 => {
                    reply(reader, &request, json!({"height": 100, "hex": header}))
                }
                "blockchain.scripthash.subscribe" if index == 1 => {
                    reply(reader, &request, Value::Null)
                }
                "blockchain.scripthash.get_history" if index == 1 => {
                    reply_error(reader, &request);
                }
                method => panic!("unexpected method on connection {index}: {method}"),
            }
        }
    });
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    let history = provider.history(&[0x51], cutoff);
    assert_eq!(
        history.status,
        HistoryStatus::Interrupted(HistoryIssue::Unavailable)
    );
    assert_eq!(server.finish(), 2);
    assert_eq!(
        *methods.lock().unwrap(),
        vec![
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.headers.subscribe".to_owned(),
            "server.version".to_owned(),
            "server.features".to_owned(),
            "blockchain.scripthash.subscribe".to_owned(),
            "blockchain.scripthash.get_history".to_owned(),
        ]
    );
}

#[test]
fn electrum_protocol_error_discards_the_connection_for_the_next_request() {
    use bitcoin_genealogy_explorer::{
        HistoricalTransaction, OpenReason, OutPoint, TransactionIdentity,
    };

    let block = genesis_block(Network::Bitcoin);
    let server = Electrs::with_wrong_id_response();
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    assert_eq!(cutoff.height, 101);
    let mut source = provider.input_source(cutoff).unwrap();
    let genesis_tx = &block.txdata[0];
    let mut spending = genesis_tx.clone();
    spending.input[0].previous_output = bitcoin::OutPoint::new(genesis_tx.compute_txid(), 0);
    let id = TransactionIdentity {
        occurrence: HistoricalTransaction {
            block_hash: cutoff.hash,
            position: 1,
        },
        txid: hex::decode(spending.compute_txid().to_string())
            .unwrap()
            .try_into()
            .unwrap(),
        block_height: 101,
    };
    assert_eq!(
        source.inputs(id, &cancelled, &mut |_| {}),
        Err(OpenReason::Inconsistent)
    );
    let inputs = source.inputs(id, &cancelled, &mut |_| {}).unwrap();
    assert_eq!(
        inputs,
        vec![OutPoint {
            txid: hex::decode(genesis_tx.compute_txid().to_string())
                .unwrap()
                .try_into()
                .unwrap(),
            index: 0,
        }]
    );
}

struct AncestryFixture {
    genesis_txid: String,
    genesis_raw: String,
    genesis_header: bitcoin::block::Header,
    genesis_header_hex: String,
    spending_txid: String,
    spending_raw: String,
    spending_header_hex: String,
}

impl AncestryFixture {
    fn new() -> Self {
        let block = genesis_block(Network::Bitcoin);
        let genesis_tx = block.txdata[0].clone();
        let genesis_txid = genesis_tx.compute_txid().to_string();
        let genesis_raw = hex::encode(serialize(&genesis_tx));
        let genesis_header = block.header;
        let genesis_header_hex = hex::encode(serialize(&genesis_header));
        let mut spending = genesis_tx.clone();
        spending.input[0].previous_output = bitcoin::OutPoint::new(genesis_tx.compute_txid(), 0);
        let spending_txid = spending.compute_txid().to_string();
        let spending_raw = hex::encode(serialize(&spending));
        let mut spending_header = block.header;
        spending_header.merkle_root = bitcoin::merkle_tree::calculate_root(
            [
                genesis_tx.compute_txid().to_raw_hash(),
                spending.compute_txid().to_raw_hash(),
            ]
            .into_iter(),
        )
        .unwrap()
        .into();
        let spending_header_hex = hex::encode(serialize(&spending_header));
        Self {
            genesis_txid,
            genesis_raw,
            genesis_header,
            genesis_header_hex,
            spending_txid,
            spending_raw,
            spending_header_hex,
        }
    }

    fn genesis_hash(&self) -> String {
        self.genesis_header.block_hash().to_string()
    }

    fn spending_identity(
        &self,
        cutoff: bitcoin_genealogy_explorer::ChainCutoff,
    ) -> bitcoin_genealogy_explorer::TransactionIdentity {
        use bitcoin_genealogy_explorer::{HistoricalTransaction, TransactionIdentity};

        TransactionIdentity {
            occurrence: HistoricalTransaction {
                block_hash: cutoff.hash,
                position: 1,
            },
            txid: hex::decode(&self.spending_txid)
                .unwrap()
                .try_into()
                .unwrap(),
            block_height: 101,
        }
    }

    fn respond(&self, request: &Value, confirmations: u32) -> Value {
        match request["method"].as_str().unwrap() {
            "server.version" => json!(["electrs", "1.4"]),
            "server.features" => json!({"genesis_hash": self.genesis_hash()}),
            "blockchain.headers.subscribe" => {
                json!({"height": 101, "hex": self.spending_header_hex})
            }
            "blockchain.transaction.get" if request["params"][1] == json!(true) => {
                json!({
                    "hex": self.genesis_raw,
                    "blockhash": self.genesis_hash(),
                    "confirmations": confirmations,
                })
            }
            "blockchain.transaction.get" => {
                if request["params"][0] == self.spending_txid {
                    json!(self.spending_raw)
                } else {
                    panic!("unexpected transaction: {}", request["params"][0])
                }
            }
            "blockchain.block.header" => match request["params"][0].as_u64() {
                Some(100) => json!(self.genesis_header_hex),
                Some(101) => json!(self.spending_header_hex),
                height => panic!("unexpected header height: {height:?}"),
            },
            "blockchain.transaction.get_merkle" => {
                if request["params"][0] == self.spending_txid {
                    json!({"block_height": 101, "pos": 1, "merkle": [self.genesis_txid]})
                } else if request["params"][0] == self.genesis_txid {
                    json!({"block_height": 100, "pos": 0, "merkle": []})
                } else {
                    panic!("unexpected proof: {}", request["params"][0])
                }
            }
            method => panic!("unexpected method: {method}"),
        }
    }
}

#[test]
fn electrum_input_resolution_reuses_cached_output_without_requests_or_phases() {
    use bitcoin_genealogy_explorer::{FetchPhase, OutPoint};

    let server = Electrs::with_spend(false, true);
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    let block = genesis_block(Network::Bitcoin);
    let genesis_tx = &block.txdata[0];
    let mut spending = genesis_tx.clone();
    spending.input[0].previous_output = bitcoin::OutPoint::new(genesis_tx.compute_txid(), 0);
    let id = bitcoin_genealogy_explorer::TransactionIdentity {
        occurrence: bitcoin_genealogy_explorer::HistoricalTransaction {
            block_hash: cutoff.hash,
            position: 1,
        },
        txid: hex::decode(spending.compute_txid().to_string())
            .unwrap()
            .try_into()
            .unwrap(),
        block_height: 101,
    };
    let mut source = provider.input_source(cutoff).unwrap();
    let inputs = source.inputs(id, &cancelled, &mut |_| {}).unwrap();
    assert_eq!(
        inputs,
        vec![OutPoint {
            txid: hex::decode(genesis_tx.compute_txid().to_string())
                .unwrap()
                .try_into()
                .unwrap(),
            index: 0,
        }]
    );

    let mut phases = Vec::new();
    let output = source
        .resolve(id, 0, inputs[0], &cancelled, &mut |phase| {
            phases.push(phase)
        })
        .unwrap();
    assert_eq!(
        phases,
        vec![
            FetchPhase::PredecessorTransaction,
            FetchPhase::PredecessorBlockPosition,
        ]
    );
    let after_first = server.requests.lock().unwrap().len();

    let mut cached_phases = Vec::new();
    let cached = source
        .resolve(id, 0, inputs[0], &cancelled, &mut |phase| {
            cached_phases.push(phase)
        })
        .unwrap();
    assert_eq!(cached, output);
    assert!(cached_phases.is_empty());
    assert_eq!(server.requests.lock().unwrap().len(), after_first);
}

#[test]
fn electrum_predecessor_height_recovers_from_tip_and_confirmation_drift() {
    let fixture = Arc::new(AncestryFixture::new());
    let verbose_calls = Arc::new(AtomicUsize::new(0));
    let thread_fixture = Arc::clone(&fixture);
    let thread_verbose_calls = Arc::clone(&verbose_calls);
    let server = RpcServer::start(move |_index, reader, stop| {
        while let Some(request) = next_request(reader, stop) {
            let confirmations = if request["method"] == "blockchain.transaction.get"
                && request["params"][1] == json!(true)
            {
                if thread_verbose_calls.fetch_add(1, Ordering::Relaxed) == 0 {
                    1
                } else {
                    2
                }
            } else {
                2
            };
            let result = thread_fixture.respond(&request, confirmations);
            reply(reader, &request, result);
        }
    });
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    assert_eq!(cutoff.height, 101);
    let mut source = provider.input_source(cutoff).unwrap();
    let id = fixture.spending_identity(cutoff);
    let inputs = source.inputs(id, &cancelled, &mut |_| {}).unwrap();
    let output = source
        .resolve(id, 0, inputs[0], &cancelled, &mut |_| {})
        .unwrap();
    assert_eq!(output.block_height, 100);
    let genesis_txid: [u8; 32] = hex::decode(&fixture.genesis_txid)
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(output.txid, genesis_txid);
    assert_eq!(verbose_calls.load(Ordering::Relaxed), 2);
    assert_eq!(server.finish(), 2);
}

#[test]
fn electrum_predecessor_block_hash_mismatch_is_unavailable_after_one_retry() {
    let fixture = Arc::new(AncestryFixture::new());
    let verbose_calls = Arc::new(AtomicUsize::new(0));
    let thread_fixture = Arc::clone(&fixture);
    let thread_verbose_calls = Arc::clone(&verbose_calls);
    let server = RpcServer::start(move |_index, reader, stop| {
        while let Some(request) = next_request(reader, stop) {
            let result = if request["method"] == "blockchain.transaction.get"
                && request["params"][1] == json!(true)
            {
                thread_verbose_calls.fetch_add(1, Ordering::Relaxed);
                json!({
                    "hex": thread_fixture.genesis_raw,
                    "blockhash": "11".repeat(32),
                    "confirmations": 2,
                })
            } else {
                thread_fixture.respond(&request, 2)
            };
            reply(reader, &request, result);
        }
    });
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    let mut source = provider.input_source(cutoff).unwrap();
    let id = fixture.spending_identity(cutoff);
    let inputs = source.inputs(id, &cancelled, &mut |_| {}).unwrap();
    assert_eq!(
        source.resolve(id, 0, inputs[0], &cancelled, &mut |_| {}),
        Err(bitcoin_genealogy_explorer::OpenReason::Unavailable)
    );
    assert_eq!(verbose_calls.load(Ordering::Relaxed), 2);
    assert_eq!(server.finish(), 2);
}

#[test]
fn electrum_input_resolution_resumes_after_cancellation() {
    let fixture = Arc::new(AncestryFixture::new());
    let (seen_tx, seen_rx) = mpsc::channel();
    let release = Arc::new(AtomicBool::new(false));
    let thread_fixture = Arc::clone(&fixture);
    let thread_release = Arc::clone(&release);
    let server = RpcServer::start(move |index, reader, stop| {
        while let Some(request) = next_request(reader, stop) {
            if index == 1
                && request["method"] == "blockchain.transaction.get"
                && request["params"][1] == json!(true)
            {
                seen_tx.send(()).unwrap();
                while !thread_release.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(5));
                }
                return;
            }
            let result = thread_fixture.respond(&request, 2);
            reply(reader, &request, result);
        }
    });
    let mut provider = server.provider();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cutoff = provider.latest_cutoff(cancelled.as_ref()).unwrap();
    let mut source = provider.input_source(cutoff).unwrap();
    let id = fixture.spending_identity(cutoff);
    let inputs = source.inputs(id, cancelled.as_ref(), &mut |_| {}).unwrap();
    let canceller_flag = Arc::clone(&cancelled);
    let canceller = thread::spawn(move || {
        seen_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        canceller_flag.store(true, Ordering::Relaxed);
    });
    assert_eq!(
        source.resolve(id, 0, inputs[0], cancelled.as_ref(), &mut |_| {}),
        Err(bitcoin_genealogy_explorer::OpenReason::Pending)
    );
    canceller.join().unwrap();
    release.store(true, Ordering::Relaxed);
    let resumed = source
        .resolve(id, 0, inputs[0], &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    assert_eq!(resumed.block_height, 100);
    assert_eq!(server.finish(), 3);
}

#[test]
fn electrum_history_loads_each_block_header_once() {
    check_history_batch(HistoryBatch::Supported);
}

#[test]
fn electrum_history_falls_back_to_single_requests_when_batches_are_unsupported() {
    check_history_batch(HistoryBatch::Rejected);
}

#[test]
fn electrum_history_falls_back_when_the_server_closes_on_batches() {
    check_history_batch(HistoryBatch::Disconnected);
}

#[test]
fn electrum_history_rejects_heights_outside_u32_even_above_cutoff() {
    check_history_batch(HistoryBatch::InvalidHeight);
}

#[derive(Clone, Copy)]
enum HistoryBatch {
    Supported,
    Rejected,
    Disconnected,
    InvalidHeight,
}

fn check_history_batch(scenario: HistoryBatch) {
    let block = genesis_block(Network::Bitcoin);
    let genesis = &block.txdata[0];
    let first = genesis.clone();
    let mut second = first.clone();
    second.input[0].previous_output = bitcoin::OutPoint::new(genesis.compute_txid(), 0);
    second.output[0].value = bitcoin::Amount::from_sat(second.output[0].value.to_sat() + 1);
    let first_txid = first.compute_txid().to_string();
    let second_txid = second.compute_txid().to_string();
    let first_raw = hex::encode(serialize(&first));
    let second_raw = hex::encode(serialize(&second));
    let mut header = block.header;
    header.merkle_root = bitcoin::merkle_tree::calculate_root(
        [
            first.compute_txid().to_raw_hash(),
            second.compute_txid().to_raw_hash(),
        ]
        .into_iter(),
    )
    .unwrap()
    .into();
    let header_hex = hex::encode(serialize(&header));
    let real_genesis_hash = block.block_hash().to_string();
    let script = genesis.output[0].script_pubkey.clone();
    let mut entries = vec![
        json!({"tx_hash": first_txid, "height": 100}),
        json!({"tx_hash": second_txid, "height": 100}),
    ];
    if matches!(scenario, HistoryBatch::InvalidHeight) {
        entries.push(json!({"tx_hash": second_txid, "height": u64::from(u32::MAX) + 1}));
    }
    let status_input: String = entries
        .iter()
        .map(|entry| {
            format!(
                "{}:{}:",
                entry["tx_hash"].as_str().unwrap(),
                entry["height"]
            )
        })
        .collect();
    let status = sha256::Hash::hash(status_input.as_bytes()).to_string();
    let header_requests = Arc::new(AtomicUsize::new(0));
    let batches = Arc::new(AtomicUsize::new(0));
    let thread_header_requests = Arc::clone(&header_requests);
    let thread_batches = Arc::clone(&batches);
    let server = RpcServer::start(move |_index, reader, stop| {
        while let Some(message) = next_request(reader, stop) {
            if message.is_array() {
                thread_batches.fetch_add(1, Ordering::Relaxed);
                assert_eq!(message.as_array().unwrap().len(), 5);
                if matches!(scenario, HistoryBatch::Disconnected) {
                    break;
                }
                if matches!(scenario, HistoryBatch::Rejected) {
                    writeln!(
                        reader.get_mut(),
                        "{}",
                        json!({
                            "jsonrpc": "2.0", "id": null,
                            "error": {"code": -32600, "message": "invalid request"},
                        })
                    )
                    .unwrap();
                    continue;
                }
            }
            reply_to_message(reader, &message, |request| {
                let method = request["method"].as_str().unwrap();
                match method {
                    "server.version" => json!(["electrs", "1.4"]),
                    "server.features" => json!({"genesis_hash": real_genesis_hash}),
                    "blockchain.headers.subscribe" => json!({"height": 100, "hex": header_hex}),
                    "blockchain.scripthash.subscribe" => json!(status),
                    "blockchain.scripthash.get_history" => json!(entries),
                    "blockchain.block.header" => {
                        thread_header_requests.fetch_add(1, Ordering::Relaxed);
                        assert_eq!(request["params"][0], json!(100));
                        json!(header_hex)
                    }
                    "blockchain.transaction.get" => {
                        let requested = request["params"][0].as_str().unwrap();
                        if requested == first_txid {
                            json!(first_raw)
                        } else if requested == second_txid {
                            json!(second_raw)
                        } else {
                            panic!("unexpected transaction: {requested}");
                        }
                    }
                    "blockchain.transaction.get_merkle" => {
                        let requested = request["params"][0].as_str().unwrap();
                        if requested == first_txid {
                            json!({"block_height": 100, "pos": 0, "merkle": [second_txid]})
                        } else if requested == second_txid {
                            json!({"block_height": 100, "pos": 1, "merkle": [first_txid]})
                        } else {
                            panic!("unexpected proof: {requested}");
                        }
                    }
                    method => panic!("unexpected method: {method}"),
                }
            });
        }
    });
    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    assert_eq!(cutoff.height, 100);
    let history = provider.history(script.as_bytes(), cutoff);
    if matches!(scenario, HistoryBatch::InvalidHeight) {
        assert_eq!(
            history.status,
            HistoryStatus::Unverifiable(HistoryIssue::InvalidResponse)
        );
        assert_eq!(
            history.outputs[1].metadata.history_spend_status,
            SpendStatus::Unknown
        );
    } else {
        assert_eq!(history.status, HistoryStatus::CompleteAccordingToSource);
    }
    assert_eq!(history.outputs.len(), 2);
    assert_eq!(header_requests.load(Ordering::Relaxed), 1);
    let expected_connections = match scenario {
        HistoryBatch::Rejected => 3,
        HistoryBatch::Disconnected => 4,
        _ => 2,
    };
    assert_eq!(
        batches.load(Ordering::Relaxed),
        if matches!(scenario, HistoryBatch::Disconnected) {
            2
        } else {
            1
        }
    );
    assert_eq!(server.finish(), expected_connections);
}

fn reply_to_message(
    reader: &mut BufReader<TcpStream>,
    message: &Value,
    mut result: impl FnMut(&Value) -> Value,
) {
    if let Some(requests) = message.as_array() {
        let mut responses: Vec<_> = requests
            .iter()
            .map(|request| json!({"jsonrpc":"2.0","id":request["id"],"result":result(request)}))
            .collect();
        responses.reverse();
        writeln!(reader.get_mut(), "{}", json!(responses)).unwrap();
    } else {
        reply(reader, message, result(message));
    }
}

#[test]
fn electrum_layer_batches_distinct_predecessors_and_verifies_shared_transaction_once() {
    check_predecessor_group(false);
}

#[test]
fn electrum_layer_uses_the_fetched_predecessors_after_a_group_tip_failure() {
    check_predecessor_group(true);
}

fn check_predecessor_group(fail_group_tip: bool) {
    use bitcoin_genealogy_explorer::{HistoricalTransaction, InputResolution, TransactionIdentity};

    let genesis = genesis_block(Network::Bitcoin);
    let original = &genesis.txdata[0];
    let mut first = original.clone();
    first.output.push(first.output[0].clone());
    let first_id = first.compute_txid();
    let second_id = original.compute_txid();
    let mut first_header = genesis.header;
    first_header.merkle_root = first_id.to_raw_hash().into();

    let mut spending = original.clone();
    spending.input = [(first_id, 0), (second_id, 0), (first_id, 1)]
        .into_iter()
        .map(|(txid, vout)| {
            let mut input = original.input[0].clone();
            input.previous_output = bitcoin::OutPoint::new(txid, vout);
            input
        })
        .collect();
    let spending_id = spending.compute_txid();
    let mut spending_header = genesis.header;
    spending_header.merkle_root = bitcoin::merkle_tree::calculate_root(
        [second_id.to_raw_hash(), spending_id.to_raw_hash()].into_iter(),
    )
    .unwrap()
    .into();
    let spending_id = spending_id.to_string();
    let identity_txid = hex::decode(&spending_id).unwrap().try_into().unwrap();
    let tip_calls = Arc::new(AtomicUsize::new(0));
    let batch_sizes = Arc::new(Mutex::new(Vec::new()));
    let server_tip_calls = Arc::clone(&tip_calls);
    let server_batch_sizes = Arc::clone(&batch_sizes);
    let server = RpcServer::start(move |_index, reader, stop| {
        while let Some(message) = next_request(reader, stop) {
            if let Some(batch) = message.as_array() {
                server_batch_sizes.lock().unwrap().push(batch.len());
            }
            if message["method"] == "blockchain.headers.subscribe" {
                let tip_call = server_tip_calls.fetch_add(1, Ordering::Relaxed);
                if fail_group_tip && tip_call == 1 {
                    reply_error(reader, &message);
                    continue;
                }
            }
            reply_to_message(reader, &message, |request| {
                match request["method"].as_str().unwrap() {
                    "server.version" => json!(["electrs", "1.4"]),
                    "server.features" => json!({"genesis_hash": genesis.block_hash().to_string()}),
                    "blockchain.headers.subscribe" => {
                        json!({"height": 102, "hex": hex::encode(serialize(&spending_header))})
                    }
                    "blockchain.block.header" => {
                        let header = match request["params"][0].as_u64() {
                            Some(100) => first_header,
                            Some(101) => genesis.header,
                            Some(102) => spending_header,
                            height => panic!("unexpected header height: {height:?}"),
                        };
                        json!(hex::encode(serialize(&header)))
                    }
                    "blockchain.transaction.get" if request["params"][1] == true => {
                        let (tx, header, confirmations) =
                            if request["params"][0] == first_id.to_string() {
                                (&first, first_header, 3)
                            } else {
                                assert_eq!(request["params"][0], second_id.to_string());
                                (&genesis.txdata[0], genesis.header, 2)
                            };
                        json!({"hex": hex::encode(serialize(tx)), "blockhash":header.block_hash().to_string(), "confirmations": confirmations})
                    }
                    "blockchain.transaction.get" => {
                        assert_eq!(request["params"][0], spending_id);
                        json!(hex::encode(serialize(&spending)))
                    }
                    "blockchain.transaction.get_merkle" => {
                        if request["params"][0] == spending_id {
                            json!({"block_height":102,"pos":1,"merkle":[second_id.to_string()]})
                        } else {
                            json!({"block_height":request["params"][1],"pos":0,"merkle":[]})
                        }
                    }
                    method => panic!("unexpected method: {method}"),
                }
            });
        }
    });

    let mut provider = server.provider();
    let cancelled = AtomicBool::new(false);
    let cutoff = provider.latest_cutoff(&cancelled).unwrap();
    let id = TransactionIdentity {
        occurrence: HistoricalTransaction {
            block_hash: cutoff.hash,
            position: 1,
        },
        txid: identity_txid,
        block_height: cutoff.height,
    };
    let mut source = provider.input_source(cutoff).unwrap();
    let inputs = source.inputs(id, &cancelled, &mut |_| {}).unwrap();
    let indexed: Vec<_> = inputs.iter().copied().enumerate().collect();
    let mut resolved = Vec::new();
    source.resolve_inputs(id, &indexed, &cancelled, &mut |event| {
        if let InputResolution::Finished {
            input_index,
            result,
        } = event
        {
            let output = result.unwrap();
            assert_eq!(output.txid, inputs[input_index].txid);
            resolved.push((input_index, output.block_height, output.id.index));
        }
    });

    assert_eq!(resolved, [(0, 100, 0), (1, 101, 0), (2, 100, 1)]);
    if fail_group_tip {
        assert_eq!(*batch_sizes.lock().unwrap(), [2]);
        assert_eq!(tip_calls.load(Ordering::Relaxed), 4);
        assert_eq!(server.finish(), 3);
    } else {
        assert_eq!(*batch_sizes.lock().unwrap(), [2, 4]);
        assert_eq!(tip_calls.load(Ordering::Relaxed), 2); // Initial cutoff and group tip.
        assert_eq!(server.finish(), 2);
    }
}
