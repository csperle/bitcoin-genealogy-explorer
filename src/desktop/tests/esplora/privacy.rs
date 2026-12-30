use super::*;

#[test]
fn acknowledges_each_online_endpoint_before_its_first_request() {
    let responses = fixture();
    let tip = hex::encode(OLD_CUTOFF.hash);
    let response = |path: &str| {
        if path == "/blocks/tip/hash" {
            tip.as_bytes()
        } else {
            &responses[path]
        }
    };
    let first_paths = Mutex::new(Vec::new());
    let second_paths = Mutex::new(Vec::new());
    with_server(
        |path, stream| {
            first_paths.lock().unwrap().push(path.to_owned());
            reply(stream, response(path));
        },
        |first_url| {
            with_server(
                |path, stream| {
                    second_paths.lock().unwrap().push(path.to_owned());
                    reply(stream, response(path));
                },
                |second_url| {
                    let mut app = build_app_with_providers([
                        (
                            ProviderId::new("offline-example"),
                            Preset::Offline(Arc::new(DataProvider::offline_example())),
                        ),
                        (
                            ProviderId::new("provider-a"),
                            Preset::Esplora {
                                label: "Anbieter A".to_owned(),
                                url: first_url.to_owned(),
                            },
                        ),
                        (
                            ProviderId::new("provider-b"),
                            Preset::Esplora {
                                label: "Anbieter B".to_owned(),
                                url: second_url.to_owned(),
                            },
                        ),
                    ]);
                    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
                    app.set_size(vec2(500.0, 360.0));
                    app.run();
                    super::super::load_history(&mut app);
                    assert!(app.query_by_label(messages::PRIVACY_TITLE).is_none());
                    app.get_by_label(ROOT_A).click();
                    app.run();
                    let offline = Arc::clone(app.state().session.analysis.as_ref().unwrap());
                    select_provider(&mut app, "Anbieter A");
                    assert!(first_paths.lock().unwrap().is_empty());
                    super::request_history(&mut app);
                    app.run();
                    app.get_by_label(super::messages::RESTART_WARNING);
                    assert!(app.query_by_label(messages::PRIVACY_TITLE).is_none());
                    assert!(first_paths.lock().unwrap().is_empty());
                    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
                    app.run();
                    assert!(
                        app.query_by_label(super::messages::RESTART_WARNING)
                            .is_none()
                    );
                    assert!(first_paths.lock().unwrap().is_empty());
                    submit_history(&mut app);
                    app.run();
                    let title = app.get_by_label(messages::PRIVACY_TITLE).rect();
                    let provider = app.get_by_label("Anbieter A").rect();
                    app.get_by_label("Direkte Verbindung");
                    app.get_by_label(first_url.trim_end_matches('/'));
                    app.get_by_label_contains("bis zum Ende der Sitzung");
                    let confirm = app.get_by_label(messages::PRIVACY_ACTION).rect();
                    assert!(title.bottom() < provider.top());
                    assert!(provider.bottom() < confirm.top());
                    assert!(
                        egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0))
                            .contains_rect(confirm)
                    );
                    assert!(first_paths.lock().unwrap().is_empty());
                    assert!(!app.state().session.history_load.is_running());
                    assert!(
                        app.get_by_role_and_label(Role::Button, settings_ui::TITLE)
                            .accesskit_node()
                            .is_disabled()
                    );
                    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
                    app.run();
                    assert!(app.query_by_label(messages::PRIVACY_TITLE).is_none());
                    assert!(first_paths.lock().unwrap().is_empty());
                    assert!(Arc::ptr_eq(
                        &offline,
                        app.state().session.analysis.as_ref().unwrap()
                    ));
                    app.get_by_label("Details").click();
                    app.run();
                    app.get_by_label("Output-Details");
                    app.get_by_label("Schliessen").click();
                    app.run();

                    submit_history(&mut app);
                    app.run();
                    app.get_by_label(messages::PRIVACY_TITLE);
                    assert!(first_paths.lock().unwrap().is_empty());
                    app.get_by_label(messages::PRIVACY_ACTION).click();
                    app.step();
                    finish_history(&mut app);
                    assert_eq!(first_paths.lock().unwrap()[0], "/blocks/tip/hash");
                    assert!(second_paths.lock().unwrap().is_empty());
                    app.get_by_label("Anbieter A  ·  Stichtag: Block 200");

                    submit_history(&mut app);
                    assert!(app.query_by_label(messages::PRIVACY_TITLE).is_none());
                    finish_history(&mut app);

                    select_provider(&mut app, "Anbieter B");
                    submit_history(&mut app);
                    app.run();
                    app.get_by_label("Anbieter B");
                    assert!(second_paths.lock().unwrap().is_empty());
                    app.get_by_label(messages::PRIVACY_ACTION).click();
                    app.step();
                    finish_history(&mut app);
                    assert_eq!(second_paths.lock().unwrap()[0], "/blocks/tip/hash");
                },
            );
        },
    );
}

#[test]
fn long_endpoint_keeps_the_privacy_disclosure_visible_after_reopening() {
    let mut app = app_harness(crate::create_app);
    let endpoint = format!("https://example.test/api/{}", "segment/".repeat(45));
    apply_custom_url(&mut app, &endpoint);
    app.state_mut().address = example::ADDRESS.to_owned();
    let size = vec2(500.0, 360.0);
    app.set_size(size);
    app.run();

    request_history(&mut app);
    app.run();
    let dialog = app.get_by_label(messages::PRIVACY_TITLE).parent().unwrap();
    let provider_before_scroll = dialog.get_by_label("Eigener Anbieter").rect();
    let endpoint_label = app.get_by_label(endpoint.trim_end_matches('/')).rect();
    app.hover_at(egui::pos2(
        endpoint_label.center().x,
        provider_before_scroll.bottom() + 20.0,
    ));
    app.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -220.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    app.run();
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.query_by_label(messages::PRIVACY_TITLE).is_none());

    request_history(&mut app);
    app.run();
    let summary = app.get_by_label_contains("kann der Anbieter deine IP-Adresse");
    let dialog = app.get_by_label(messages::PRIVACY_TITLE).parent().unwrap();
    let provider = dialog.get_by_label("Eigener Anbieter");
    let route = dialog.get_by_label("Direkte Verbindung");
    let confirm = dialog.get_by_role_and_label(Role::Button, messages::PRIVACY_ACTION);
    assert!((provider.rect().top() - provider_before_scroll.top()).abs() < 12.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    for node in [summary, provider, route, confirm] {
        assert!(viewport.contains_rect(node.rect()));
        assert!(node.rect().height() >= 12.0);
    }
    assert!(!app.state().session.history_load.is_running());
}
