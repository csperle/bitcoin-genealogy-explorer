use super::*;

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
    assert_row_value(&app, "Noch verfügbar (UTXOs)", "3,1251 BTC");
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
