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
                    assert!(app.query_by_label(privacy_notice::TITLE).is_none());
                    app.get_by_label(ROOT_A).click();
                    app.run();
                    let offline = Arc::clone(app.state().session.analysis.as_ref().unwrap());
                    select_provider(&mut app, "Anbieter A");
                    assert!(first_paths.lock().unwrap().is_empty());
                    super::request_history(&mut app);
                    app.run();
                    app.get_by_label(super::restart_notice::WARNING);
                    assert!(app.query_by_label(privacy_notice::TITLE).is_none());
                    assert!(first_paths.lock().unwrap().is_empty());
                    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
                    app.run();
                    assert!(app.query_by_label(super::restart_notice::WARNING).is_none());
                    assert!(first_paths.lock().unwrap().is_empty());
                    submit_history(&mut app);
                    app.run();
                    let title = app.get_by_label(privacy_notice::TITLE).rect();
                    let provider = app.get_by_label("Anbieter A").rect();
                    let confirm = app.get_by_label(privacy_notice::CONTINUE).rect();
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
                    assert!(app.query_by_label(privacy_notice::TITLE).is_none());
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
                    app.get_by_label(privacy_notice::TITLE);
                    assert!(first_paths.lock().unwrap().is_empty());
                    app.get_by_label(privacy_notice::CONTINUE).click();
                    app.step();
                    finish_history(&mut app);
                    assert_eq!(first_paths.lock().unwrap()[0], "/blocks/tip/hash");
                    assert!(second_paths.lock().unwrap().is_empty());
                    app.get_by_label("Anbieter A  ·  Stichtag: Block 200");

                    submit_history(&mut app);
                    assert!(app.query_by_label(privacy_notice::TITLE).is_none());
                    finish_history(&mut app);

                    select_provider(&mut app, "Anbieter B");
                    submit_history(&mut app);
                    app.run();
                    app.get_by_label("Anbieter B");
                    assert!(second_paths.lock().unwrap().is_empty());
                    app.get_by_label(privacy_notice::CONTINUE).click();
                    app.step();
                    finish_history(&mut app);
                    assert_eq!(second_paths.lock().unwrap()[0], "/blocks/tip/hash");
                },
            );
        },
    );
}
