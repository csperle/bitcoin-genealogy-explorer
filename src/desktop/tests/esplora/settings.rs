use super::*;

#[test]
fn configures_a_custom_provider_only_on_apply_and_remembers_its_url() {
    let creations = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&creations);
    let mut app = app_harness(|context| {
        ExplorerApp::new(
            context,
            ProviderCatalog::new(
                [(
                    ProviderId::new("offline-example"),
                    DataProvider::offline_example(),
                )],
                move |endpoint| {
                    counter.fetch_add(1, Ordering::Relaxed);
                    DataProvider::custom_esplora(endpoint)
                },
            ),
            DisplayTimeZone::named("UTC"),
        )
    });
    let endpoint = "https://example.test/api";

    edit_custom_url(&mut app, "https://discarded.test/api");
    assert_eq!(creations.load(Ordering::Relaxed), 0);
    app.key_press(egui::Key::Escape);
    app.run();
    assert!(
        app.state()
            .preferences
            .provider
            .custom_esplora_url
            .is_empty()
    );

    apply_custom_url(&mut app, "https://EXAMPLE.test/api/");
    assert_eq!(creations.load(Ordering::Relaxed), 1);
    assert_eq!(
        app.state().preferences.provider.custom_esplora_url,
        endpoint
    );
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
    assert_eq!(creations.load(Ordering::Relaxed), 1);
    assert_eq!(app.state().address, example::ADDRESS);

    app.get_by_role_and_label(Role::Button, settings_ui::TITLE)
        .click();
    app.run();
    app.get_by_label(settings_ui::DIRECT_MODE).click();
    app.run();
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::TextInput, settings_ui::API_URL)
            .accesskit_node()
            .value()
            .as_deref(),
        Some(endpoint),
    );
    assert_eq!(creations.load(Ordering::Relaxed), 1);
}
