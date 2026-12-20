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

fn pattern_harness(height: f32) -> Harness<'static, ExplorerApp> {
    let mut app = example_harness();
    app.set_size(vec2(2400.0, height));
    app.run();
    app.state_mut().address = example::PATTERN_ADDRESS.to_owned();
    app.run();
    load_history(&mut app);
    app
}

fn pattern_node_label(app: &Harness<'_, ExplorerApp>, index: usize) -> String {
    let output = &analysis(app.state()).graph().nodes()[index].output;
    format!(
        "{} · Output #{} · Block {} · Position {}",
        output_format::short_identity(output),
        output_format::number(output.id.index),
        output_format::number(output.block_height),
        output_format::number(output.id.transaction.position),
    )
}

#[test]
fn transaction_pattern_details_are_open_collapsible_and_follow_transaction_section() {
    let mut app = pattern_harness(1100.0);
    let labels: Vec<_> = (0..10)
        .map(|index| pattern_node_label(&app, index))
        .collect();
    app.get_by_role_and_label(Role::Button, &labels[1]).click();
    app.run();
    let transaction = app.get_by_label("Transaktion und Block").rect();
    let pattern = app.get_by_label("Transaktionsmuster").rect();
    assert!(pattern.top() > transaction.top());
    for label in [
        "Sammelzahlung",
        "2 Inputs → 11 Outputs insgesamt",
        "10 relevante Outputs",
        "Datenausgabe · 1 OP_RETURN-Output",
        "9 unterschiedliche Ausgabeskripte",
        "10 unterschiedliche Beträge",
        "Mögliche Erklärungen",
        "• Börsenauszahlung",
        "• Mining-Pool-Auszahlung",
    ] {
        app.get_by_label(label);
    }
    app.get_by_label("Transaktionsmuster").click();
    app.run();
    assert!(app.query_by_label("10 relevante Outputs").is_none());
    app.get_by_label("Transaktionsmuster").click();
    app.run();
    app.get_by_label("10 relevante Outputs");

    app.get_by_role_and_label(Role::Button, &labels[3]).click();
    app.run();
    app.get_by_label("Kleine Konsolidierung");
    app.get_by_label("Mögliche Erklärungen");
    app.get_by_label("• Zusammenführung kleiner Guthaben");
    app.get_by_label("• Zahlung ohne Wechselgeld");

    app.get_by_role_and_label(Role::Button, &labels[7]).click();
    app.run();
    app.get_by_label("5 Outputs mit je 0,001 BTC");
    app.get_by_label("• CoinJoin");
    app.get_by_role_and_label(Role::Button, &labels[9]).click();
    app.run();
    app.get_by_label("Datenausgabe");
    app.get_by_label("1 OP_RETURN-Output");
    app.get_by_label("• Verankerung von Daten");
}

#[test]
fn ordinary_output_details_show_patterns_without_explanations() {
    struct SingleTransferHistory;

    impl AddressHistorySource for SingleTransferHistory {
        fn history(&mut self, script: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            let mut history = ExampleSource::default().history(script, cutoff);
            let output = &mut history.outputs[0];
            let tx_output = bitcoin::TxOut {
                value: bitcoin::Amount::from_sat(output.metadata.value_sat.unwrap()),
                script_pubkey: output.metadata.script_pubkey.clone().unwrap(),
            };
            output.metadata.output_count = Some(1);
            output.metadata.transaction_pattern =
                bitcoin_genealogy_explorer::transaction_pattern::classify(false, 2, &[tx_output])
                    .map(Arc::new);
            history.outputs.truncate(1);
            history
        }
    }

    let mut single = build_app(SingleTransferHistory, example_inputs);
    load_history(&mut single);
    let mut standard = example_harness();
    for (app, kind, counts) in [
        (&mut single, "Einzelausgabe", "2 Inputs → 1 Output"),
        (&mut standard, "Standardzahlung", "2 Inputs → 2 Outputs"),
    ] {
        app.set_size(vec2(2400.0, 1100.0));
        app.run();
        app.get_by_role_and_label(Role::Button, ROOT_A).click();
        app.run();
        app.get_by_label("Transaktionsmuster");
        app.get_by_label(kind);
        app.get_by_label(counts);
        for text in [
            "Mögliche Erklärungen",
            "• Vollständige Überweisung",
            "• Exakte Zahlung",
            "• Wallet-Transfer",
            "• Zahlung mit Wechselgeld",
        ] {
            assert!(
                app.query_by_label(text).is_none(),
                "unexpected label: {text}"
            );
        }
    }
}

#[test]
fn transaction_pattern_details_are_available_in_narrow_dialog() {
    let mut app = pattern_harness(800.0);
    let label = pattern_node_label(&app, 1);
    app.get_by_role_and_label(Role::Button, &label).click();
    app.run();
    app.set_size(vec2(500.0, 360.0));
    app.run();
    app.get_by_label("Details").click();
    app.run();
    app.get_by_label("Output-Details");
    app.get_by_label("Transaktionsmuster");
    for label in [
        "Sammelzahlung",
        "2 Inputs → 11 Outputs insgesamt",
        "10 relevante Outputs",
        "Datenausgabe · 1 OP_RETURN-Output",
        "Mögliche Erklärungen",
        "• Börsenauszahlung",
        "• Mining-Pool-Auszahlung",
    ] {
        app.get_by_label(label);
    }
}

#[test]
fn transaction_pattern_hover_shows_no_popup_at_either_zoom() {
    let mut app = pattern_harness(800.0);
    let label = pattern_node_label(&app, 1);
    app.ctx
        .global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    app.hover_at(egui::pos2(950.0, 400.0));
    for factor in [0.9, 0.89 / 0.9] {
        app.event(egui::Event::Zoom(factor));
        app.run();
        let node = app.get_by_role_and_label(Role::Button, &label);
        assert!(
            node.accesskit_node()
                .description()
                .unwrap()
                .contains("Transaktionsmuster: Sammelzahlung")
        );
        let rect = node.rect();
        app.hover_at(rect.center());
        app.run();
        for text in [
            "Sammelzahlung",
            "2 Inputs → 11 Outputs insgesamt",
            "10 relevante Outputs",
            "Datenausgabe · 1 OP_RETURN-Output",
            "Mögliche Erklärungen",
            "• Börsenauszahlung",
        ] {
            assert!(!paints(&app, text), "unexpected tooltip text: {text}");
        }
        assert!(!app.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text)
                if text.galley.job.text.contains('\n') && text.galley.job.text.contains("Output #"))
        }));
        app.hover_at(egui::pos2(950.0, 400.0));
        app.run();
    }
}

#[test]
fn ordinary_output_hover_shows_no_popup_at_either_zoom() {
    let mut app = example_harness();
    app.set_size(vec2(2400.0, 800.0));
    app.ctx
        .global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    app.run();
    app.hover_at(egui::pos2(950.0, 400.0));
    for factor in [0.9, 0.89 / 0.9] {
        app.event(egui::Event::Zoom(factor));
        app.run();
        let rect = app.get_by_role_and_label(Role::Button, ROOT_A).rect();
        app.hover_at(rect.center());
        app.run();
        assert!(!paints(&app, "Transaktionsmuster"));
        assert!(!paints(&app, "Mögliche Erklärungen"));
        assert!(!paints(&app, "Sammelzahlung"));
        assert!(!app.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text)
                if text.galley.job.text.contains('\n') && text.galley.job.text.contains("Output #"))
        }));
        app.hover_at(egui::pos2(950.0, 400.0));
        app.run();
    }
}
