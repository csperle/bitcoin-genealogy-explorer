use super::*;

#[test]
fn switching_graph_selection_updates_both_nodes_in_the_click_frame() {
    let mut app = example_harness();
    app.get_by_role_and_label(Role::Button, ROOT_A).click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::Button, ROOT_A)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );

    app.get_by_role_and_label(Role::Button, ROOT_B).click();
    app.step();
    for (label, expected) in [
        (ROOT_A, egui::accesskit::Toggled::False),
        (ROOT_B, egui::accesskit::Toggled::True),
    ] {
        assert_eq!(
            app.get_by_role_and_label(Role::Button, label)
                .accesskit_node()
                .toggled(),
            Some(expected),
            "unexpected selection state for {label}"
        );
    }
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
    full_graph.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |_| {});
    full_graph.trace_layer_with_updates(1, &mut source, &AtomicBool::new(false), |_| {});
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
    app.get_by_label("Abstammungspfade vollständig");
    let visible = app.state().graph_view.visible_node_count();
    app.get_by_label(&format!(
        "Analyse abgeschlossen ({} Knoten)",
        output_format::number(visible)
    ));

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

    let snapshot = |graph: &bitcoin_genealogy_explorer::Ancestry| {
        let nodes = graph
            .nodes()
            .iter()
            .enumerate()
            .map(|(index, node)| {
                (
                    node.layer,
                    node.inspection.clone(),
                    node.output.metadata.transaction_pattern.clone(),
                    graph.path_statistics(index),
                )
            })
            .collect::<Vec<_>>();
        (nodes, graph.edges().collect::<Vec<_>>())
    };
    let graph = analysis(app.state()).graph();
    let before = snapshot(graph);
    assert!(
        graph
            .nodes()
            .iter()
            .any(|node| node.layer == 1 && node.output.metadata.transaction_pattern.is_some())
    );
    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 1").click();
    app.run();
    assert_eq!(snapshot(analysis(app.state()).graph()), before);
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

fn pattern_symbol_lines(app: &Harness<'_, ExplorerApp>, rect: egui::Rect, zoom: f32) -> usize {
    app.output()
        .shapes
        .iter()
        .filter(|clipped| {
            if let egui::Shape::LineSegment { points, stroke } = &clipped.shape {
                let within = |p: egui::Pos2| {
                    p.x >= rect.right() - 28.0 * zoom - 0.1
                        && p.x <= rect.right() - 8.0 * zoom + 0.1
                        && (p.y - (rect.center().y + 26.0 * zoom)).abs() <= 10.0 * zoom
                };
                stroke.color == theme::MUTED
                    && (stroke.width - 1.5 * zoom).abs() < 0.01
                    && points.iter().copied().all(within)
            } else {
                false
            }
        })
        .count()
}

#[test]
fn transaction_pattern_symbols_respect_zoom_and_keep_accessible_descriptions() {
    let mut app = example_harness();
    app.set_size(vec2(2400.0, 800.0));
    app.run();
    app.state_mut().address = example::PATTERN_ADDRESS.to_owned();
    load_history(&mut app);
    let labels: Vec<_> = analysis(app.state())
        .graph()
        .nodes()
        .iter()
        .map(|root| {
            format!(
                "{} · Output #{} · Block {} · Position {}",
                output_format::short_identity(&root.output),
                output_format::number(root.output.id.index),
                output_format::number(root.output.block_height),
                output_format::number(root.output.id.transaction.position),
            )
        })
        .collect();
    let patterns = [
        "Mehrfachzahlung",
        "Sammelzahlung",
        "Sammelzahlung",
        "Kleine Konsolidierung",
        "Konsolidierung",
        "Zahlung mit vielen Inputs",
        "Aufteilung",
        "Betragsgleiche Outputs",
        "Komplexe Transaktion",
        "Datenausgabe",
    ];
    assert_eq!(labels.len(), patterns.len());
    app.hover_at(egui::pos2(950.0, 400.0));
    for (zoom, factor) in [(0.9, 0.9), (0.89, 0.89 / 0.9)] {
        app.event(egui::Event::Zoom(factor));
        app.run();
        for (label, pattern) in labels.iter().zip(patterns) {
            let node = app.get_by_role_and_label(Role::Button, label.as_str());
            let rect = node.rect();
            assert!(
                node.accesskit_node()
                    .description()
                    .unwrap()
                    .ends_with(pattern)
            );
            assert!((rect.width() - 174.0 * zoom).abs() < 0.1);
            assert!((rect.height() - 82.0 * zoom).abs() < 0.1);
            let lines = pattern_symbol_lines(&app, rect, zoom);
            if zoom < 0.9 {
                assert_eq!(lines, 0, "unexpected symbol for {pattern}");
            } else {
                assert!(lines > 0, "missing symbol for {pattern}");
            }
        }
    }

    let mut ordinary = example_harness();
    ordinary.set_size(vec2(2400.0, 800.0));
    ordinary.hover_at(egui::pos2(950.0, 400.0));
    for (zoom, factor) in [(0.9, 0.9), (0.89, 0.89 / 0.9)] {
        ordinary.event(egui::Event::Zoom(factor));
        ordinary.run();
        for label in [ROOT_A, ROOT_B] {
            let node = ordinary.get_by_role_and_label(Role::Button, label);
            assert!(
                !node
                    .accesskit_node()
                    .description()
                    .unwrap()
                    .contains("Transaktionsmuster")
            );
            let rect = node.rect();
            assert!((rect.width() - 174.0 * zoom).abs() < 0.1);
            assert!((rect.height() - 82.0 * zoom).abs() < 0.1);
            assert_eq!(pattern_symbol_lines(&ordinary, rect, zoom), 0);
        }
    }
}

#[test]
fn status_counts_nodes_in_visible_layers() {
    let mut app = example_harness();
    let count = analysis(app.state()).graph().nodes().len();
    app.get_by_label(&format!(
        "Analyse gestartet ({} Knoten)",
        output_format::number(count)
    ));
    app.get_by_role_and_label(Role::Button, "Layer filtern")
        .click();
    app.run();
    app.get_by_role_and_label(Role::CheckBox, "Layer 0").click();
    app.run();
    app.get_by_label("Analyse gestartet (0 Knoten)");
    app.state_mut().session.layer_trace = LayerTrace::RouteChanged;
    app.run();
    app.get_by_label("Analyse gestartet (0 Knoten)");
    app.state_mut().session.layer_trace = LayerTrace::Unavailable;
    app.run();
    app.get_by_label("Datenquelle nicht verfügbar");
    app.state_mut().session.layer_trace = LayerTrace::Idle;
    app.run();
    app.get_by_label("Analyse gestartet (0 Knoten)");
    app.get_by_role_and_label(Role::Button, "Alle Layer anzeigen")
        .click();
    app.run();
    app.get_by_label(&format!(
        "Analyse gestartet ({} Knoten)",
        output_format::number(count)
    ));
}
