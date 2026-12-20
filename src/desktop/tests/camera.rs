use super::*;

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
    let node_bounds = nodes[0].union(*nodes.last().unwrap());
    assert!(
        fitted.expand(0.01).contains_rect(node_bounds),
        "{fitted:?} should contain {node_bounds:?}"
    );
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
