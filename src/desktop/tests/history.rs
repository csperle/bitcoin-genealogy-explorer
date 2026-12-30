use super::*;

#[test]
fn clicking_the_address_field_selects_the_entire_address() {
    let mut app = example_harness();
    assert!(!app.state().address.is_empty());

    for replacement in ["first replacement", "second replacement"] {
        app.get_by_role_and_label(Role::TextInput, "Mainnet-Adresse")
            .click();
        app.run();
        app.event(egui::Event::Paste(replacement.to_owned()));
        app.run();
        assert_eq!(app.state().address, replacement);
    }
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
        response: mpsc::Receiver<Result<ChainCutoff, HistoryError>>,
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
        fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryError> {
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
    assert!(matches!(
        app.state().session.history_load,
        HistoryLoad::Idle
    ));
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
    app.get_by_label("Analyse abgebrochen");
    assert!(app.query_by_label("Datenquelle nicht verfügbar").is_none());
    assert!(app.state().session.analysis.is_none());
    assert_eq!(history_calls.load(Ordering::Relaxed), 1);

    submit_history(&mut app);
    requests.recv_timeout(WORKER_TIMEOUT).unwrap();
    respond
        .send(Err(HistoryError::Unverifiable(
            HistoryIssue::InvalidResponse,
        )))
        .unwrap();
    wait_for_history(&mut app);
    app.get_by_label(
        "Stichtag konnte nicht ermittelt werden. Die Antwort der Quelle ist ungültig.",
    );
    assert!(app.state().session.analysis.is_none());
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
fn restarts_with_the_same_provider_after_the_history_worker_panicked() {
    struct PanicsOnce {
        panic_pending: bool,
    }

    impl AddressHistorySource for PanicsOnce {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            ExampleSource::default().history(script, cutoff)
        }
    }

    impl AnalysisHistorySource for PanicsOnce {
        fn latest_cutoff(&mut self, _cancelled: &AtomicBool) -> Result<ChainCutoff, HistoryError> {
            if std::mem::take(&mut self.panic_pending) {
                panic!("expected test panic in the history worker");
            }
            Ok(example::CUTOFF)
        }
    }

    let mut app = build_app_with_cutoff(
        PanicsOnce {
            panic_pending: true,
        },
        example_inputs,
    );

    submit_history(&mut app);
    wait_for_history(&mut app);
    assert!(matches!(
        app.state().session.history_load,
        HistoryLoad::Unavailable
    ));
    app.get_by_label("Die Historienabfrage ist nicht verfügbar.");
    app.get_by_label("Datenquelle nicht verfügbar");
    assert!(app.state().session.analysis.is_none());
    assert!(app.query_by_label(ROOT_A).is_none());
    assert!(app.query_by_label(ROOT_B).is_none());

    load_history(&mut app);
    app.get_by_role_and_label(Role::Button, ROOT_A);
    app.get_by_role_and_label(Role::Button, ROOT_B);
    assert!(
        app.query_by_label("Die Historienabfrage ist nicht verfügbar.")
            .is_none()
    );
    assert!(app.query_by_label("Datenquelle nicht verfügbar").is_none());
}

#[test]
fn route_change_clears_history_failures_only_for_route_bound_runs() {
    use super::super::{
        analysis_run::{AnalysisRun, AnalysisSession},
        run_types::{RouteId, RunId},
    };

    for (route, reset) in [(Some(RouteId(0)), true), (None, false)] {
        for failure in [
            HistoryLoad::Unavailable,
            HistoryLoad::CutoffFailed(HistoryError::Interrupted(HistoryIssue::Unavailable)),
        ] {
            let mut session = AnalysisSession::default();
            session.run = Some(AnalysisRun {
                id: RunId { sequence: 0, route },
                label: DataProvider::OFFLINE_LABEL.to_owned(),
                example: false,
            });
            session.history_load = failure;

            session.change_route();

            assert_eq!(matches!(session.history_load, HistoryLoad::Idle), reset);
            assert!(session.history_load.can_start());
        }
    }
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
    app.get_by_label("Analyse gestartet (0 Knoten)");
    assert!(!analysis(app.state()).is_complete());
    assert!(app.query_by_label("Keine historischen Treffer.").is_none());
    assert!(app.query_by_label(FIRST_LAYER).is_none());
    app.get_by_role_and_label(Role::Button, "Statistik").click();
    app.run();
    app.get_by_label("Vorläufig");
    assert_summary(&app, "Entdeckte Outputs", "0");

    *status.lock().unwrap() = HistoryStatus::CompleteAccordingToSource;
    load_history(&mut app);
    app.get_by_label("Keine historischen Treffer.");
    app.get_by_label("Analyse abgeschlossen (0 Knoten)");
    assert!(analysis(app.state()).is_complete());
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
    assert!(app.query_by_label(messages::RESTART_WARNING).is_none());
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
    app.get_by_label(messages::RESTART_WARNING);
    assert!(requests.try_recv().is_err());
    assert_eq!(analysis(app.state()).started_at(), initial_start);
    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
    app.run();
    assert!(app.query_by_label(messages::RESTART_WARNING).is_none());
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A).rect(),
        zoomed_rect
    );

    request_history(&mut app);
    app.run();
    app.get_by_label(messages::RESTART_WARNING);
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label(messages::RESTART_WARNING).is_none());
    assert_eq!(analysis(app.state()).started_at(), initial_start);
    assert!(!app.state().session.history_load.is_running());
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
    app.set_size(vec2(500.0, 360.0));
    app.run();
    request_history(&mut app);
    app.run();
    app.get_by_label(messages::RESTART_WARNING);
    app.get_by_label("Bisherige Adresse");
    app.get_by_label("Neue Analyse starten?")
        .parent()
        .unwrap()
        .get_by_label(example::ADDRESS);
    app.get_by_label("Neue Adresse");
    app.get_by_label(other_address);
    let confirm = app.get_by_role_and_label(Role::Button, messages::RESTART_ACTION);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0));
    assert!(viewport.contains_rect(confirm.rect()));
    confirm.click_button(egui::PointerButton::Middle);
    app.run();
    app.get_by_label(messages::RESTART_WARNING);
    assert!(requests.try_recv().is_err());
    app.get_by_role_and_label(Role::Button, messages::RESTART_ACTION)
        .click();
    app.run();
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
    assert!(app.query_by_label(messages::RESTART_WARNING).is_none());
    app.get_by_label("Angezeigte Analyse");
    app.get_by_label("Output #0 von 2  ·  Layer 0");
    assert_eq!(analysis(app.state()).address(), example::ADDRESS);
}
