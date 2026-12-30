use super::*;

#[test]
fn explorer_links_require_confirmation_in_both_connection_modes() {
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
                        app.get_by_role_and_label(Role::Link, link).click();
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        app.get_by_label(messages::BROWSER_TITLE);
                        app.get_by_label_contains(identifier);
                        app.get_by_label_contains("Netzwerkeinstellungen deines Browsers");
                        app.get_by_label_contains("IP-Adresse deines Browsers erfahren");
                        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                        let address = app.get_by_label(url);
                        assert!(viewport.contains_rect(address.rect()));
                        address.click();
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        assert!(
                            viewport.contains_rect(
                                app.get_by_role_and_label(Role::Button, messages::BROWSER_ACTION)
                                    .rect()
                            )
                        );

                        app.get_by_label(messages::BROWSER_TITLE)
                            .parent()
                            .unwrap()
                            .get_by_role_and_label(Role::Button, "Abbrechen")
                            .click();
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        assert!(app.query_by_label(messages::BROWSER_TITLE).is_none());

                        app.get_by_role_and_label(Role::Link, link)
                            .click_button(egui::PointerButton::Middle);
                        app.step();
                        app.run();
                        app.get_by_label(messages::BROWSER_TITLE);
                        app.key_press(egui::Key::Escape);
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        assert!(app.query_by_label(messages::BROWSER_TITLE).is_none());

                        app.get_by_role_and_label(Role::Link, link)
                            .click_button(egui::PointerButton::Middle);
                        app.step();
                        app.run();
                        app.get_by_role_and_label(Role::Button, messages::BROWSER_ACTION)
                            .click();
                        app.step();
                        assert_browser_output(&app, Some((url, true)));
                        app.run();
                        assert_browser_output(&app, None);
                        assert!(app.query_by_label(messages::BROWSER_TITLE).is_none());

                        app.get_by_role_and_label(Role::Link, link).focus();
                        app.run();
                        app.key_press(egui::Key::Enter);
                        app.step();
                        assert_browser_output(&app, None);
                        app.run();
                        app.get_by_role_and_label(Role::Button, messages::BROWSER_ACTION)
                            .click_accesskit();
                        app.step();
                        assert_browser_output(&app, Some((url, false)));
                        app.run();
                        assert_browser_output(&app, None);
                        assert!(app.query_by_label(messages::BROWSER_TITLE).is_none());
                    }
                }
            }
        },
    );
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
