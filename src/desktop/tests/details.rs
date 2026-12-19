use super::*;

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
