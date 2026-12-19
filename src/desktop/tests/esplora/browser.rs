use super::*;

#[test]
fn explorer_links_use_the_applied_mode_in_the_sidebar_and_detail_dialog() {
    let responses = fixture();
    let tip = hex::encode(OLD_CUTOFF.hash);
    with_server(
        |path, stream| {
            reply(
                stream,
                if path == "/blocks/tip/hash" {
                    tip.as_bytes()
                } else {
                    &responses[path]
                },
            );
        },
        |url| {
            let mut app = app_harness(crate::create_app);
            select_provider(&mut app, DataProvider::OFFLINE_LABEL);
            apply_custom_url(&mut app, url);
            load_history(&mut app);
            let output = &analysis(app.state()).graph().nodes()[0].output;
            let transaction_url = format!("https://mempool.space/tx/{}", hex::encode(output.txid));
            let block_url = format!(
                "https://mempool.space/block/{}",
                hex::encode(output.id.transaction.block_hash)
            );
            let label = format!(
                "{} · Output #{} · Block {} · Position {}",
                crate::desktop::output_format::short_identity(output),
                output.id.index,
                output.block_height,
                output.id.transaction.position,
            );
            for via_tor in [false, true] {
                app.set_size(DEFAULT_WINDOW_SIZE.into());
                app.run();
                if via_tor {
                    apply_custom_url(&mut app, "https://blockstream.info/api/");
                    set_tor_route(&mut app, "127.0.0.1".parse().unwrap(), 9050);
                }
                for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
                    app.set_size(size);
                    app.run();
                    app.get_by_label(&label).click();
                    app.run();
                    if size.x == 500.0 {
                        app.get_by_label("Details").click();
                        app.run();
                        app.get_by_label("Transaktion und Block").scroll_to_me();
                        app.run();
                    }
                    if app
                        .query_by_label("Transaktion in mempool.space öffnen")
                        .is_none()
                    {
                        app.get_by_label("Transaktion und Block").click();
                        app.run();
                    }
                    for (link, url, identifier) in [
                        (
                            "Transaktion in mempool.space öffnen",
                            &transaction_url,
                            "angezeigte Transaktions-ID",
                        ),
                        (
                            "Block in mempool.space öffnen",
                            &block_url,
                            "angezeigten Block-Hash",
                        ),
                    ] {
                        app.get_by_role_and_label(Role::Link, link).scroll_to_me();
                        app.run();
                        let source = app.get_by_role_and_label(Role::Link, link);
                        if !via_tor {
                            source.click();
                            app.step();
                            assert_browser_output(&app, Some((url, false)));
                            continue;
                        }

                        source.click_button(egui::PointerButton::Middle);
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        app.get_by_label(browser_ui::TITLE);
                        app.get_by_label_contains(identifier);
                        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                        assert!(
                            viewport
                                .contains_rect(app.get_by_role_and_label(Role::Link, url).rect())
                        );

                        app.key_press(egui::Key::Escape);
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        assert!(app.query_by_label(browser_ui::TITLE).is_none());

                        app.get_by_role_and_label(Role::Link, link).focus();
                        app.run();
                        app.key_press(egui::Key::Enter);
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        app.get_by_role_and_label(Role::Link, url).click_accesskit();
                        app.step();
                        assert_browser_output(&app, Some((url, false)));
                        app.run();
                        assert_browser_output(&app, None);
                        assert!(app.query_by_label(browser_ui::TITLE).is_none());
                    }
                }
            }
        },
    );
}

#[test]
fn installation_link_uses_applied_mode_and_keeps_the_settings_open() {
    const LABEL: &str = "Installationsanleitung des Tor Projects";
    const URL: &str = "https://support.torproject.org/little-t-tor/getting-started/installing/";
    let mut app = app_harness(crate::create_app);
    app.set_size(vec2(500.0, 360.0));
    app.run();
    open_network(&mut app);
    app.get_by_label(TOR_MODE).click();
    app.run();
    reveal_tor_installation(&mut app, LABEL);
    app.get_by_role_and_label(Role::Link, LABEL)
        .click_button(egui::PointerButton::Middle);
    app.step();
    assert_browser_output(&app, Some((URL, true)));
    app.run();
    assert!(app.query_by_label(browser_ui::TITLE).is_none());
    app.get_by_label(settings_ui::APPLY).click();
    app.run();

    open_network(&mut app);
    reveal_tor_installation(&mut app, LABEL);
    app.get_by_role_and_label(Role::Link, LABEL)
        .click_modifiers(egui::Modifiers::CTRL);
    app.step();
    assert_browser_output(&app, None);
    app.run();
    app.get_by_label(browser_ui::TITLE);
    app.get_by_label_contains("Netzwerkeinstellungen deines Browsers");
    app.get_by_label(browser_ui::TITLE)
        .parent()
        .unwrap()
        .get_by_role_and_label(Role::Button, "Abbrechen")
        .click();
    app.step();
    assert_browser_output(&app, None);
    app.run();
    app.get_by_label(settings_ui::APPLY);
    assert!(app.query_by_label(browser_ui::TITLE).is_none());

    app.get_by_role_and_label(Role::Link, LABEL)
        .click_accesskit();
    app.step();
    assert_browser_output(&app, None);
    app.run();
    app.get_by_role_and_label(Role::Link, URL).focus();
    app.run();
    assert!(
        app.get_by_role_and_label(Role::Link, URL)
            .accesskit_node()
            .is_focused()
    );
    for pressed in [true, false] {
        app.event(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        app.step();
        assert_browser_output(&app, pressed.then_some((URL, false)));
    }
    app.run();
    assert_browser_output(&app, None);
    app.get_by_label(settings_ui::APPLY);
    assert!(app.query_by_label(browser_ui::TITLE).is_none());

    app.key_press(egui::Key::Escape);
    app.run();
    open_network(&mut app);
    reveal_tor_installation(&mut app, LABEL);
    app.get_by_role_and_label(Role::Link, LABEL).click();
    app.step();
    assert_browser_output(&app, None);
    app.run();
    app.get_by_role_and_label(Role::Link, URL).click();
    app.step();
    assert_browser_output(&app, Some((URL, false)));
}

fn assert_browser_output(app: &Harness<'_, ExplorerApp>, expected: Option<(&str, bool)>) {
    let opened: Vec<_> = app
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(target) => Some((target.url.as_str(), target.new_tab)),
            _ => None,
        })
        .collect();
    assert_eq!(opened, expected.into_iter().collect::<Vec<_>>());
}

fn reveal_tor_installation(app: &mut Harness<'_, ExplorerApp>, label: &str) {
    app.get_by_label("Tor einrichten").scroll_to_me();
    app.run();
    app.get_by_label("Tor einrichten").click();
    app.run_steps(8);
    app.get_by_role_and_label(Role::Link, label).scroll_to_me();
    app.run();
}
