use super::*;

#[test]
fn traces_one_node_without_selecting_it_or_tracing_its_sibling() {
    let mut app = example_harness();
    let action_a = format!("Inputs untersuchen · {ROOT_A}");
    let action_b = format!("Inputs untersuchen · {ROOT_B}");
    let root = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
    let action = app.get_by_role_and_label(Role::Button, &action_a);
    assert!(action.rect().top() >= root.bottom());
    action.click();
    app.step();
    finish_layer(&mut app);

    assert_eq!(
        analysis(app.state()).graph().edges().collect::<Vec<_>>(),
        [(0, 2), (0, 3)]
    );
    assert_eq!(analysis(app.state()).graph().next_layer(), Some(0));
    assert!(app.query_by_label("Output #0 von 2  ·  Layer 0").is_none());
    assert!(
        app.query_by_role_and_label(Role::Button, &action_a)
            .is_none()
    );
    app.get_by_role_and_label(Role::Button, &action_b);
    for predecessor in [PREDECESSOR_A, PREDECESSOR_B] {
        app.get_by_label(predecessor);
        app.get_by_role_and_label(Role::Button, &format!("Inputs untersuchen · {predecessor}"));
    }
    app.get_by_label(FIRST_LAYER);
    trace_layer(&mut app, FIRST_LAYER);
    assert_eq!(analysis(app.state()).graph().edges().count(), 4);
    trace_layer(&mut app, SECOND_LAYER);
    app.get_by_role_and_label(Role::Button, COINBASE);
    assert!(
        app.query_by_role_and_label(Role::Button, &format!("Inputs untersuchen · {COINBASE}"))
            .is_none()
    );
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
        fn inputs(
            &mut self,
            transaction: TransactionIdentity,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Vec<OutPoint>, OpenReason> {
            self.lookups.fetch_add(1, Ordering::Relaxed);
            self.example.inputs(transaction, cancelled, report_fetch)
        }

        fn resolve(
            &mut self,
            spending: TransactionIdentity,
            input_index: usize,
            previous: OutPoint,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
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
            self.example
                .resolve(spending, input_index, previous, cancelled, report_fetch)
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

    assert!(app.state().session.layer_trace.is_running());
    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
    app.step();
    finish_layer(&mut app);
    drop(release);

    let progress = app
        .state()
        .session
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
        fn inputs(
            &mut self,
            transaction: TransactionIdentity,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Vec<OutPoint>, OpenReason> {
            if std::mem::replace(&mut self.first_output, false) {
                return Err(OpenReason::Unavailable);
            }
            self.second_output.send(()).unwrap();
            self.release.recv_timeout(WORKER_TIMEOUT).unwrap();
            self.example.inputs(transaction, cancelled, report_fetch)
        }

        fn resolve(
            &mut self,
            spending: TransactionIdentity,
            input_index: usize,
            previous: OutPoint,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Output, OpenReason> {
            self.example
                .resolve(spending, input_index, previous, cancelled, report_fetch)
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
        fn inputs(
            &mut self,
            transaction: TransactionIdentity,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Vec<OutPoint>, OpenReason> {
            self.example.inputs(transaction, cancelled, report_fetch)
        }

        fn resolve(
            &mut self,
            spending: TransactionIdentity,
            input_index: usize,
            previous: OutPoint,
            cancelled: &AtomicBool,
            report_fetch: &mut dyn FnMut(bitcoin_genealogy_explorer::FetchPhase),
        ) -> Result<Output, OpenReason> {
            if self.ambiguous.load(Ordering::Relaxed) && previous.index == 1 {
                Err(OpenReason::Ambiguous)
            } else {
                self.example
                    .resolve(spending, input_index, previous, cancelled, report_fetch)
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
    app.get_by_role_and_label(Role::Button, &format!("Inputs untersuchen · {ROOT_A}"));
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
    app.get_by_role_and_label(Role::Button, &format!("Inputs untersuchen · {ROOT_A}"))
        .click();
    app.step();
    finish_layer(&mut app);
    assert_eq!(
        analysis(app.state()).graph().edges().collect::<Vec<_>>(),
        [(0, 2), (0, 4), (1, 2), (2, 3)]
    );
    app.get_by_role_and_label(Role::Button, &format!("Inputs untersuchen · {ROOT_B}"));
    app.get_by_label("Offene Layer").click();
    app.run();
    trace_layer(&mut app, "Layer 0 untersuchen");
    app.get_by_label(PREDECESSOR_B);
    assert_eq!(analysis(app.state()).graph().next_layer(), Some(1));
}
