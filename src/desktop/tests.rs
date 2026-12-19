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
    AddressHistory, AddressHistorySource, AnalysisHistorySource, HistoricalTransaction, OpenReason,
    OutPoint, Output, Source, SpendStatus,
};
use egui::{Role, vec2};

use crate::{
    example::{self, ExampleSource},
    preferences::{CUSTOM_ESPLORA_LABEL, ProviderId},
};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

use super::*;

mod esplora;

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
        fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryStatus> {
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
    let mut app = build_app_with_providers([(ProviderId::new("offline-fixture"), provider)]);
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    app
}

fn build_app_with_providers(
    additional_providers: impl IntoIterator<Item = (ProviderId, DataProvider)>,
) -> Harness<'static, ExplorerApp> {
    app_harness(|context| {
        ExplorerApp::new(
            context,
            ProviderCatalog::new(additional_providers, DataProvider::custom_esplora),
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
    let button = if app.state().run.is_some() {
        RESTART_ANALYSIS
    } else {
        START_ANALYSIS
    };
    app.get_by_role_and_label(Role::Button, button).click();
    app.step();
}

fn submit_history(app: &mut Harness<'_, ExplorerApp>) {
    request_history(app);
    app.run();
    if let Some(confirm) = app.query_by_label(restart_notice::CONTINUE) {
        confirm.click();
        app.step();
    }
}

fn wait_for_history(app: &mut Harness<'_, ExplorerApp>) {
    let deadline = Instant::now() + WORKER_TIMEOUT;
    while app.state().history_load.is_running() {
        assert!(Instant::now() < deadline, "history request did not finish");
        thread::yield_now();
        app.step();
    }
    app.run();
}

fn finish_history(app: &mut Harness<'_, ExplorerApp>) {
    wait_for_history(app);
    assert!(matches!(app.state().history_load, HistoryLoad::Idle));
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
    while app.state().layer_trace.is_running() {
        assert!(Instant::now() < deadline, "layer request did not finish");
        thread::yield_now();
        app.step();
    }
    assert!(matches!(app.state().layer_trace, LayerTrace::Idle));
    app.run();
}

fn trace_layer(app: &mut Harness<'_, ExplorerApp>, label: &str) {
    submit_layer(app, label);
    finish_layer(app);
}

#[test]
fn draws_the_app_icon_beside_the_title_at_both_window_widths() {
    let mut app = example_harness();
    for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
        app.set_size(size);
        app.run();
        let title = app.get_by_label(APP_TITLE).rect();
        let icon =
            painted_icon(&app, app.state().title_icon.id()).expect("app icon should be painted");
        assert!(icon.right() <= title.left());
        assert!(icon.y_range().contains(title.center().y));
    }
}

#[test]
fn welcomes_the_user_until_an_analysis_is_loaded() {
    let mut app = build_app(ExampleSource::default(), example_inputs);
    let texture = app.state().welcome_icon.id();
    for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
        app.set_size(size);
        app.run();

        let icon = painted_icon(&app, texture).expect("welcome icon should be painted");
        let heading = app.get_by_label(WELCOME_TITLE).rect();
        let summary = app.get_by_label(WELCOME_SUMMARY).rect();
        assert!(icon.width() >= 72.0, "icon at {size:?}: {icon:?}");
        assert!((icon.center().x - size.x / 2.0).abs() <= 1.0);
        assert!(icon.bottom() < heading.top());
        assert!(heading.bottom() < summary.top());
        assert!(summary.bottom() < size.y);
    }

    load_history(&mut app);
    app.get_by_role_and_label(Role::Button, ROOT_A);
    assert!(app.query_by_label(WELCOME_TITLE).is_none());
    assert!(painted_icon(&app, texture).is_none());
}

fn painted_icon(app: &Harness<'_, ExplorerApp>, texture: egui::TextureId) -> Option<egui::Rect> {
    app.output().shapes.iter().find_map(|clipped| {
        let egui::Shape::Rect(rect) = &clipped.shape else {
            return None;
        };
        let brush = rect.brush.as_ref()?;
        (brush.fill_texture_id == texture).then_some(rect.rect)
    })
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

#[test]
fn validates_address_input_before_calling_the_source() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = harness(HistoryFixture {
        calls: Arc::clone(&calls),
        status: Arc::new(Mutex::new(HistoryStatus::CompleteAccordingToSource)),
        with_outputs: true,
    });
    for (address, message) in [
        ("invalid", "Ungültige Bitcoin-Adresse."),
        (
            "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn",
            "Die Adresse gehört nicht zum Bitcoin Mainnet.",
        ),
    ] {
        app.get_by_role_and_label(egui::accesskit::Role::TextInput, "Mainnet-Adresse")
            .click();
        app.run();
        app.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        app.event(egui::Event::Text(address.to_owned()));
        app.run();
        app.key_press(egui::Key::Enter);
        app.run();
        app.get_by_label(message);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn shows_the_current_run_during_cutoff_lookup_cancellation_and_failure() {
    struct ControlledCutoff {
        started: mpsc::Sender<()>,
        response: mpsc::Receiver<Result<ChainCutoff, HistoryStatus>>,
        history_calls: Arc<AtomicUsize>,
    }

    impl AddressHistorySource for ControlledCutoff {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            self.history_calls.fetch_add(1, Ordering::Relaxed);
            let mut history = ExampleSource::default().history(script, example::CUTOFF);
            history.cutoff = cutoff;
            history
        }
    }

    impl AnalysisHistorySource for ControlledCutoff {
        fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryStatus> {
            self.started.send(()).unwrap();
            self.response.recv_timeout(WORKER_TIMEOUT).unwrap()
        }
    }

    let (started, requests) = mpsc::channel();
    let (respond, response) = mpsc::channel();
    let history_calls = Arc::new(AtomicUsize::new(0));
    let mut app = build_app_with_cutoff(
        ControlledCutoff {
            started,
            response,
            history_calls: Arc::clone(&history_calls),
        },
        example_inputs,
    );

    app.state_mut().address = "invalid".to_owned();
    submit_history(&mut app);
    app.get_by_label("Ungültige Bitcoin-Adresse.");
    assert!(matches!(app.state().history_load, HistoryLoad::Idle));
    assert!(requests.try_recv().is_err());
    app.state_mut().address = example::ADDRESS.to_owned();

    let before_start = SystemTime::now();
    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL);
    app.get_by_label("0 %");
    let cutoff_pending_at = SystemTime::now();
    respond.send(Ok(example::CUTOFF)).unwrap();
    finish_history(&mut app);
    assert!((before_start..=cutoff_pending_at).contains(&analysis(app.state()).started_at()));
    let old_status = "Offline-Beispieldaten  ·  Stichtag: Block 840’101";
    app.get_by_label(old_status);
    app.get_by_role_and_label(Role::Button, ROOT_A);

    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    app.run();
    app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL);
    app.get_by_label("0 %");
    assert!(app.query_by_label(old_status).is_none());
    assert!(app.query_by_label(ROOT_A).is_none());
    app.get_by_role_and_label(Role::Button, CANCEL_HISTORY)
        .click();
    app.run();
    app.get_by_label("Abbruch angefordert …");
    respond.send(Ok(example::CUTOFF)).unwrap();
    wait_for_history(&mut app);
    app.get_by_label("Ermittlung des Stichtags abgebrochen.");
    assert!(app.state().analysis.is_none());
    assert_eq!(history_calls.load(Ordering::Relaxed), 1);

    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    respond
        .send(Err(HistoryStatus::Unverifiable(
            HistoryIssue::InvalidResponse,
        )))
        .unwrap();
    wait_for_history(&mut app);
    app.get_by_label(
        "Stichtag konnte nicht ermittelt werden. Die Antwort der Quelle ist ungültig.",
    );
    assert!(app.state().analysis.is_none());
    assert_eq!(history_calls.load(Ordering::Relaxed), 1);

    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    let newer = ChainCutoff {
        height: 840_102,
        hash: [4; 32],
    };
    respond.send(Ok(newer)).unwrap();
    finish_history(&mut app);
    app.get_by_label("Offline-Beispieldaten  ·  Stichtag: Block 840’102");
    assert_eq!(analysis(app.state()).cutoff(), newer);
    assert_eq!(history_calls.load(Ordering::Relaxed), 2);
}

#[test]
fn displays_partial_roots_and_only_allows_tracing_after_coverage_is_confirmed() {
    let interrupted = HistoryStatus::Interrupted(HistoryIssue::Unavailable);
    let status = Arc::new(Mutex::new(interrupted));
    let mut app = harness(HistoryFixture {
        calls: Arc::new(AtomicUsize::new(0)),
        status: Arc::clone(&status),
        with_outputs: true,
    });
    for (coverage, message) in [
        (
            interrupted,
            "Abruf der Historie unterbrochen. Keine Daten aus der Quelle verfügbar.",
        ),
        (
            HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch),
            "Vollständigkeit der Historie nicht überprüfbar. Die Treffer stimmen nicht mit den Quellenstatistiken überein.",
        ),
    ] {
        *status.lock().unwrap() = coverage;
        load_history(&mut app);
        app.get_by_label(message);
        app.get_by_label("Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
        app.get_by_role_and_label(Role::Button, ROOT_A).click();
        app.run();
        app.get_by_label("Output #0 von 2  ·  Layer 0");
        app.get_by_label(ROOT_B);
        assert!(app.query_by_label(FIRST_LAYER).is_none());
        assert!(app.query_by_label("Offene Layer").is_none());
    }

    *status.lock().unwrap() = HistoryStatus::CompleteAccordingToSource;
    load_history(&mut app);
    app.get_by_label("Historie vollständig gemäss Datenquelle.");
    app.get_by_role_and_label(Role::Button, ROOT_A);
    app.get_by_label(ROOT_B);
    trace_layer(&mut app, FIRST_LAYER);
    app.get_by_label(PREDECESSOR_A);
    assert!(
        app.query_by_role_and_label(Role::Button, COINBASE)
            .is_none()
    );
}

#[test]
fn reports_no_historical_hits_only_for_confirmed_coverage() {
    let status = Arc::new(Mutex::new(HistoryStatus::Unverifiable(
        HistoryIssue::Unavailable,
    )));
    let mut app = harness(HistoryFixture {
        calls: Arc::new(AtomicUsize::new(0)),
        status: Arc::clone(&status),
        with_outputs: false,
    });
    load_history(&mut app);
    app.get_by_label(
        "Vollständigkeit der Historie nicht überprüfbar. Keine Daten aus der Quelle verfügbar.",
    );
    app.get_by_label("Versuche es mit «Neue Analyse starten» erneut.");
    assert!(app.query_by_label("Keine historischen Treffer.").is_none());
    assert!(app.query_by_label(FIRST_LAYER).is_none());
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    app.get_by_label("Vorläufig");
    assert_summary(&app, "Entdeckte Outputs", "0");

    *status.lock().unwrap() = HistoryStatus::CompleteAccordingToSource;
    load_history(&mut app);
    app.get_by_label("Keine historischen Treffer.");
    assert!(app.query_by_label(FIRST_LAYER).is_none());
    assert!(app.query_by_label("Analyse-Statistik").is_none());
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    app.get_by_label("Vollständig");
    assert!(app.query_by_label("Vorläufig").is_none());
}

#[test]
fn starts_each_history_load_with_a_fresh_graph_and_shows_its_outcome() {
    struct ControlledHistory {
        started: mpsc::Sender<(Vec<u8>, ChainCutoff)>,
        response: mpsc::Receiver<AddressHistory>,
    }

    impl AddressHistorySource for ControlledHistory {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            self.started.send((script.to_vec(), cutoff)).unwrap();
            self.response.recv_timeout(WORKER_TIMEOUT).unwrap()
        }
    }

    let (started, requests) = mpsc::channel();
    let (respond, response) = mpsc::channel();
    let mut app = build_app(ControlledHistory { started, response }, example_inputs);
    assert!(app.query_by_label(RESTART_ANALYSIS).is_none());
    let submitted_at = SystemTime::now();
    submit_history(&mut app);
    assert!(app.query_by_label(restart_notice::WARNING).is_none());
    let (script, cutoff) = requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    assert_eq!(cutoff, example::CUTOFF);
    let before_response = SystemTime::now();
    respond
        .send(ExampleSource::default().history(&script, cutoff))
        .unwrap();
    finish_history(&mut app);
    let initial_start = analysis(app.state()).started_at();
    assert!((submitted_at..=before_response).contains(&initial_start));
    assert!(app.query_by_label(START_ANALYSIS).is_none());

    let root = app.get_by_role_and_label(Role::Button, ROOT_A);
    let initial_rect = root.rect();
    root.click();
    app.run();
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    app.get_by_role_and_label(Role::Button, "Vergrössern")
        .click();
    app.run();
    let zoomed_rect = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    assert!(zoomed_rect.width() > initial_rect.width());

    app.get_by_role_and_label(Role::TextInput, "Mainnet-Adresse")
        .click();
    app.run();
    app.key_press(egui::Key::Enter);
    app.run();
    app.get_by_label(restart_notice::WARNING);
    assert!(requests.try_recv().is_err());
    assert_eq!(analysis(app.state()).started_at(), initial_start);
    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
    app.run();
    assert!(app.query_by_label(restart_notice::WARNING).is_none());
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A).rect(),
        zoomed_rect
    );

    request_history(&mut app);
    app.run();
    app.get_by_label(restart_notice::WARNING);
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label(restart_notice::WARNING).is_none());
    assert_eq!(analysis(app.state()).started_at(), initial_start);
    assert!(!app.state().history_load.is_running());
    assert!(requests.try_recv().is_err());

    let restarted_at = SystemTime::now();
    submit_history(&mut app);
    let (same_script, same_cutoff) = requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    assert_eq!(same_script, script);
    assert_eq!(same_cutoff, cutoff);
    app.run();
    app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL);
    app.get_by_label("0 %");
    assert!(app.query_by_label(ROOT_A).is_none());
    assert!(app.query_by_label("Output #0 von 2  ·  Layer 0").is_none());
    assert!(app.query_by_label(WELCOME_TITLE).is_none());
    respond
        .send(ExampleSource::default().history(&script, cutoff))
        .unwrap();
    finish_history(&mut app);
    assert!(analysis(app.state()).started_at() >= restarted_at);
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A).rect(),
        initial_rect
    );
    app.get_by_label("Wähle einen Output im Graphen aus.");

    let other_address = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";
    let address_field = app.get_by_role_and_label(Role::TextInput, "Mainnet-Adresse");
    address_field.click();
    app.run();
    app.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    app.event(egui::Event::Text(other_address.to_owned()));
    app.run();
    submit_history(&mut app);
    let (other_script, cutoff) = requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    assert_eq!(
        hex::encode(other_script),
        "76a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac"
    );
    assert_eq!(cutoff, example::CUTOFF);
    app.run();
    app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL);
    app.get_by_label("0 %");
    assert!(app.query_by_label(ROOT_A).is_none());

    app.get_by_role_and_label(Role::Button, CANCEL_HISTORY)
        .click();
    app.run();
    app.get_by_label("Abbruch angefordert …");
    app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL);
    app.get_by_role_and_label(Role::Button, CANCEL_HISTORY);
    respond
        .send(ExampleSource::default().history(&script, cutoff))
        .unwrap();
    finish_history(&mut app);
    assert_eq!(analysis(app.state()).address(), other_address);
    assert!(!analysis(app.state()).can_trace());
    app.get_by_label("Abruf der Historie abgebrochen.");
    assert!(app.query_by_label(ROOT_A).is_none());
    assert!(app.query_by_label("Keine historischen Treffer.").is_none());

    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    respond
        .send(AddressHistory {
            cutoff,
            outputs: Vec::new(),
            status: HistoryStatus::Interrupted(HistoryIssue::Unavailable),
        })
        .unwrap();
    finish_history(&mut app);
    assert_eq!(analysis(app.state()).address(), other_address);
    app.get_by_label("Abruf der Historie unterbrochen. Keine Daten aus der Quelle verfügbar.");

    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    respond
        .send(AddressHistory {
            cutoff,
            outputs: Vec::new(),
            status: HistoryStatus::CompleteAccordingToSource,
        })
        .unwrap();
    finish_history(&mut app);
    assert_eq!(analysis(app.state()).address(), other_address);
    app.get_by_label("Keine historischen Treffer.");
}

#[test]
fn shows_verified_history_progress_and_keeps_cancelled_partial_outputs() {
    struct PagedHistory {
        first_page: Option<mpsc::Sender<()>>,
        release: mpsc::Receiver<()>,
    }

    impl AddressHistorySource for PagedHistory {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            ExampleSource::default().history(script, cutoff)
        }

        fn history_cancellable(
            &mut self,
            script: &[u8],
            cutoff: ChainCutoff,
            cancelled: &AtomicBool,
            report_progress: &mut dyn FnMut(HistoryProgress),
        ) -> AddressHistory {
            let mut history = self.history(script, cutoff);
            if let Some(first_page) = self.first_page.take() {
                report_progress(HistoryProgress {
                    verified_pages: 1,
                    starting_outputs: 1,
                    block_lists: None,
                });
                first_page.send(()).unwrap();
                self.release.recv_timeout(WORKER_TIMEOUT).unwrap();
                assert!(cancelled.load(Ordering::Relaxed));
                history.outputs.truncate(1);
                history.status = HistoryStatus::Interrupted(HistoryIssue::Cancelled);
            }
            history
        }
    }

    let (first_page, progress) = mpsc::channel();
    let (release, pending) = mpsc::channel();
    let mut app = build_app(
        PagedHistory {
            first_page: Some(first_page),
            release: pending,
        },
        example_inputs,
    );
    submit_history(&mut app);
    progress.recv_timeout(WORKER_TIMEOUT).unwrap();
    app.run();
    app.get_by_label("Gefundene Ausgangs-Outputs: 1");
    assert!(app.query_by_label("Geprüfte Seiten: 1").is_none());
    app.get_by_role_and_label(Role::Button, CANCEL_HISTORY)
        .click();
    app.run();
    app.get_by_label("Abbruch angefordert …");
    release.send(()).unwrap();
    finish_history(&mut app);

    assert_eq!(analysis(app.state()).cutoff(), example::CUTOFF);
    app.get_by_label("Abruf der Historie abgebrochen.");
    app.get_by_label("Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert!(app.query_by_label(ROOT_B).is_none());
    assert!(app.query_by_label(FIRST_LAYER).is_none());

    load_history(&mut app);
    assert_eq!(analysis(app.state()).cutoff(), example::CUTOFF);
    app.get_by_role_and_label(Role::Button, ROOT_A);
    app.get_by_role_and_label(Role::Button, ROOT_B);
    app.get_by_role_and_label(Role::Button, FIRST_LAYER);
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

#[test]
fn paints_input_counts_below_nodes_before_and_after_tracing() {
    let mut app = example_harness();
    assert_eq!(analysis(app.state()).graph().edges().count(), 0);
    for root in [ROOT_A, ROOT_B] {
        let node = app.get_by_role_and_label(Role::Button, root);
        assert!(paints_below(&app, node.rect(), "2 Inputs"));
        assert_eq!(
            node.accesskit_node().description().as_deref(),
            Some("20.04.2024 16:59\nAusgangs-Output · unspent\n2 Inputs")
        );
    }

    trace_layer(&mut app, FIRST_LAYER);
    assert_eq!(painted_graph_edges(&app), 4);
    let root = app.get_by_role_and_label(Role::Button, ROOT_A);
    assert!(paints_below(&app, root.rect(), "2 Inputs"));
    let node = app.get_by_role_and_label(Role::Button, PREDECESSOR_A);
    assert!(paints_below(&app, node.rect(), "1 Input"));
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some("20.04.2024 16:49\n1 Input")
    );
    assert!(app.query_by_label(COINBASE).is_none());

    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_role_and_label(Role::Button, "Einpassen").click();
    app.run();
    let node = app.get_by_role_and_label(Role::Button, COINBASE);
    for label in ["0 Inputs", "1 Input", "? Inputs"] {
        assert!(!paints_below(&app, node.rect(), label));
    }
    assert!(
        node.accesskit_node()
            .description()
            .is_none_or(|description| !description.contains("Input"))
    );
}

fn paints_below(app: &Harness<'_, ExplorerApp>, node: egui::Rect, label: &str) -> bool {
    app.output().shapes.iter().any(|clipped| {
        let egui::Shape::Text(text) = &clipped.shape else {
            return false;
        };
        let bounds = text.visual_bounding_rect();
        text.galley.job.text == label
            && bounds.top() > node.bottom()
            && bounds.top() < node.bottom() + 10.0
            && bounds.left() > node.left()
            && bounds.right() < node.right()
            && clipped.clip_rect.contains_rect(bounds)
    })
}

#[test]
fn shows_an_unknown_input_count_until_input_references_are_available() {
    struct HistoryWithoutInputCount;

    impl AddressHistorySource for HistoryWithoutInputCount {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            let mut history = ExampleSource::default().history(script, cutoff);
            for output in &mut history.outputs {
                output.metadata.input_count = None;
            }
            history
        }
    }

    let mut app = build_app(HistoryWithoutInputCount, example_inputs);
    load_history(&mut app);
    let node = app.get_by_role_and_label(Role::Button, ROOT_A);
    assert!(paints_below(&app, node.rect(), "? Inputs"));
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some("20.04.2024 16:59\nAusgangs-Output · unspent\nInput-Anzahl unbekannt")
    );
    trace_layer(&mut app, FIRST_LAYER);
    assert!(paints(&app, "2 Inputs"));
    assert!(!paints(&app, "? Inputs"));
}

#[test]
fn displays_system_zone_and_local_block_times_across_the_desktop() {
    let mut app = example_harness_in("Pacific/Honolulu");
    app.set_size(DEFAULT_WINDOW_SIZE.into());
    app.run();
    app.get_by_role_and_label(Role::Button, settings::TITLE)
        .click();
    app.run();
    app.get_by_role_and_label(Role::Label, "Zeitzone · Pacific/Honolulu");
    app.key_press(egui::Key::Escape);
    app.run();

    trace_layer(&mut app, FIRST_LAYER);
    trace_layer(&mut app, SECOND_LAYER);
    assert!(paints(&app, "Output #0 · 19.04.2024 14:09"));
    assert!(paints(&app, "Output #1 · 20.04.2024 06:59"));
    app.get_by_label(COINBASE).click();
    app.run();
    app.get_by_label("Transaktion und Block").click();
    app.run();
    app.get_by_label("19.04.2024 · 14:09");

    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    app.get_by_label("Coinbase-Herkunft").click();
    app.run();
    assert_summary(&app, "Älteste Coinbase", "19.04.2024");
    assert_summary(&app, "Jüngste Coinbase", "19.04.2024");
    assert_eq!(app.query_all_by_label("14:09").count(), 2);
    app.get_by_label("Transaktionen nach UTC-Jahr");
}

#[test]
fn starts_without_an_online_mode_and_loads_examples_offline() {
    let mut app = app_harness(crate::create_app);
    let endpoint = "https://blockstream.info/api";
    app.get_by_label("Kein Online-Modus aktiv");
    assert!(app.state().preferences.route.is_none());
    assert!(app.state().configured_provider.is_none());
    assert!(app.state().address.is_empty());
    assert!(app.state().analysis.is_none());
    assert!(matches!(app.state().history_load, HistoryLoad::Idle));

    app.get_by_role_and_label(Role::Button, settings::TITLE)
        .click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::RadioButton, "Blockstream")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    app.get_by_label(endpoint);
    app.get_by_role_and_label(Role::RadioButton, DataProvider::OFFLINE_LABEL)
        .click();
    app.run();
    assert!(app.state().address.is_empty());
    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
    app.run();
    assert!(app.state().address.is_empty());

    assert!(
        app.get_by_label(START_ANALYSIS)
            .accesskit_node()
            .is_disabled()
    );
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    assert_eq!(app.state().address, example::ADDRESS);
    assert!(app.query_by_label("Ungültige Bitcoin-Adresse.").is_none());
    assert!(app.state().analysis.is_none());
    load_history(&mut app);
    app.get_by_label(ROOT_A);
    app.get_by_label(ROOT_B);

    select_provider(&mut app, "Blockstream");
    assert!(
        app.get_by_label(RESTART_ANALYSIS)
            .accesskit_node()
            .is_disabled()
    );
    app.get_by_label("Online-Modus in den Netzwerkeinstellungen wählen")
        .click();
    app.run();
    app.get_by_label("Externer Esplora-Anbieter über Tor")
        .click();
    app.run();
    app.get_by_label(settings::APPLY).click();
    app.run();
    submit_history(&mut app);
    app.run();
    app.get_by_label(privacy_notice::TITLE);
    app.get_by_label(endpoint);
    assert!(matches!(app.state().history_load, HistoryLoad::Idle));
}

#[test]
fn shows_offline_provider_and_settings_at_supported_window_sizes() {
    let mut app = example_harness();
    for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
        app.set_size(size);
        app.run();
        let title = app.get_by_label(APP_TITLE).rect();
        let settings = app.get_by_role_and_label(Role::Button, settings::TITLE);
        assert!(title.right() < settings.rect().left());
        assert!(title.y_range().intersects(settings.rect().y_range()));
        settings.click();
        app.run();

        let provider = app
            .get_by_role_and_label(Role::RadioButton, DataProvider::OFFLINE_LABEL)
            .rect();
        let done = app.get_by_role_and_label(Role::Button, settings::APPLY);
        assert!(provider.bottom() < done.rect().top());
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        assert!(viewport.contains_rect(provider.union(done.rect())));
        app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL);
        assert!(app.query_by_label(settings::API_URL).is_none());
        let explorer = app.get_by_role_and_label(Role::ComboBox, settings::BLOCK_EXPLORER);
        assert_eq!(
            explorer.accesskit_node().value().as_deref(),
            Some("mempool.space")
        );
        assert!(viewport.contains_rect(explorer.rect()));
        explorer.click();
        app.run();
        app.get_by_label("mempool.space").click();
        app.run();
        if size.x == 500.0 {
            app.key_press(egui::Key::Escape);
        } else {
            app.get_by_role_and_label(Role::Button, settings::APPLY)
                .click();
        }
        app.run();
        assert!(app.query_by_label(settings::APPLY).is_none());
        app.get_by_label("Offline-Beispieldaten  ·  Stichtag: Block 840’101");
        assert_eq!(
            app.state().preferences.block_explorer,
            BlockExplorer::MempoolSpace
        );
    }
}

#[test]
fn shows_why_example_data_has_no_explorer_link() {
    let mut app = example_harness();
    app.get_by_label(ROOT_A).click();
    app.run();
    app.get_by_label("Transaktion und Block").click();
    app.run();
    app.get_by_label("Für Beispieldaten ist kein Explorer-Link verfügbar.");
    for label in [
        "Transaktion in mempool.space öffnen",
        "Block in mempool.space öffnen",
    ] {
        assert!(app.query_by_role_and_label(Role::Link, label).is_none());
    }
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

#[test]
fn shows_mixed_spend_statuses_before_tracing() {
    struct MixedSpendHistory;

    impl AddressHistorySource for MixedSpendHistory {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            let mut history = ExampleSource::default().history(script, cutoff);
            history.outputs[0].metadata.history_spend_status = SpendStatus::Spent;
            history.outputs[1].metadata.value_sat = Some(312_510_000);
            history
        }
    }

    let mut app = build_app(MixedSpendHistory, example_inputs);
    app.set_size(vec2(DEFAULT_WINDOW_SIZE[0], 850.0));
    app.run();
    load_history(&mut app);
    for (root, status) in [(ROOT_A, "spent"), (ROOT_B, "unspent")] {
        let node = app.get_by_role_and_label(Role::Button, root);
        assert!(
            node.accesskit_node()
                .description()
                .is_some_and(|description| description
                    .lines()
                    .any(|line| line == format!("Ausgangs-Output · {status}")))
        );
    }
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    assert_row_value(&app, "Ausgabestatus am Stichtag (Block 840’101)", "spent");
    app.get_by_role_and_label(Role::Button, ROOT_B).click();
    app.run();
    assert_row_value(&app, "Ausgabestatus am Stichtag (Block 840’101)", "unspent");
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    assert_row_value(&app, "Ausgabestatus am Stichtag", "Teilweise ausgegeben");
    assert_row_value(&app, "Davon ausgegeben", "1");
    assert_row_value(&app, "Noch verfügbar (UXTOs)", "3,1251 BTC");
    assert!(app.query_by_label("Ausgabestatus unbekannt").is_none());
}

#[test]
fn updates_statistics_after_each_layer_and_marks_the_completed_analysis() {
    let mut app = example_harness();
    app.set_size(vec2(850.0, 850.0));
    app.run();
    assert!(app.query_by_label("Analyse-Statistik").is_none());
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let search = app.get_by_role_and_label(Role::Button, "Graphsuche").rect();
    let statistics = app.get_by_role_and_label(Role::Button, "Statistik");
    assert!(statistics.rect().left() >= search.right());
    assert_eq!(statistics.rect().center().y, search.center().y);
    statistics.click();
    app.run();
    let active_button = app.get_by_role_and_label(Role::Button, "Statistik").rect();
    assert!(app.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Rect(rect)
            if (rect.rect.center() - active_button.center()).length() < 1.0
                && rect.fill == theme::GRAPH_GUIDE
                && rect.stroke.color == theme::GRAPH_EDGE)
    }));
    let heading = app.get_by_label("Analyse-Statistik").rect();
    assert!(heading.left() > root.right());
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
    app.get_by_label("Vorläufig");
    assert_row_value(&app, "Historische Zahlungseingänge", "3,1248 BTC");
    assert_summary(&app, "Entdeckte Outputs", "2");
    assert_row_value(&app, "Transaktionsvorkommen", "1");
    assert_summary(&app, "Graphkanten", "0");
    assert!(app.query_by_label("Coinbase-Transaktionen").is_none());
    app.get_by_label("Coinbase-Herkunft").click();
    app.run();
    assert_row_value(&app, "Coinbase-Transaktionen", "0");
    assert!(app.query_by_label("Niedrigste Blockhöhe").is_none());
    assert!(app.query_by_label("Transaktionen nach UTC-Jahr").is_none());

    trace_layer(&mut app, FIRST_LAYER);
    app.get_by_label("Vorläufig");
    assert_summary(&app, "Entdeckte Outputs", "4");
    assert_row_value(&app, "Transaktionsvorkommen", "2");
    assert_summary(&app, "Graphkanten", "4");
    assert_row_value(&app, "Coinbase-Transaktionen", "0");
    assert!(app.query_by_label("Älteste Coinbase").is_none());
    assert!(app.query_by_label("Transaktionen nach UTC-Jahr").is_none());

    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_label("Vollständig");
    assert!(app.query_by_label("Vorläufig").is_none());
    assert_summary(&app, "Entdeckte Outputs", "5");
    assert_row_value(&app, "Transaktionsvorkommen", "3");
    assert_summary(&app, "Graphkanten", "6");
    assert_row_value(&app, "Coinbase-Outputs", "1");
    assert_row_value(&app, "Coinbase-Transaktionen", "1");
    assert_row_value(&app, "Coinbase-Blöcke", "1");
    assert_row_value(&app, "Niedrigste Blockhöhe", "840’000");
    assert_row_value(&app, "Höchste Blockhöhe", "840’000");
    assert_summary(&app, "Älteste Coinbase", "20.04.2024");
    assert_summary(&app, "Jüngste Coinbase", "20.04.2024");
    let reference = analysis(app.state()).started_at().into();
    let block_time = chrono::DateTime::from_timestamp(1_713_571_767, 0).unwrap();
    let age = super::output_format::age_at(block_time, reference);
    assert_eq!(app.query_all_by_label(&age).count(), 2);
    assert_row_value(&app, "Laufender Untersuchungs-Layer", "Keiner");
    assert_row_value(&app, "Tiefster erreichter Layer", "2");
    assert_row_value(&app, "2024", "1");
    assert_row_value(&app, "Ab Block 840’000", "1");

    app.get_by_label("Coinbase-Herkunft").click();
    app.run();
    assert!(app.query_by_label("2024").is_none());
    assert!(app.query_by_label("Älteste Coinbase").is_none());
    assert!(app.query_by_label("Ab Block 840’000").is_none());
    assert_row_value(&app, "Coinbase-Outputs", "1");
}

#[test]
fn switches_between_statistics_and_graph_in_the_compact_workspace() {
    let mut app = example_harness();
    app.set_size(vec2(500.0, 360.0));
    app.run();
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let search = app.get_by_role_and_label(Role::Button, "Graphsuche").rect();
    let toggle = app.get_by_role_and_label(Role::Button, "Statistik");
    assert_eq!(toggle.rect().center().y, search.center().y);
    toggle.click();
    app.run();
    app.get_by_label("Analyse-Statistik");
    assert_summary(&app, "Entdeckte Outputs", "2");
    app.get_by_role_and_label(Role::Button, "Schliessen")
        .click();
    app.run();
    assert!(app.query_by_label("Analyse-Statistik").is_none());
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
    trace_layer(&mut app, FIRST_LAYER);

    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    assert_summary(&app, "Entdeckte Outputs", "4");
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label("Analyse-Statistik").is_none());
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);

    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    let scroll_to_bottom = |app: &mut Harness<'_, ExplorerApp>| {
        app.hover_at(egui::pos2(250.0, 220.0));
        app.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -700.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        app.run();
    };
    scroll_to_bottom(&mut app);
    assert!(app.query_by_label("2024").is_none());
    app.get_by_label("Coinbase-Herkunft").click();
    app.run();
    assert_summary(&app, "Älteste Coinbase", "20.04.2024");
    assert_summary(&app, "Jüngste Coinbase", "20.04.2024");
    assert_row_value(&app, "Höchste Blockhöhe", "840’000");
    scroll_to_bottom(&mut app);
    assert_row_value(&app, "2024", "1");
    assert_row_value(&app, "Ab Block 840’000", "1");
}

#[test]
fn keeps_the_graph_interactive_and_resumes_a_cancelled_layer() {
    struct ControlledSource {
        started: mpsc::Sender<()>,
        release: Option<mpsc::Receiver<()>>,
        lookups: Arc<AtomicUsize>,
        example: ExampleSource,
    }

    impl Source for ControlledSource {
        fn inputs(&mut self, transaction: HistoricalTransaction) -> Option<Vec<OutPoint>> {
            self.lookups.fetch_add(1, Ordering::Relaxed);
            self.example.inputs(transaction)
        }

        fn resolve(
            &mut self,
            spending: HistoricalTransaction,
            input_index: usize,
            previous: OutPoint,
        ) -> Result<Output, OpenReason> {
            self.example.resolve(spending, input_index, previous)
        }

        fn resolve_cancellable(
            &mut self,
            spending: HistoricalTransaction,
            input_index: usize,
            previous: OutPoint,
            cancelled: &AtomicBool,
        ) -> Result<Output, OpenReason> {
            if input_index == 1
                && let Some(release) = self.release.take()
            {
                self.started.send(()).unwrap();
                let deadline = Instant::now() + WORKER_TIMEOUT;
                while !cancelled.load(Ordering::Relaxed) {
                    assert!(
                        Instant::now() < deadline,
                        "input lookup was never cancelled"
                    );
                    match release.recv_timeout(Duration::from_millis(5)) {
                        Ok(()) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("test ended early"),
                    }
                }
            }
            self.resolve(spending, input_index, previous)
        }
    }

    let (started, active) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let lookups = Arc::new(AtomicUsize::new(0));
    let mut app = build_app(
        ExampleSource::default(),
        single_source(ControlledSource {
            started,
            release: Some(wait),
            lookups: Arc::clone(&lookups),
            example: ExampleSource::default(),
        }),
    );
    load_history(&mut app);
    submit_layer(&mut app, FIRST_LAYER);
    active.recv_timeout(WORKER_TIMEOUT).unwrap();
    app.run();
    let bar = app.get_by_role_and_label(Role::ProgressIndicator, "Layer 0 wird untersucht …");
    assert_eq!(bar.accesskit_node().numeric_value(), Some(25.0));
    app.get_by_label("1 von 4 Inputs bearbeitet");
    assert!(app.query_by_label(FIRST_LAYER).is_none());
    assert_eq!(analysis(app.state()).graph().edges().count(), 0);
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    assert_row_value(&app, "Laufender Untersuchungs-Layer", "0");
    assert_summary(&app, "Graphkanten", "0");
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();

    let root = app.get_by_role_and_label(Role::Button, ROOT_A);
    let initial_width = root.rect().width();
    root.click();
    app.run();
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    app.get_by_role_and_label(Role::Button, "Vergrössern")
        .click();
    app.run();
    let zoomed = app
        .get_by_role_and_label(Role::Button, ROOT_A)
        .rect()
        .width();
    assert!(zoomed > initial_width);

    assert!(app.state().layer_trace.is_running());
    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
    app.step();
    finish_layer(&mut app);
    drop(release);

    let progress = app
        .state()
        .layer_worker
        .as_ref()
        .unwrap()
        .progress()
        .unwrap();
    assert_eq!(
        (progress.total, progress.processed, progress.unresolved),
        (Some(4), 2, 1)
    );
    assert_eq!(lookups.load(Ordering::Relaxed), 1);
    assert_eq!(
        analysis(app.state()).graph().edges().collect::<Vec<_>>(),
        [(0, 2)]
    );
    assert_eq!(analysis(app.state()).graph().next_layer(), Some(0));
    app.get_by_label(PREDECESSOR_A);
    assert!(app.query_by_label(PREDECESSOR_B).is_none());
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A)
            .rect()
            .width(),
        zoomed
    );

    trace_layer(&mut app, FIRST_LAYER);
    assert_eq!(lookups.load(Ordering::Relaxed), 2);
    assert_eq!(analysis(app.state()).graph().edges().count(), 4);
    app.get_by_label(SECOND_LAYER);
}

#[test]
fn updates_layer_progress_while_the_next_output_is_loading() {
    struct DelayedInputs {
        second_output: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
        first_output: bool,
        example: ExampleSource,
    }

    impl Source for DelayedInputs {
        fn inputs(&mut self, transaction: HistoricalTransaction) -> Option<Vec<OutPoint>> {
            if std::mem::replace(&mut self.first_output, false) {
                return None;
            }
            self.second_output.send(()).unwrap();
            self.release.recv_timeout(WORKER_TIMEOUT).unwrap();
            self.example.inputs(transaction)
        }

        fn resolve(
            &mut self,
            spending: HistoricalTransaction,
            input_index: usize,
            previous: OutPoint,
        ) -> Result<Output, OpenReason> {
            self.example.resolve(spending, input_index, previous)
        }
    }

    let (second_output, active) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let mut app = build_app(
        ExampleSource::default(),
        single_source(DelayedInputs {
            second_output,
            release: wait,
            first_output: true,
            example: ExampleSource::default(),
        }),
    );
    load_history(&mut app);
    submit_layer(&mut app, FIRST_LAYER);
    active.recv_timeout(WORKER_TIMEOUT).unwrap();
    app.run();
    let bar = app.get_by_role_and_label(Role::ProgressIndicator, "Layer 0 wird untersucht …");
    assert_eq!(bar.accesskit_node().numeric_value(), Some(50.0));
    let progress = "2 von 4 Inputs bearbeitet";
    app.get_by_label(progress);
    app.get_by_label("2 davon offen");
    assert_eq!(analysis(app.state()).graph().edges().count(), 0);

    release.send(()).unwrap();
    finish_layer(&mut app);
    assert!(app.query_by_label(progress).is_none());
    assert!(app.query_by_role(Role::ProgressIndicator).is_none());
    assert_eq!(analysis(app.state()).graph().edges().count(), 2);
    app.get_by_label(SECOND_LAYER);
}

fn analysis(app: &ExplorerApp) -> &Analysis {
    app.analysis.as_ref().unwrap()
}

#[test]
fn graph_search_aligns_with_the_toolbar_and_opens_a_single_hit_with_enter() {
    let mut app = example_harness();
    for size in [
        DEFAULT_WINDOW_SIZE.into(),
        vec2(850.0, 620.0),
        vec2(500.0, 360.0),
    ] {
        app.set_size(size);
        app.run();
        let search = app.get_by_role_and_label(Role::Button, "Graphsuche");
        let statistics = app.get_by_role_and_label(Role::Button, "Statistik").rect();
        let fit = app.get_by_role_and_label(Role::Button, "Einpassen").rect();
        let search_rect = search.rect();
        assert_eq!(search_rect.center().y, statistics.center().y);
        assert!((0.0..=10.0).contains(&(statistics.left() - search_rect.right())));
        assert!((0.0..=16.0).contains(&(statistics.right() - fit.right())));

        search.click();
        app.run();
        let field = app
            .get_by_role_and_label(Role::TextInput, "Adresse oder TXID")
            .rect();
        assert!(field.width() > 320.0);
        assert!((0.0..=16.0).contains(&(search_rect.right() - field.right())));
        assert!(field.left() > 0.0 && field.bottom() < size.y);
        app.key_press(egui::Key::Escape);
        app.run();
        assert!(
            app.query_by_role_and_label(Role::TextInput, "Adresse oder TXID")
                .is_none()
        );
    }

    trace_layer(&mut app, FIRST_LAYER);
    trace_layer(&mut app, SECOND_LAYER);
    let coinbase = analysis(app.state())
        .graph()
        .nodes()
        .iter()
        .find(|node| node.output.coinbase)
        .unwrap();
    let txid = hex::encode(coinbase.output.txid);
    app.get_by_role_and_label(Role::Button, "Graphsuche")
        .click();
    app.run();
    app.event(egui::Event::Text(txid));
    app.run();
    app.get_by_label("1 Treffer");
    app.key_press(egui::Key::Enter);
    app.run();
    assert!(app.query_by_label("1 Treffer").is_none());
    app.get_by_role_and_label(Role::Button, COINBASE);
}

#[test]
fn graph_search_finds_new_outputs_and_jumps_to_a_result_at_the_current_zoom() {
    let mut full_graph = example::graph();
    let mut source = ExampleSource::default();
    full_graph.trace_layer(0, &mut source);
    full_graph.trace_layer(1, &mut source);
    let coinbase = full_graph
        .nodes()
        .iter()
        .find(|node| node.output.coinbase)
        .unwrap();
    let address = coinbase.output.metadata.address().unwrap().to_string();

    let mut app = example_harness();
    app.set_size(vec2(500.0, 360.0));
    app.run();
    let search = app.get_by_role_and_label(Role::Button, "Graphsuche");
    search.click();
    app.run();
    app.event(egui::Event::Text(address));
    app.run();
    app.get_by_label("Keine Treffer im geladenen Graphen.");
    app.key_press(egui::Key::Escape);
    app.run();

    trace_layer(&mut app, FIRST_LAYER);
    trace_layer(&mut app, SECOND_LAYER);
    assert!(
        app.query_by_role_and_label(Role::Button, COINBASE)
            .is_none()
    );
    let zoom = app.get_by_label("100 %").rect();
    app.get_by_role_and_label(Role::Button, "Graphsuche")
        .click();
    app.run();
    app.get_by_label("2 Treffer");
    app.get_by_label("Output #0 · Block 840’100 · Position 1");
    app.get_by_label("Output #0 · Block 840’000 · Position 0")
        .click();
    app.run();
    assert!(app.query_by_label("2 Treffer").is_none());
    app.get_by_role_and_label(Role::Button, COINBASE);
    assert_eq!(app.get_by_label("100 %").rect(), zoom);
    app.get_by_label("Details").click();
    app.run();
    app.get_by_label("Output #0 von 1  ·  Layer 2");
}

#[test]
fn layer_filter_changes_only_the_rendered_graph() {
    let mut reference = example_harness();
    trace_layer(&mut reference, FIRST_LAYER);
    trace_layer(&mut reference, SECOND_LAYER);
    let reference = analysis(reference.state());

    let mut app = example_harness();
    app.set_size(DEFAULT_WINDOW_SIZE.into());
    app.run();
    trace_layer(&mut app, FIRST_LAYER);
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let predecessor = app
        .get_by_role_and_label(Role::Button, PREDECESSOR_A)
        .rect();
    let group_caption = format!(
        "TXID {}",
        output_format::short_txid(analysis(app.state()).graph().nodes()[2].output.txid)
    );
    app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
        .click();
    app.run();
    assert!(paints(&app, &group_caption));
    assert_eq!(painted_graph_edges(&app), 4);

    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 1").click();
    app.run();
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label("Sichtbare Layer").is_none());
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
    assert!(app.query_by_label(PREDECESSOR_A).is_none());
    assert!(app.query_by_label(PREDECESSOR_B).is_none());
    assert!(!paints(&app, &group_caption));
    assert!(!paints(&app, "Layer 1"));
    assert_eq!(painted_graph_edges(&app), 0);

    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_role_and_label(Role::Button, COINBASE);
    assert!(app.query_by_label(PREDECESSOR_A).is_none());
    assert_eq!(painted_graph_edges(&app), 0);
    let filtered = analysis(app.state());
    assert_eq!(filtered.statistics(), reference.statistics());
    assert_eq!(
        filtered.graph().edges().collect::<Vec<_>>(),
        reference.graph().edges().collect::<Vec<_>>()
    );
    for index in 0..reference.graph().nodes().len() {
        assert_eq!(
            filtered.graph().path_statistics(index),
            reference.graph().path_statistics(index)
        );
    }
    assert!(filtered.graph().paths_complete());

    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 0").click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 2").click();
    app.run();
    app.get_by_label("Alle Layer sind ausgeblendet.");
    assert!(app.query_by_label(ROOT_A).is_none());
    assert!(app.query_by_label(COINBASE).is_none());
    app.get_by_role_and_label(Role::Button, "Alle Layer anzeigen")
        .click();
    app.run();
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
    assert_eq!(
        app.get_by_role_and_label(Role::Button, PREDECESSOR_A)
            .rect(),
        predecessor
    );
    assert!(paints(&app, &group_caption));
    assert_eq!(painted_graph_edges(&app), 6);

    app.get_by_role_and_label(Role::CheckBox, "Layer 0").click();
    app.run();
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label(ROOT_A).is_none());
    load_history(&mut app);
    app.get_by_role_and_label(Role::Button, ROOT_A);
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
fn highlights_only_visible_shared_ancestors_through_layer_steps() {
    const TOGGLE: &str = "Gemeinsame Vorfahren hervorheben";
    const HIGHLIGHTED_SUFFIX: &str = " · Gemeinsamer Vorfahr";
    let mut app = example_harness();
    for size in [
        DEFAULT_WINDOW_SIZE.into(),
        vec2(1070.0, 620.0),
        vec2(850.0, 620.0),
        vec2(500.0, 360.0),
    ] {
        app.set_size(size);
        app.run();
        let highlight = app.get_by_role_and_label(Role::Button, TOGGLE).rect();
        let filter = app
            .get_by_role_and_label(Role::Button, "Layer filtern")
            .rect();
        let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
        assert!(highlight.left() >= 0.0 && highlight.right() < filter.left());
        assert_eq!(highlight.center().y, filter.center().y);
        assert!(highlight.bottom() < root.top());
    }
    app.set_size(DEFAULT_WINDOW_SIZE.into());
    app.run();

    let highlighted_fills = |app: &Harness<'_, ExplorerApp>| {
        app.output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if [
                        theme::SHARED_ANCESTOR_SURFACE,
                        theme::SHARED_ROOT_SURFACE,
                        theme::SHARED_COINBASE_SURFACE,
                    ]
                    .contains(&rect.fill) =>
                {
                    Some(rect.fill)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(highlighted_fills(&app).is_empty());
    let toggle = app.get_by_role_and_label(Role::Button, TOGGLE);
    assert_eq!(
        toggle.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    toggle.click();
    app.run();
    assert!(highlighted_fills(&app).is_empty());
    assert_eq!(
        app.get_by_role_and_label(Role::Button, TOGGLE)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );

    trace_layer(&mut app, FIRST_LAYER);
    let predecessor_labels =
        [PREDECESSOR_A, PREDECESSOR_B].map(|label| format!("{label}{HIGHLIGHTED_SUFFIX}"));
    for label in &predecessor_labels {
        app.get_by_role_and_label(Role::Button, label.as_str());
    }
    assert_eq!(highlighted_fills(&app), [theme::SHARED_ANCESTOR_SURFACE; 2]);
    assert!(!paints(&app, "Gemeinsamer Vorfahr"));

    trace_layer(&mut app, SECOND_LAYER);
    let coinbase_label = format!("{COINBASE}{HIGHLIGHTED_SUFFIX}");
    app.get_by_role_and_label(Role::Button, coinbase_label.as_str())
        .click();
    app.run();
    let coinbase_rect = app
        .get_by_role_and_label(Role::Button, coinbase_label.as_str())
        .rect();
    let zoom = app.get_by_label("100 %").rect();
    let statistics = *analysis(app.state()).statistics();
    let expected_fills = [
        theme::SHARED_ANCESTOR_SURFACE,
        theme::SHARED_ANCESTOR_SURFACE,
        theme::SHARED_COINBASE_SURFACE,
    ];
    assert_eq!(highlighted_fills(&app), expected_fills);
    assert_eq!(painted_graph_edges(&app), 6);

    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 1").click();
    app.run();
    assert_eq!(highlighted_fills(&app), [theme::SHARED_COINBASE_SURFACE]);
    assert_eq!(
        app.get_by_role_and_label(Role::Button, coinbase_label.as_str())
            .rect(),
        coinbase_rect
    );
    app.get_by_role_and_label(Role::Button, "Alle Layer anzeigen")
        .click();
    app.run();
    app.key_press(egui::Key::Escape);
    app.run();
    assert_eq!(highlighted_fills(&app), expected_fills);

    app.get_by_role_and_label(Role::Button, TOGGLE).click();
    app.run();
    let coinbase = app.get_by_role_and_label(Role::Button, COINBASE);
    assert_eq!(coinbase.rect(), coinbase_rect);
    assert_eq!(
        coinbase.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    assert_eq!(app.get_by_label("100 %").rect(), zoom);
    assert!(highlighted_fills(&app).is_empty());
    assert_eq!(painted_graph_edges(&app), 6);
    assert_eq!(analysis(app.state()).statistics(), &statistics);

    app.get_by_role_and_label(Role::Button, TOGGLE).click();
    app.run();
    load_history(&mut app);
    assert_eq!(
        app.get_by_role_and_label(Role::Button, TOGGLE)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::False)
    );
}

#[test]
fn graph_search_reveals_a_hidden_layer_at_the_current_zoom() {
    let mut app = example_harness();
    trace_layer(&mut app, FIRST_LAYER);
    trace_layer(&mut app, SECOND_LAYER);
    let txid = hex::encode(analysis(app.state()).graph().nodes()[4].output.txid);

    for size in [
        DEFAULT_WINDOW_SIZE.into(),
        vec2(850.0, 620.0),
        vec2(500.0, 360.0),
    ] {
        app.set_size(size);
        app.run();
        let filter = app.get_by_role_and_label(Role::Button, "Layer filtern");
        let search = app.get_by_role_and_label(Role::Button, "Graphsuche").rect();
        assert_eq!(filter.rect().center().y, search.center().y);
        assert!((0.0..=10.0).contains(&(search.left() - filter.rect().right())));
        filter.click();
        app.run();
        let heading = app.get_by_label("Sichtbare Layer").rect();
        assert!((180.0..=200.0).contains(&(search.left() - 8.0 - heading.left())));
        let reset = app
            .get_by_role_and_label(Role::Button, "Alle Layer anzeigen")
            .rect();
        assert!(reset.left() > 0.0 && reset.right() < size.x && reset.bottom() < size.y);
        app.key_press(egui::Key::Escape);
        app.run();
    }

    app.get_by_role_and_label(Role::Button, "Einpassen").click();
    app.run();
    let original_coinbase = app.get_by_role_and_label(Role::Button, COINBASE).rect();
    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 2").click();
    app.run();
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label(COINBASE).is_none());
    assert_eq!(
        app.get_by_role_and_label(Role::Button, "Layer filtern")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );

    app.get_by_role_and_label(Role::Button, "Graphsuche")
        .click();
    app.run();
    app.event(egui::Event::Text(txid));
    app.run();
    app.get_by_label("1 Treffer");
    app.key_press(egui::Key::Enter);
    app.run();
    let centered = app.get_by_role_and_label(Role::Button, COINBASE).rect();
    assert_ne!(centered.center(), original_coinbase.center());
    assert!((centered.width() - original_coinbase.width()).abs() < 1.0);
    assert!((centered.height() - original_coinbase.height()).abs() < 1.0);
    assert_eq!(
        app.get_by_role_and_label(Role::Button, "Layer filtern")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::False)
    );
}

#[test]
fn tracing_layers_preserves_selection_and_visible_layout() {
    let mut app = example_harness();
    app.get_by_role_and_label(Role::Label, APP_TITLE);
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    app.get_by_label(ROOT_B);
    assert!(app.query_by_label(PREDECESSOR_A).is_none());
    assert!(
        app.query_by_role_and_label(Role::Button, COINBASE)
            .is_none()
    );
    assert_eq!(analysis(app.state()).graph().edges().count(), 0);

    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    app.get_by_label("Transaktion und Block").click();
    app.run();
    app.get_by_label(&hex::encode(
        analysis(app.state()).graph().nodes()[0].output.txid,
    ));

    trace_layer(&mut app, FIRST_LAYER);
    let shared = app.get_by_label(PREDECESSOR_A).rect();
    app.get_by_label(PREDECESSOR_B);
    assert!(
        app.query_by_role_and_label(Role::Button, COINBASE)
            .is_none()
    );
    let state = analysis(app.state());
    assert_eq!(state.graph().next_layer(), Some(1));
    assert_eq!(
        state.graph().edges().collect::<Vec<_>>(),
        [(0, 2), (0, 3), (1, 2), (1, 3)]
    );
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);

    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_role_and_label(Role::Button, COINBASE);
    assert_eq!(app.get_by_label(PREDECESSOR_A).rect(), shared);
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    let state = analysis(app.state());
    assert!(state.graph().paths_complete());
    assert_eq!(
        state.graph().edges().collect::<Vec<_>>(),
        [(0, 2), (0, 3), (1, 2), (1, 3), (2, 4), (3, 4)]
    );
}

#[test]
fn offers_an_explicit_retry_for_a_layer_with_ambiguous_inputs() {
    struct AmbiguousSource {
        ambiguous: Arc<AtomicBool>,
        example: ExampleSource,
    }

    impl Source for AmbiguousSource {
        fn inputs(&mut self, transaction: HistoricalTransaction) -> Option<Vec<OutPoint>> {
            self.example.inputs(transaction)
        }

        fn resolve(
            &mut self,
            spending: HistoricalTransaction,
            input_index: usize,
            previous: OutPoint,
        ) -> Result<Output, OpenReason> {
            if self.ambiguous.load(Ordering::Relaxed) && previous.index == 1 {
                Err(OpenReason::Ambiguous)
            } else {
                self.example.resolve(spending, input_index, previous)
            }
        }
    }

    let ambiguous = Arc::new(AtomicBool::new(true));
    let mut app = build_app(
        ExampleSource::default(),
        single_source(AmbiguousSource {
            ambiguous: Arc::clone(&ambiguous),
            example: ExampleSource::default(),
        }),
    );
    load_history(&mut app);
    trace_layer(&mut app, FIRST_LAYER);
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    app.get_by_label("Transaktion und Block").click();
    app.run();
    assert_row_value(&app, "Tatsächliche Transaktions-Inputs", "2");
    assert_row_value(&app, "Kanten zu Vorgänger-Outputs", "1");
    assert_row_value(&app, "Anliegende Graphkanten gesamt", "1");
    app.get_by_label("1 von 2 Inputs aufgelöst");
    app.get_by_label("Input 1 · mehrdeutig");
    let previous = analysis(app.state()).graph().nodes()[0].inputs().unwrap()[1].previous;
    app.get_by_label(&format!("{}:1", hex::encode(previous.txid)));
    assert!(app.query_by_label(PREDECESSOR_B).is_none());

    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_role_and_label(Role::Button, COINBASE);
    assert!(!analysis(app.state()).graph().paths_complete());

    ambiguous.store(false, Ordering::Relaxed);
    app.get_by_label("Offene Layer").click();
    app.run();
    trace_layer(&mut app, "Layer 0 untersuchen");
    app.get_by_label(PREDECESSOR_B);
    assert_eq!(analysis(app.state()).graph().next_layer(), Some(1));
}

#[test]
fn canvas_preserves_pan_and_cursor_centered_zoom_when_extending() {
    let mut app = example_harness();
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let start = root.center() + vec2(0.0, 42.0);
    let shift = vec2(28.0, 22.0);
    app.hover_at(start - vec2(85.0, 12.0));
    app.run();
    app.hover_at(start);
    app.drag_at(start);
    app.run();
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
    app.hover_at(start + shift);
    app.run();
    app.drop_at(start + shift);
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A).rect(),
        root.translate(shift)
    );

    let center = root.center() + shift;
    app.hover_at(center);
    app.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    app.run();
    let zoomed = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    assert!(zoomed.width() > root.width());
    assert!(zoomed.center().distance(center) < 0.01);

    trace_layer(&mut app, FIRST_LAYER);
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A).rect(),
        zoomed
    );
}

#[test]
fn minimap_toggle_is_on_by_default_and_keeps_its_setting_between_runs() {
    const TOGGLE: &str = "Minimap anzeigen";
    const MAP: &str = "Graphübersicht";
    let mut app = example_harness();
    for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
        app.set_size(size);
        app.run();
        let map = app.get_by_role_and_label(Role::Button, MAP).rect();
        let toggle = app.get_by_role_and_label(Role::Button, TOGGLE);
        let toggle_rect = toggle.rect();
        let zoom = app
            .get_by_role_and_label(Role::Button, "Verkleinern")
            .rect();
        assert_eq!(
            toggle.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        assert_eq!(toggle_rect.center().y, zoom.center().y);
        assert!(toggle_rect.right() < zoom.left());
        assert!(!map.intersects(toggle_rect.union(zoom)));

        app.get_by_role_and_label(Role::Button, ROOT_A).click();
        app.run();
        let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
        app.get_by_role_and_label(Role::Button, TOGGLE).click();
        app.run();
        assert!(app.query_by_role_and_label(Role::Button, MAP).is_none());
        let toggle = app.get_by_role_and_label(Role::Button, TOGGLE);
        assert_eq!(
            toggle.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::False)
        );
        assert_eq!(toggle.rect(), toggle_rect);
        assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);
        assert_eq!(
            app.get_by_role_and_label(Role::Button, ROOT_A)
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        app.get_by_role_and_label(Role::Button, TOGGLE).focus();
        app.run();
        app.key_press(egui::Key::Space);
        app.run();
        assert_eq!(app.get_by_role_and_label(Role::Button, MAP).rect(), map);
    }

    app.get_by_role_and_label(Role::Button, TOGGLE).click();
    app.run();
    load_history(&mut app);
    assert!(app.query_by_role_and_label(Role::Button, MAP).is_none());
    assert_eq!(
        app.get_by_role_and_label(Role::Button, TOGGLE)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::False)
    );
}

#[test]
fn minimap_follows_the_camera_and_centers_an_offscreen_output() {
    struct WideHistory;

    impl AddressHistorySource for WideHistory {
        fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            let mut history = ExampleSource::default().history(script_pubkey, cutoff);
            let output = history.outputs[0].clone();
            history.outputs = (0..7)
                .map(|index| {
                    let mut output = output.clone();
                    output.id.index = index;
                    output.metadata.output_count = Some(7);
                    output
                })
                .collect();
            history
        }
    }

    const CENTER: &str = "bc1p0xlx…zk5jj0 · Output #3 · Block 840’101 · Position 1";
    const LAST: &str = "bc1p0xlx…zk5jj0 · Output #6 · Block 840’101 · Position 1";
    const MINIMAP: &str = "Graphübersicht";
    let mut app = build_app(WideHistory, example_inputs);
    load_history(&mut app);
    let panel = app.get_by_role_and_label(Role::Button, MINIMAP).rect();
    let map_graphics = |app: &Harness<'_, ExplorerApp>, color, stroke| {
        app.output()
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Rect(rect) = &shape.shape else {
                    return None;
                };
                let paint = if stroke { rect.stroke.color } else { rect.fill };
                (paint == color && panel.contains_rect(rect.rect)).then_some(rect.rect)
            })
            .collect::<Vec<_>>()
    };
    let viewport = |app: &Harness<'_, ExplorerApp>| {
        let frames = map_graphics(app, theme::ACCENT, true);
        frames[0]
    };
    let nodes = map_graphics(&app, theme::GRAPH_EDGE, false);
    assert_eq!(nodes.len(), 7);
    let initial = viewport(&app);
    assert!(initial.width() < nodes.last().unwrap().right() - nodes[0].left());
    assert!(app.query_by_role_and_label(Role::Button, LAST).is_none());

    app.get_by_role_and_label(Role::Button, CENTER).click();
    app.run();
    let center = app
        .get_by_role_and_label(Role::Button, CENTER)
        .rect()
        .center();
    let start = center + vec2(0.0, 48.0);
    app.hover_at(start);
    app.run();
    app.drag_at(start);
    app.run();
    let end = start + vec2(60.0, 0.0);
    app.hover_at(end);
    app.run();
    app.drop_at(end);
    app.run();
    let panned = viewport(&app);
    assert!(panned.center().x < initial.center().x);

    app.get_by_role_and_label(Role::Button, "Vergrössern")
        .click();
    app.run();
    assert!(viewport(&app).width() < panned.width());
    app.get_by_label("125 %");

    let target = nodes.last().unwrap().center();
    app.hover_at(target);
    app.run();
    app.drag_at(target);
    app.run();
    app.drop_at(target);
    app.run();
    let last = app.get_by_role_and_label(Role::Button, LAST).rect();
    assert!((last.center().x - center.x).abs() < 1.0);
    assert!(viewport(&app).center().x > initial.center().x);
    app.get_by_label("125 %");
    app.get_by_label("Output #3 von 7  ·  Layer 0");

    app.get_by_role_and_label(Role::Button, "Einpassen").click();
    app.run();
    let fitted = viewport(&app);
    assert!(fitted.contains_rect(nodes[0].union(*nodes.last().unwrap())));
    app.get_by_role_and_label(Role::Button, LAST);
    app.get_by_label("Output #3 von 7  ·  Layer 0");

    app.set_size(vec2(500.0, 360.0));
    app.run();
    let compact_map = app.get_by_role_and_label(Role::Button, MINIMAP).rect();
    let compact_fit = app.get_by_role_and_label(Role::Button, "Einpassen").rect();
    assert!(!compact_map.intersects(compact_fit));
    assert!(
        egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0))
            .contains_rect(compact_map.union(compact_fit))
    );
}

#[test]
fn fit_recovers_the_graph_after_zooming_and_keeps_selected_output() {
    let mut app = example_harness();
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let zoom_in = app.get_by_role_and_label(Role::Button, "Vergrössern");
    let zoom_in_rect = zoom_in.rect();
    zoom_in.click();
    app.run();
    assert!(
        app.get_by_role_and_label(Role::Button, ROOT_A)
            .rect()
            .width()
            > root.width()
    );
    app.get_by_role_and_label(Role::Button, "Verkleinern")
        .click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A)
            .rect()
            .width(),
        root.width()
    );
    let fit = app.get_by_role_and_label(Role::Button, "Einpassen");
    let fit_rect = fit.rect();
    assert!(zoom_in_rect.right() < fit_rect.left());
    assert_eq!(zoom_in_rect.bottom(), fit_rect.bottom());
    assert!(fit_rect.right() < app.get_by_label("Output-Details").rect().left());
    assert!(fit_rect.bottom() > 550.0);

    app.hover_at(fit_rect.center());
    app.run();
    app.drag_at(fit_rect.center());
    app.run();
    app.hover_at(fit_rect.center() - vec2(30.0, 30.0));
    app.run();
    app.drop_at(fit_rect.center() - vec2(30.0, 30.0));
    app.run();
    assert_eq!(app.get_by_role_and_label(Role::Button, ROOT_A).rect(), root);

    app.get_by_role_and_label(Role::Button, "Vergrössern")
        .click();
    app.run();
    let fit = app.get_by_role_and_label(Role::Button, "Einpassen");
    assert_eq!(fit.rect(), fit_rect);
    fit.click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A)
            .rect()
            .size(),
        root.size()
    );
    app.get_by_label("Output #0 von 2  ·  Layer 0");
}

#[test]
fn invalid_address_preserves_the_loaded_analysis() {
    let mut app = example_harness();
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    app.get_by_role_and_label(egui::accesskit::Role::TextInput, "Mainnet-Adresse")
        .click();
    app.run();
    app.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    app.event(egui::Event::Text("invalid".to_owned()));
    app.run();
    app.key_press(egui::Key::Enter);
    app.run();
    app.get_by_label("Ungültige Bitcoin-Adresse.");
    assert!(app.query_by_label(restart_notice::WARNING).is_none());
    app.get_by_label("Angezeigte Analyse");
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert_eq!(analysis(app.state()).address(), example::ADDRESS);
}

#[test]
fn narrow_workspace_opens_output_details_on_demand() {
    let mut app = example_harness();
    app.set_size(vec2(500.0, 360.0));
    app.run();
    let fit = app.get_by_role_and_label(Role::Button, "Einpassen").rect();
    assert!((460.0..500.0).contains(&fit.right()));
    assert!((320.0..360.0).contains(&fit.bottom()));
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    assert!(app.query_by_label("Output-Details").is_none());
    app.get_by_label("Details").click();
    app.run();
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert_summary(&app, "bc1p0xlx…zk5jj0", "Taproot (P2TR)");
    let title = app.get_by_label("Output-Details").rect();
    let close = app.get_by_role_and_label(Role::Button, "Schliessen").rect();
    assert!(close.left() > title.right() && title.y_range().contains(close.center().y));
    assert!(paints(&app, "1,5 BTC"));
    app.get_by_label("Schliessen").click();
    app.run();
    assert!(app.query_by_label("Output-Details").is_none());
}

fn paints(app: &Harness<'_, ExplorerApp>, label: &str) -> bool {
    app.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Text(text)
            if text.galley.job.text == label
                && clipped.clip_rect.contains_rect(text.visual_bounding_rect()))
    })
}

#[test]
fn grouping_is_optional_and_preserves_independent_output_selection() {
    let mut app = example_harness();
    app.set_size(DEFAULT_WINDOW_SIZE.into());
    app.run();
    let first = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let second = app.get_by_role_and_label(Role::Button, ROOT_B).rect();
    let graph = analysis(app.state()).graph();
    let caption = format!(
        "TXID {}",
        output_format::short_txid(graph.nodes()[0].output.txid)
    );
    assert!(!paints(&app, &caption));
    app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
        .click();
    app.run();
    assert!(paints(&app, &caption));
    assert_eq!(
        app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A).rect(),
        first
    );
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_B).rect(),
        second
    );
    for (label, index) in [(ROOT_A, 0), (ROOT_B, 1)] {
        app.get_by_role_and_label(Role::Button, label).click();
        app.run();
        app.get_by_label(&format!("Output #{index} von 2  ·  Layer 0"));
    }
    app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
        .click();
    app.run();
    assert!(!paints(&app, &caption));
    app.get_by_label("Output #1 von 2  ·  Layer 0");
}

#[test]
fn floating_group_toggle_is_disabled_until_a_visible_layer_has_a_group() {
    struct SingleOutputHistory;

    impl AddressHistorySource for SingleOutputHistory {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            let mut history = ExampleSource::default().history(script, cutoff);
            history.outputs.truncate(1);
            history
        }
    }

    let mut app = build_app(SingleOutputHistory, example_inputs);
    load_history(&mut app);
    for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
        app.set_size(size);
        app.run();
        let grouping = app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS);
        let minimap = app.get_by_role_and_label(Role::Button, "Minimap anzeigen");
        let root = app.get_by_role_and_label(Role::Button, ROOT_A);
        assert!(grouping.accesskit_node().is_disabled());
        assert_eq!(grouping.rect().center().y, minimap.rect().center().y);
        assert!(grouping.rect().right() < root.rect().center().x);
        assert!(grouping.rect().top() > root.rect().top());
        grouping.click();
        app.run();
        assert_eq!(
            app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::False)
        );
    }

    trace_layer(&mut app, FIRST_LAYER);
    assert!(
        !app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
            .accesskit_node()
            .is_disabled()
    );
    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 1").click();
    app.run();
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(
        app.get_by_role_and_label(Role::Button, GROUP_TRANSACTIONS)
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn output_details_expose_sections_counts_and_known_paths() {
    let mut app = example_harness();
    app.set_size(vec2(DEFAULT_WINDOW_SIZE[0], 1100.0));
    app.run();
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    assert_summary(&app, "bc1p0xlx…zk5jj0", "Taproot (P2TR)");
    app.get_by_label("Ausgabestatus am Stichtag (Block 840’101)");
    app.get_by_label("unspent");
    for layer in [FIRST_LAYER, SECOND_LAYER] {
        trace_layer(&mut app, layer);
    }
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    for section in [
        "Output-Eigenschaften",
        "Transaktion und Block",
        "Untersuchungsstatus",
        "Abstammungspfade",
        "Technische Details",
    ] {
        app.get_by_label(section);
    }
    app.get_by_label("Untersucht");
    app.get_by_label("unspent");
    assert_row_value(&app, "Bekannte Pfade", "1");
    assert_row_value(&app, "Kürzester Pfad", "0 Schritte");
    let copy = app.get_by_role_and_label(Role::Button, "Bitcoin-Adresse kopieren");
    assert!(copy.rect().left() > app.get_by_label("Bitcoin-Adresse").rect().right());
    copy.click();
    app.step();
    assert!(app.output().platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text == example::ADDRESS)
    ));
    app.get_by_label("Transaktion und Block").click();
    app.run();
    assert_row_value(&app, "Tatsächliche Transaktions-Inputs", "2");
    app.get_by_role_and_label(Role::Button, PREDECESSOR_A)
        .click();
    app.run();
    assert_summary(&app, "bc1qft5p…2gp3gp", "Native SegWit (P2WSH)");
    assert_row_value(&app, "Tatsächliche Transaktions-Inputs", "1");
    assert_row_value(&app, "Kanten zu Vorgänger-Outputs", "1");
    assert_row_value(&app, "Anliegende Graphkanten gesamt", "3");
    app.get_by_label("Ausgabe belegt");
    app.get_by_role_and_label(Role::Button, COINBASE).click();
    app.run();
    assert_row_value(&app, "3,125 BTC", "312’500’000 Satoshis");
    assert_row_value(&app, "Kanten zu Vorgänger-Outputs", "0");
    assert_row_value(&app, "Anliegende Graphkanten gesamt", "2");
    app.get_by_label("Ausgabe belegt");
    assert_row_value(&app, "Bekannte Pfade", "4");
    assert_row_value(&app, "Kürzester Pfad", "2 Schritte");
    assert_row_value(&app, "Längster Pfad", "2 Schritte");
    assert_row_value(&app, "Erreichende Ausgangsknoten", "2");
    app.get_by_role_and_label(Role::Button, PREDECESSOR_B)
        .click();
    app.run();
    app.get_by_label("Skript 51");
    assert!(app.query_by_label("Unbekannter Typ").is_none());
    assert!(app.query_by_label("Taproot (P2TR)").is_none());
    assert!(app.query_by_label("Native SegWit (P2WSH)").is_none());
}

#[test]
fn node_labels_show_metadata_at_readable_zoom() {
    let mut app = example_harness();
    let root_caption = "Output #1 · 20.04.2024 16:59";
    assert!(paints(&app, root_caption));
    trace_layer(&mut app, FIRST_LAYER);
    trace_layer(&mut app, SECOND_LAYER);

    assert!(paints(&app, "bc1p0xlx…zk5jj0"));
    assert!(paints(&app, "Skript 51"));
    assert!(paints(&app, "1,5 BTC"));
    assert!(paints(&app, "Block 840’101"));
    assert!(paints(&app, "3,125 BTC"));
    assert!(paints(&app, "Block 840’000"));
    assert!(!paints(&app, "Gemeinsamer Vorfahr"));
    assert!(paints(&app, root_caption));
    assert!(paints(&app, "Output #0 · 20.04.2024 00:09"));

    app.get_by_role_and_label(Role::Button, "Verkleinern")
        .click();
    app.run();
    assert!(paints(&app, "bc1p0xlx…zk5jj0"));
    assert!(paints(&app, "Skript 51"));
    assert!(paints(&app, root_caption));
    assert!(!paints(&app, "3,125 BTC"));
}

#[test]
fn node_labels_fit_long_indices_and_mark_missing_block_times() {
    struct HistoryWithVariedOutputs;

    impl AddressHistorySource for HistoryWithVariedOutputs {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            let mut history = ExampleSource::default().history(script, cutoff);
            history.outputs[0].id.index = 10_000;
            history.outputs[1].metadata.block_time = None;
            history
        }
    }

    let mut app = build_app(HistoryWithVariedOutputs, example_inputs);
    load_history(&mut app);
    assert!(paints(&app, "Output #10’000 · 20.04.2024 16:59"));
    assert!(paints(&app, "Output #1 · Zeit unbekannt"));
}
