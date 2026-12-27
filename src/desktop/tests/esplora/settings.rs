use super::*;

#[test]
fn configures_a_custom_provider_only_on_apply_and_remembers_its_url() {
    let mut app = app_harness(crate::create_app);
    let endpoint = "https://example.test/api";

    edit_custom_url(&mut app, "https://discarded.test/api");
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(app.state().preferences.provider.custom_endpoint.is_empty());
    assert_eq!(
        app.state()
            .configured_provider
            .as_ref()
            .unwrap()
            .online_endpoint(),
        Some("https://blockstream.info/api")
    );

    apply_custom_url(&mut app, "https://EXAMPLE.test/api/");
    assert_eq!(app.state().preferences.provider.custom_endpoint, endpoint);
    assert_eq!(
        app.state()
            .configured_provider
            .as_ref()
            .unwrap()
            .online_endpoint(),
        Some(endpoint)
    );

    edit_custom_url(&mut app, "https://discarded.test/api");
    app.get_by_role_and_label(Role::RadioButton, DataProvider::OFFLINE_LABEL)
        .click();
    app.run();
    app.get_by_label(settings_ui::APPLY).click();
    app.run();
    assert_eq!(app.state().address, example::ADDRESS);

    app.get_by_role_and_label(Role::Button, settings_ui::TITLE)
        .click();
    app.run();
    app.get_by_label(settings_ui::DIRECT_MODE).click();
    app.run();
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_PROVIDER_LABEL)
        .click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::TextInput, settings_ui::API_URL)
            .accesskit_node()
            .value()
            .as_deref(),
        Some(endpoint),
    );
}

#[test]
fn host_and_port_are_validated_locally_and_bound_to_the_configured_route() {
    let mut app = app_harness(crate::create_app);
    for (input, expected) in [
        ("192.168.1.20:50001", "http://192.168.1.20:50001"),
        ("[::1]:50001", "http://[::1]:50001"),
        ("Server.example:50002", "https://server.example:50002"),
        ("Server.example:443", "https://server.example"),
    ] {
        apply_custom_url(&mut app, input);
        assert_eq!(
            app.state()
                .configured_provider
                .as_ref()
                .unwrap()
                .online_endpoint(),
            Some(expected)
        );
        assert_eq!(
            matches!(app.state().preferences.route, Some(HttpRoute::Lan(_))),
            input.starts_with("192.")
        );
    }
}
