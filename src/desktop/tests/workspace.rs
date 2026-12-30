use super::*;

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
fn starts_with_direct_blockstream_and_loads_examples_offline() {
    let mut app = app_harness(crate::create_app);
    let endpoint = "https://blockstream.info/api";
    app.get_by_label("Blockstream");
    assert_eq!(app.state().preferences.route, Some(HttpRoute::Direct));
    assert_eq!(
        app.state()
            .configured_provider
            .as_ref()
            .unwrap()
            .online_endpoint(),
        Some(endpoint)
    );
    assert!(app.state().address.is_empty());
    assert!(app.state().session.analysis.is_none());
    assert!(matches!(
        app.state().session.history_load,
        HistoryLoad::Idle
    ));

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
        !app.get_by_label(START_ANALYSIS)
            .accesskit_node()
            .is_disabled()
    );
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    assert_eq!(app.state().address, example::ADDRESS);
    assert!(app.query_by_label("Ungültige Bitcoin-Adresse.").is_none());
    assert!(app.state().session.analysis.is_none());
    load_history(&mut app);
    app.get_by_label(ROOT_A);
    app.get_by_label(ROOT_B);

    select_provider(&mut app, "Blockstream");
    submit_history(&mut app);
    app.run();
    app.get_by_label(messages::PRIVACY_TITLE);
    app.get_by_label(endpoint);
    assert!(matches!(
        app.state().session.history_load,
        HistoryLoad::Idle
    ));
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
        assert!(
            app.query_by_role_and_label(Role::RadioButton, CUSTOM_PROVIDER_LABEL)
                .is_none()
        );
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

#[test]
fn keeps_settings_usable_when_resizing_the_running_app() {
    let mut app = app_harness(crate::create_app);
    app.get_by_role_and_label(Role::Button, settings::TITLE)
        .click();
    app.run();
    app.get_by_role_and_label(Role::Button, settings::APPLY);

    let size = vec2(500.0, 360.0);
    app.set_size(size);
    app.run();
    let apply = app.get_by_role_and_label(Role::Button, settings::APPLY);
    assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(apply.rect()));
    apply.click();
    app.run();
    assert!(app.query_by_label(settings::APPLY).is_none());
}
