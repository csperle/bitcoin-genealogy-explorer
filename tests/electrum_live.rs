use std::{
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

use bitcoin::{
    Address, Network, ScriptBuf,
    hashes::{Hash, sha256},
};
use bitcoin_genealogy_explorer::{
    AnalysisStart, HistoryStatus, LayerInputProgress, LayerUpdate, esplora::HttpTransport,
    provider::AutoProvider,
};

#[test]
#[ignore = "requires a reachable mainnet electrs endpoint in GENEALOGY_ELECTRS_ENDPOINT"]
fn electrs_live_history_and_first_layer() {
    let endpoint = std::env::var("GENEALOGY_ELECTRS_ENDPOINT")
        .expect("set GENEALOGY_ELECTRS_ENDPOINT to a reachable mainnet electrs LAN URL");
    let transport = HttpTransport::direct_lan(&endpoint, Duration::from_secs(15)).unwrap();
    let mut provider = AutoProvider::new(transport);
    // A public mainnet script with several history entries and multi-input transactions.
    let script = ScriptBuf::from_hex("0014b826a75f1739cdabb276ff3c48e57ad378203d2f").unwrap();
    let address = Address::from_script(&script, Network::Bitcoin).unwrap();
    let cancelled = AtomicBool::new(false);
    let start = Instant::now();
    let mut analysis = AnalysisStart::new(&address.to_string())
        .unwrap()
        .load_cancellable(&mut provider, &cancelled, |_| {})
        .unwrap();
    let history_time = start.elapsed();
    assert_eq!(
        analysis.history_status(),
        HistoryStatus::CompleteAccordingToSource
    );
    let roots = analysis.graph().nodes().len();
    assert!(roots >= 2);

    let mut source = provider.input_source(analysis.cutoff()).unwrap();
    let start = Instant::now();
    let mut progress = LayerInputProgress::default();
    assert!(
        analysis.trace_layer_with_updates(0, source.as_mut(), &cancelled, |update| {
            if let LayerUpdate::InputProgress(inputs) = update {
                progress = inputs;
            }
        })
    );
    let layer_time = start.elapsed();
    assert!(progress.processed >= 2, "{progress:?}");
    assert_eq!(progress.processed, progress.total.unwrap());
    assert_eq!(progress.unresolved, 0, "{progress:?}");
    assert_eq!(progress.unavailable_outputs, 0, "{progress:?}");
    assert!(analysis.graph().nodes().len() > roots);
    let fingerprint = sha256::Hash::hash(format!("{:?}", analysis.graph().nodes()).as_bytes());
    println!(
        "Height {}, history {:.3}s ({} roots), layer 0 {:.3}s ({} inputs, {} nodes), graph {}",
        analysis.cutoff().height,
        history_time.as_secs_f64(),
        roots,
        layer_time.as_secs_f64(),
        progress.processed,
        analysis.graph().nodes().len(),
        fingerprint,
    );
}
