use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, AnalysisHistorySource, HistoryError, HistoryIssue,
    HistoryStatus, OpenReason, OutPoint, Output, Source, SpendStatus, TransactionIdentity,
};
use egui::{Role, vec2};

use crate::{
    data_provider::Preset,
    example::{self, ExampleSource},
    preferences::{CUSTOM_PROVIDER_LABEL, ProviderId},
};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

use super::*;

mod camera;
mod details;
mod esplora;
mod graph_tools;
mod history;
mod layers;
mod statistics;
mod workspace;

const FIRST_LAYER: &str = "Layer 0 untersuchen";
const SECOND_LAYER: &str = "Layer 1 untersuchen";
const GROUP_TRANSACTIONS: &str = "Nach Transaktion gruppieren";

const ROOT_A: &str = "bc1p0xlx…zk5jj0 · Output #0 · Block 840’101 · Position 1";
const ROOT_B: &str = "bc1p0xlx…zk5jj0 · Output #1 · Block 840’101 · Position 1";
const PREDECESSOR_A: &str = "bc1qft5p…2gp3gp · Output #0 · Block 840’100 · Position 1";
const PREDECESSOR_B: &str = "Skript 51 · Output #1 · Block 840’100 · Position 1";
const COINBASE: &str = "bc1qft5p…2gp3gp · Output #0 · Block 840’000 · Position 0";

fn build_app(
    history: impl AddressHistorySource + Send + 'static,
    ancestry: impl FnMut(ChainCutoff) -> std::io::Result<Box<dyn Source>> + Send + 'static,
) -> Harness<'static, ExplorerApp> {
    struct FixedCutoff<T>(T);

    impl<T: AddressHistorySource> AddressHistorySource for FixedCutoff<T> {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            self.0.history(script, cutoff)
        }

        fn history_cancellable(
            &mut self,
            script: &[u8],
            cutoff: ChainCutoff,
            cancelled: &AtomicBool,
            report_progress: &mut dyn FnMut(HistoryProgress),
        ) -> AddressHistory {
            self.0
                .history_cancellable(script, cutoff, cancelled, report_progress)
        }
    }

    impl<T: AddressHistorySource> AnalysisHistorySource for FixedCutoff<T> {
        fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryError> {
            Ok(example::CUTOFF)
        }
    }

    build_app_with_cutoff(FixedCutoff(history), ancestry)
}

fn build_app_with_cutoff(
    history: impl AnalysisHistorySource + Send + 'static,
    ancestry: impl FnMut(ChainCutoff) -> std::io::Result<Box<dyn Source>> + Send + 'static,
) -> Harness<'static, ExplorerApp> {
    let provider = DataProvider::new(DataProvider::OFFLINE_LABEL, None, history, ancestry)
        .with_example_address(example::ADDRESS);
    let mut app = build_app_with_providers([(
        ProviderId::new("offline-fixture"),
        Preset::Offline(Arc::new(provider)),
    )]);
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    app
}

fn build_app_with_providers(
    additional_providers: impl IntoIterator<Item = (ProviderId, Preset)>,
) -> Harness<'static, ExplorerApp> {
    app_harness(|context| {
        ExplorerApp::new(
            context,
            ProviderCatalog::new(additional_providers, crate::http_network),
            DisplayTimeZone::named("UTC"),
        )
    })
}

fn app_harness(
    create: impl FnOnce(&egui::Context) -> ExplorerApp,
) -> Harness<'static, ExplorerApp> {
    Harness::builder()
        .with_size(vec2(850.0, 620.0))
        .build_eframe(|creation| create(&creation.egui_ctx))
}

fn select_provider(app: &mut Harness<'_, ExplorerApp>, provider: &str) {
    app.get_by_role_and_label(Role::Button, settings::TITLE)
        .click();
    app.run();
    if provider != DataProvider::OFFLINE_LABEL {
        app.get_by_role_and_label(Role::RadioButton, settings::DIRECT_MODE)
            .click();
        app.run();
    }
    app.get_by_role_and_label(Role::RadioButton, provider)
        .scroll_to_me();
    app.run();
    app.get_by_role_and_label(Role::RadioButton, provider)
        .click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::RadioButton, provider)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True),
        "{provider} should be selected"
    );
    app.get_by_role_and_label(Role::Button, settings::APPLY)
        .click();
    app.run();
}

fn example_inputs(_cutoff: ChainCutoff) -> std::io::Result<Box<dyn Source>> {
    Ok(Box::new(ExampleSource::default()))
}

fn single_source(
    source: impl Source + Send + 'static,
) -> impl FnMut(ChainCutoff) -> std::io::Result<Box<dyn Source>> {
    let mut source = Some(source);
    move |_| {
        Ok(Box::new(
            source.take().expect("test expects a single traced run"),
        ))
    }
}

const WORKER_TIMEOUT: Duration = Duration::from_secs(5);

fn request_history(app: &mut Harness<'_, ExplorerApp>) {
    let button = if app.state().session.run.is_some() {
        RESTART_ANALYSIS
    } else {
        START_ANALYSIS
    };
    app.get_by_role_and_label(Role::Button, button).click();
    app.step();
}

fn submit_history(app: &mut Harness<'_, ExplorerApp>) {
    request_history(app);
    if !app.state().session.history_load.is_running() {
        app.run();
    }
    if let Some(confirm) = app.query_by_label(restart_notice::CONTINUE) {
        confirm.click();
        app.step();
    }
}

fn wait_for_history(app: &mut Harness<'_, ExplorerApp>) {
    let deadline = Instant::now() + WORKER_TIMEOUT;
    while app.state().session.history_load.is_running() {
        assert!(Instant::now() < deadline, "history request did not finish");
        thread::yield_now();
        app.step();
    }
    app.run();
}

fn finish_history(app: &mut Harness<'_, ExplorerApp>) {
    wait_for_history(app);
    assert!(matches!(
        app.state().session.history_load,
        HistoryLoad::Idle
    ));
}

fn load_history(app: &mut Harness<'_, ExplorerApp>) {
    submit_history(app);
    finish_history(app);
}

fn submit_layer(app: &mut Harness<'_, ExplorerApp>, label: &str) {
    app.get_by_label(label).click();
    app.step();
}

fn finish_layer(app: &mut Harness<'_, ExplorerApp>) {
    let deadline = Instant::now() + WORKER_TIMEOUT;
    while app.state().session.layer_trace.is_running() {
        assert!(Instant::now() < deadline, "layer request did not finish");
        thread::yield_now();
        app.step();
    }
    assert!(matches!(app.state().session.layer_trace, LayerTrace::Idle));
    app.run();
}

fn trace_layer(app: &mut Harness<'_, ExplorerApp>, label: &str) {
    submit_layer(app, label);
    finish_layer(app);
}

struct HistoryFixture {
    calls: Arc<AtomicUsize>,
    status: Arc<Mutex<HistoryStatus>>,
    with_outputs: bool,
}

impl AddressHistorySource for HistoryFixture {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        self.calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(cutoff, example::CUTOFF);
        assert_eq!(
            script_pubkey,
            hex::decode("512079be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798")
                .unwrap()
        );
        let outputs = if self.with_outputs {
            example::graph()
                .nodes()
                .iter()
                .map(|node| node.output.clone())
                .collect()
        } else {
            Vec::new()
        };
        AddressHistory {
            cutoff,
            outputs,
            status: *self.status.lock().unwrap(),
        }
    }
}

fn harness(source: HistoryFixture) -> Harness<'static, ExplorerApp> {
    build_app(source, example_inputs)
}

fn example_harness() -> Harness<'static, ExplorerApp> {
    example_harness_in("UTC")
}

fn example_harness_in(zone: &str) -> Harness<'static, ExplorerApp> {
    let mut app = app_harness(|context| {
        ExplorerApp::new(
            context,
            crate::provider_catalog(),
            DisplayTimeZone::named(zone),
        )
    });
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    load_history(&mut app);
    app
}

fn assert_row_value(app: &Harness<'_, ExplorerApp>, label: &str, value: &str) {
    let label_rect = app.get_by_label(label).rect();
    assert!(
        app.query_all_by_label(value)
            .any(|node| node.rect().left() > label_rect.right()
                && label_rect.y_range().contains(node.rect().center().y)),
        "expected {value} beside {label}"
    );
}

fn assert_summary(app: &Harness<'_, ExplorerApp>, label: &str, value: &str) {
    let label_rect = app.get_by_label(label).rect();
    assert!(
        app.query_all_by_label(value).any(|node| {
            let rect = node.rect();
            (rect.left() - label_rect.left()).abs() < 1.0
                && (0.0..=12.0).contains(&(rect.top() - label_rect.bottom()))
        }),
        "expected {value} below {label}"
    );
}

fn analysis(app: &ExplorerApp) -> &Analysis {
    app.session.analysis.as_ref().unwrap()
}

fn paints(app: &Harness<'_, ExplorerApp>, label: &str) -> bool {
    app.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Text(text)
            if text.galley.job.text == label
                && clipped.clip_rect.contains_rect(text.visual_bounding_rect()))
    })
}
fn painted_graph_edges(app: &Harness<'_, ExplorerApp>) -> usize {
    app.output()
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(&clipped.shape, egui::Shape::Path(path)
                if path.fill == theme::GRAPH_EDGE || path.fill == theme::HIGHLIGHTED_EDGE)
        })
        .count()
}

#[test]
fn status_bar_reflects_session_state() {
    let mut app = build_app_with_providers([]);
    app.run();
    app.get_by_label("Bereit");
    app.state_mut().session.history_load = HistoryLoad::Unavailable;
    app.run();
    app.get_by_label("Datenquelle nicht verfügbar");
    app.state_mut().session.history_load = HistoryLoad::Idle;
    app.run();
    app.get_by_label("Bereit");
}
