use super::*;

#[test]
fn tor_route_switch_waits_for_completion_and_invalidates_the_old_run_even_after_returning() {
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
    let (started, blocked) = mpsc::channel();
    let mut started = Some(started);
    let mut held = None;
    with_socks(
        |path, stream| {
            first_paths.lock().unwrap().push(path.to_owned());
            let body = response(path);
            if path == tx_path(SECOND_COINBASE)
                && let Some(started) = started.take()
            {
                held = Some(hold_response(stream, body.len()));
                started.send(()).unwrap();
            } else {
                reply(stream, body);
            }
        },
        |first| {
            with_socks(
                |path, stream| {
                    second_paths.lock().unwrap().push(path.to_owned());
                    reply(stream, response(path));
                },
                |second| {
                    let mut app = app_harness(crate::create_app);
                    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
                    apply_custom_url(&mut app, TOR_API);
                    set_tor_route(&mut app, first.ip(), first.port());
                    assert!(first_paths.lock().unwrap().is_empty());

                    submit_history(&mut app);
                    app.run();
                    let route = app.state().session.route_id;
                    let mut draft = app.state().preferences.clone();
                    draft.route = Some(HttpRoute::Tor(
                        TorSocksEndpoint::new(second.ip(), second.port()).unwrap(),
                    ));
                    assert_eq!(
                        app.state_mut().apply_settings(draft.clone()),
                        Err(ProviderSelectionError::NetworkBusy)
                    );
                    assert!(first_paths.lock().unwrap().is_empty());
                    app.get_by_label(privacy_notice::CONTINUE).click();
                    app.step();
                    finish_history(&mut app);
                    let old_run = app.state().session.run.as_ref().unwrap().id;
                    let trace = app.get_by_label_contains("Inputs untersuchen · ");
                    let trace_label = trace.accesskit_node().label().unwrap().to_owned();
                    let root_label = trace_label
                        .strip_prefix("Inputs untersuchen · ")
                        .unwrap()
                        .to_owned();
                    app.get_by_label(&root_label).click();
                    app.run();

                    set_tor_route(&mut app, "::ffff:127.0.0.1".parse().unwrap(), first.port());
                    assert_eq!(app.state().session.route_id, route);
                    submit_layer(&mut app, FIRST_LAYER);
                    blocked.recv_timeout(server::WAIT).unwrap();
                    app.get_by_label(settings_ui::TITLE).click();
                    app.run();
                    assert!(app.get_by_label(TOR_MODE).accesskit_node().is_disabled());
                    assert!(
                        app.get_by_label(settings_ui::CHECK_TOR)
                            .accesskit_node()
                            .is_disabled()
                    );
                    app.key_press(egui::Key::Escape);
                    app.run();

                    app.get_by_label("Abbrechen").click();
                    app.step();
                    // Receiving the completion, not setting the cancellation flag, releases the route.
                    assert_eq!(
                        app.state_mut().apply_settings(draft),
                        Err(ProviderSelectionError::NetworkBusy)
                    );
                    finish_layer(&mut app);
                    assert!(!analysis(app.state()).graph().paths_complete());
                    let old_analysis = Arc::clone(app.state().session.analysis.as_ref().unwrap());
                    let first_count = first_paths.lock().unwrap().len();

                    set_tor_route(&mut app, second.ip(), second.port());
                    app.get_by_label_contains("Netzwerkroute geändert");
                    assert!(
                        app.get_by_label(&trace_label)
                            .accesskit_node()
                            .is_disabled()
                    );
                    assert!(
                        app.get_by_label(&root_label).accesskit_node().toggled()
                            == Some(egui::accesskit::Toggled::True)
                    );
                    app.state_mut().trace_layer(0);
                    set_tor_route(&mut app, first.ip(), first.port());
                    assert_ne!(app.state().session.route_id, route);
                    assert!(!app.state().session.accepts_event(old_run));
                    app.state_mut().trace_layer(0);
                    assert!(app.query_by_label(FIRST_LAYER).is_none());
                    assert_eq!(first_paths.lock().unwrap().len(), first_count);
                    assert!(second_paths.lock().unwrap().is_empty());
                    assert!(Arc::ptr_eq(
                        app.state().session.analysis.as_ref().unwrap(),
                        &old_analysis
                    ));

                    request_history(&mut app);
                    app.run();
                    app.get_by_label(restart_notice::CONTINUE);
                    assert_eq!(first_paths.lock().unwrap().len(), first_count);
                    app.get_by_label(restart_notice::CONTINUE).click();
                    app.step();
                    let (send, receive) = mpsc::channel();
                    send.send((
                        old_run,
                        HistoryEvent::Finished {
                            result: Ok(Arc::clone(&old_analysis)),
                            unreachable_proxy: None,
                        },
                    ))
                    .unwrap();
                    let app_state = app.state_mut();
                    let HistoryLoad::Running { loader, .. } = &mut app_state.session.history_load
                    else {
                        panic!("expected active history")
                    };
                    let real_events = std::mem::replace(&mut loader.events, receive);
                    app_state.poll_analysis(&egui::Context::default());
                    assert!(app_state.session.history_load.is_running());
                    assert!(app_state.session.analysis.is_none());
                    let HistoryLoad::Running { loader, .. } = &mut app_state.session.history_load
                    else {
                        panic!("expected active history")
                    };
                    loader.events = real_events;
                    finish_history(&mut app);
                    submit_layer(&mut app, FIRST_LAYER);
                    let (send, receive) = mpsc::channel();
                    send.send((
                        old_run,
                        LayerEvent::Finished {
                            analysis: old_analysis,
                            unreachable_proxy: None,
                        },
                    ))
                    .unwrap();
                    let app_state = app.state_mut();
                    let real_events = std::mem::replace(
                        &mut app_state.session.layer_worker.as_mut().unwrap().results,
                        receive,
                    );
                    app_state.poll_analysis(&egui::Context::default());
                    assert!(app_state.session.layer_trace.is_running());
                    app_state.session.layer_worker.as_mut().unwrap().results = real_events;
                    finish_layer(&mut app);
                    assert!(analysis(app.state()).graph().paths_complete());
                    assert!(first_paths.lock().unwrap().len() > first_count);
                    assert!(second_paths.lock().unwrap().is_empty());
                },
            );
        },
    );
    held.unwrap().join().unwrap();
}

#[test]
fn tor_settings_show_readme_pointer_and_validate_locally() {
    let unused = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = unused.local_addr().unwrap();
    drop(unused);
    let mut app = app_harness(crate::create_app);
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    open_network(&mut app);
    app.get_by_label(TOR_MODE).click();
    app.run();
    app.get_by_label("Tor SOCKS-Adresse (siehe README)")
        .scroll_to_me();
    app.run();
    assert!(app.query_by_label("Tor einrichten").is_none());
    assert!(
        app.query_by_label_contains("Die App verwendet einen separat gestarteten Tor-Dienst.")
            .is_none()
    );
    assert!(
        app.query_by_label_contains("Eine externe Esplora-API")
            .is_none()
    );
    app.set_size(vec2(500.0, 360.0));
    app.run();
    let title = app
        .get_by_role_and_label(Role::Label, settings_ui::TITLE)
        .rect();
    let apply = app.get_by_label(settings_ui::APPLY).rect();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0));
    assert!(
        viewport.contains_rect(title.union(apply)),
        "{title:?} {apply:?}"
    );

    assert!(
        !app.output()
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
    );
    edit_network_field(&mut app, "SOCKS-Port", "0");
    app.get_by_label(settings_ui::APPLY).click();
    app.run();
    app.get_by_label_contains("SOCKS-Port von 1 bis 65535");
    assert!(app.state().network.is_none());

    edit_network_field(&mut app, "SOCKS-Port", &endpoint.port().to_string());
    app.get_by_label(settings_ui::APPLY).click();
    app.run();
    assert!(matches!(
        app.state().preferences.route,
        Some(HttpRoute::Tor(_))
    ));

    edit_custom_url(&mut app, "http://[::ffff:c0a8:114]/api");
    app.get_by_label(settings_ui::APPLY).click();
    app.run();
    app.get_by_label_contains("Wähle für eine private LAN-API");
    app.key_press(egui::Key::Escape);
    app.run();
    apply_custom_url(&mut app, TOR_API);
    submit_history(&mut app);
    app.run();
    app.get_by_label(privacy_notice::CONTINUE).click();
    app.step();
    wait_for_history(&mut app);
    app.get_by_label_contains(&format!("SOCKS-Endpunkt {endpoint} ist nicht erreichbar."));
    finish_check_with(
        &mut app,
        bitcoin_genealogy_explorer::esplora::TorCheckOutcome::Failed,
    );
    assert_no_tor_status_text(&app);
    assert!(led_tooltip(&app).contains("Tor-Prüfung fehlgeschlagen"));
    app.get_by_label_contains(&format!(
        "Stichtagsermittlung · SOCKS-Endpunkt {endpoint} ist nicht erreichbar."
    ));
    app.get_by_label("Einstellungen öffnen").click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::TextInput, "SOCKS-Port")
            .accesskit_node()
            .value(),
        Some(endpoint.port().to_string())
    );
}

#[test]
fn tor_check_button_requires_applied_settings_and_shows_connection_failure() {
    let unused = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = unused.local_addr().unwrap();
    drop(unused);
    let mut app = app_harness(crate::create_app);
    for size in [DEFAULT_WINDOW_SIZE.into(), vec2(500.0, 360.0)] {
        app.set_size(size);
        app.run();
        let led = app
            .get_by_role_and_label(Role::Image, "Tor ausgeschaltet")
            .rect();
        assert!(led.center().x > size.x - 30.0);
        assert!(led.height() >= 17.0);
        assert!(led.top() >= size.y - 20.0 && led.bottom() <= size.y);
    }
    open_network(&mut app);
    app.get_by_label(TOR_MODE).click();
    app.run();
    assert!(
        app.get_by_label(settings_ui::CHECK_TOR)
            .accesskit_node()
            .is_disabled()
    );
    app.key_press(egui::Key::Escape);
    app.run();
    set_tor_route(&mut app, endpoint.ip(), endpoint.port());
    let size = vec2(500.0, 360.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let led = app
        .get_by_role_and_label(Role::Image, "SOCKS-Verbindung noch nicht geprüft")
        .rect();
    assert!(viewport.contains_rect(led));
    assert_no_tor_status_text(&app);
    assert!(led_tooltip(&app).contains("Tor-Prüfung noch nicht ausgeführt"));
    app.ctx
        .global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    app.hover_at(led.center());
    app.run();
    assert!(paints_fragment(&app, "SOCKS-Verbindung noch nicht geprüft"));
    assert!(paints_fragment(&app, "Tor-Prüfung noch nicht ausgeführt"));
    app.hover_at(egui::pos2(10.0, 10.0));
    app.run();

    open_network(&mut app);
    assert!(
        !app.get_by_label(settings_ui::CHECK_TOR)
            .accesskit_node()
            .is_disabled()
    );
    edit_network_field(&mut app, "SOCKS-Port", "0");
    assert!(
        app.get_by_label(settings_ui::CHECK_TOR)
            .accesskit_node()
            .is_disabled()
    );
    edit_network_field(&mut app, "SOCKS-Port", &endpoint.port().to_string());
    app.get_by_label(settings_ui::CHECK_TOR).click();
    app.step();
    wait_for_check(&mut app);
    app.get_by_role_and_label(Role::Image, "Verbindungsaufbau über SOCKS fehlgeschlagen");
    assert_no_tor_status_text(&app);
    assert!(led_tooltip(&app).contains("Tor-Prüfung fehlgeschlagen"));
    app.get_by_label_contains(&format!(
        "Tor-Prüfung · SOCKS-Endpunkt {endpoint} ist nicht erreichbar"
    ));
    assert!(app.query_by_label(status_bar::BLOCKED).is_none());
}

#[test]
fn blocked_status_bar_fits_compact_window_without_status_text() {
    let unused = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = unused.local_addr().unwrap();
    drop(unused);
    let mut app = app_harness(crate::create_app);
    set_tor_route(&mut app, endpoint.ip(), endpoint.port());
    finish_check_with(
        &mut app,
        bitcoin_genealogy_explorer::esplora::TorCheckOutcome::NotRecognized,
    );
    app.set_size(vec2(500.0, 360.0));
    app.run();
    assert_no_tor_status_text(&app);
    assert!(led_tooltip(&app).contains("Tor-Ausgang nicht erkannt"));
    let status = app.get_by_label("Bereit").rect();
    let blocked = app.get_by_label(status_bar::BLOCKED).rect();
    let link = app.get_by_label("Tor-Einstellungen öffnen").rect();
    let led = app
        .get_by_role_and_label(Role::Image, "SOCKS-Verbindung noch nicht geprüft")
        .rect();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0));
    assert!(
        viewport.contains_rect(status.union(blocked).union(link).union(led)),
        "{status:?} {blocked:?} {link:?} {led:?}"
    );
    assert!(!status.intersects(blocked));
    assert!(!status.intersects(link));
    assert!(!status.intersects(led));
    assert!(!blocked.intersects(link));
    assert!(!blocked.intersects(led));
    assert!(!link.intersects(led));
    assert!(paints_fragment(&app, status_bar::BLOCKED));
    assert!(paints_fragment(&app, "Tor-Einstellungen öffnen"));
    assert!(paints_led_within_clip(&app, led));

    app.ctx
        .global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    app.hover_at(led.center());
    app.run();
    assert!(paints_fragment(&app, "SOCKS-Verbindung noch nicht geprüft"));
    assert!(paints_fragment(&app, "Tor-Ausgang nicht erkannt"));
}

#[test]
fn tor_check_and_analysis_exclude_each_other_and_the_block_survives_endpoint_changes() {
    use bitcoin_genealogy_explorer::esplora::TorCheckOutcome::{Failed, NotRecognized, Recognized};

    let responses = fixture();
    let tip = hex::encode(OLD_CUTOFF.hash);
    let (started, cutoff_request) = mpsc::channel();
    let mut started = Some(started);
    let mut fail_predecessor_once = true;
    let requests = AtomicUsize::new(0);
    let other = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    with_socks(
        |path, stream| {
            requests.fetch_add(1, Ordering::Relaxed);
            if path == "/blocks/tip/hash" {
                if let Some(started) = started.take() {
                    started.send(stream.try_clone().unwrap()).unwrap();
                } else {
                    reply(stream, tip.as_bytes());
                }
            } else if path == tx_path(SECOND_COINBASE) && fail_predecessor_once {
                fail_predecessor_once = false;
                stream
                    .write_all(b"HTTP/1.1 500 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .unwrap();
            } else {
                reply(stream, &responses[path]);
            }
        },
        |endpoint| {
            let mut app = app_harness(crate::create_app);
            select_provider(&mut app, DataProvider::OFFLINE_LABEL);
            apply_custom_url(&mut app, TOR_API);
            set_tor_route(&mut app, endpoint.ip(), endpoint.port());
            submit_history(&mut app);
            let context = app.ctx.clone();
            assert!(app.state().pending_start.is_some());
            assert_eq!(app.state().app_status(), "Bereit");
            app.state_mut().start_tor_check(&context);
            assert!(!app.state().tor_checks.is_running());
            app.get_by_label(privacy_notice::CONTINUE).click();
            app.step();
            let mut cutoff = cutoff_request.recv_timeout(server::WAIT).unwrap();
            open_network(&mut app);
            assert!(
                app.get_by_label(settings_ui::CHECK_TOR)
                    .accesskit_node()
                    .is_disabled()
            );
            app.state_mut().start_tor_check(&context);
            assert!(!app.state().tor_checks.is_running());
            app.key_press(egui::Key::Escape);
            app.run();
            reply(&mut cutoff, tip.as_bytes());
            finish_history(&mut app);
            trace_layer(&mut app, FIRST_LAYER);
            assert_eq!(
                edges(analysis(app.state()).graph()),
                [(FIRST_PAYMENT, FIRST_COINBASE)]
            );

            // Hold a typed worker result so the UI is checked while the job is outstanding.
            let (release, wait) = mpsc::channel();
            let app_state = app.state_mut();
            let route = app_state.session.route_id;
            let socks = app_state.tor_endpoint().unwrap();
            app_state.tor_checks.start(
                route,
                socks,
                move || {
                    wait.recv_timeout(server::WAIT).unwrap();
                    check_report(NotRecognized)
                },
                context.clone(),
            );
            app.run();
            assert_no_tor_status_text(&app);
            assert!(led_tooltip(&app).contains("Tor-Prüfung läuft"));
            assert!(
                app.get_by_label(RESTART_ANALYSIS)
                    .accesskit_node()
                    .is_disabled()
            );
            assert!(
                app.get_by_label("Offene Layer")
                    .accesskit_node()
                    .is_disabled()
            );
            let mut draft = app.state().preferences.clone();
            draft.route = Some(HttpRoute::Direct);
            assert_eq!(
                app.state_mut().apply_settings(draft),
                Err(ProviderSelectionError::NetworkBusy)
            );
            let count = requests.load(Ordering::Relaxed);
            app.state_mut().trace_layer(0);
            app.state_mut().load_history(&context);
            assert!(
                !app.state().session.layer_trace.is_running()
                    && app.state().pending_start.is_none()
            );
            release.send(()).unwrap();
            wait_for_check(&mut app);
            assert_no_tor_status_text(&app);
            assert!(led_tooltip(&app).contains("Tor-Ausgang nicht erkannt"));
            app.get_by_label(status_bar::BLOCKED);
            app.get_by_label("Tor-Einstellungen öffnen").click();
            app.run();
            app.get_by_label(settings_ui::APPLY);
            assert!(app.state().settings_dialog.is_some());
            app.key_press(egui::Key::Escape);
            app.run();
            assert!(app.state().settings_dialog.is_none());

            finish_check_with(&mut app, Failed);
            assert_no_tor_status_text(&app);
            let tooltip = led_tooltip(&app);
            assert!(tooltip.contains("Zuletzt kein Tor-Ausgang erkannt"));
            assert!(tooltip.contains("Tor-Prüfung fehlgeschlagen"));
            app.get_by_label(status_bar::BLOCKED);
            app.state_mut().load_history(&context);
            app.state_mut().trace_layer(0);
            assert!(
                !app.state().session.layer_trace.is_running()
                    && app.state().pending_start.is_none()
            );
            assert_eq!(requests.load(Ordering::Relaxed), count);

            apply_custom_url(&mut app, "https://other-esplora.test");
            app.get_by_label(status_bar::BLOCKED);
            set_tor_route(&mut app, other.ip(), other.port());
            assert!(app.state().can_load_history());
            assert_no_tor_status_text(&app);
            assert!(led_tooltip(&app).contains("Tor-Prüfung noch nicht ausgeführt"));
            assert!(app.query_by_label(status_bar::BLOCKED).is_none());
            set_tor_route(
                &mut app,
                "::ffff:127.0.0.1".parse().unwrap(),
                endpoint.port(),
            );
            assert_no_tor_status_text(&app);
            assert!(led_tooltip(&app).contains("Tor-Prüfung fehlgeschlagen"));
            app.get_by_label(status_bar::BLOCKED);
            assert!(!app.state().can_load_history());

            finish_check_with(&mut app, Recognized);
            assert_no_tor_status_text(&app);
            assert!(led_tooltip(&app).contains("Tor-Prüfung erfolgreich"));
            assert!(app.state().can_load_history());
            assert!(app.query_by_label(status_bar::BLOCKED).is_none());
            app.get_by_label_contains("Netzwerkroute geändert");
            select_provider(&mut app, DataProvider::OFFLINE_LABEL);
            app.get_by_role_and_label(Role::Image, "Tor ausgeschaltet");
            assert_no_tor_status_text(&app);
            assert_eq!(led_tooltip(&app), "Tor ausgeschaltet");
            assert!(app.state().can_load_history());
        },
    );
}

fn assert_no_tor_status_text(app: &Harness<'_, ExplorerApp>) {
    for label in [
        "Tor-Prüfung noch nicht ausgeführt",
        "Tor-Prüfung läuft",
        "Tor-Prüfung erfolgreich",
        "Tor-Ausgang nicht erkannt",
        "Tor-Prüfung fehlgeschlagen",
        "Zuletzt kein Tor-Ausgang erkannt",
    ] {
        assert!(
            app.query_by_label(label).is_none(),
            "{label} should only appear in the LED tooltip"
        );
        assert!(
            !paints_fragment_overlapping_clip(app, label),
            "{label} should not be painted in the status bar"
        );
    }
}

fn paints_fragment(app: &Harness<'_, ExplorerApp>, fragment: &str) -> bool {
    app.output().shapes.iter().any(|clipped| {
        matches!(
            &clipped.shape,
            egui::Shape::Text(text)
                if text.galley.job.text.contains(fragment)
                    && clipped.clip_rect.contains_rect(text.visual_bounding_rect())
        )
    })
}

fn paints_fragment_overlapping_clip(app: &Harness<'_, ExplorerApp>, fragment: &str) -> bool {
    app.output().shapes.iter().any(|clipped| {
        matches!(
            &clipped.shape,
            egui::Shape::Text(text)
                if text.galley.job.text.contains(fragment)
                    && text.visual_bounding_rect().intersects(clipped.clip_rect)
        )
    })
}

fn paints_led_within_clip(app: &Harness<'_, ExplorerApp>, led: egui::Rect) -> bool {
    let bounds = led.expand(0.5);
    let mut circles = 0;
    let mut lens = false;
    for clipped in &app.output().shapes {
        let rect = clipped.shape.visual_bounding_rect();
        if !bounds.contains_rect(rect) || !clipped.clip_rect.contains_rect(rect) {
            continue;
        }
        match clipped.shape {
            egui::Shape::Circle(_) => circles += 1,
            egui::Shape::Mesh(_) => lens = true,
            _ => {}
        }
    }
    circles == 2 && lens
}

fn led_tooltip(app: &Harness<'_, ExplorerApp>) -> String {
    app.query_all_by_role(Role::Image)
        .find_map(|node| {
            let node = node.accesskit_node();
            let label = node.label()?;
            (label.starts_with("Tor ")
                || label.starts_with("SOCKS-")
                || label.starts_with("Verbindungsaufbau"))
            .then(|| node.description().unwrap_or_default())
        })
        .expect("SOCKS LED should be present")
}

fn check_report(
    outcome: bitcoin_genealogy_explorer::esplora::TorCheckOutcome,
) -> bitcoin_genealogy_explorer::esplora::TorCheckReport {
    bitcoin_genealogy_explorer::esplora::TorCheckReport {
        outcome,
        unreachable_proxy: None,
    }
}

fn finish_check_with(
    app: &mut Harness<'_, ExplorerApp>,
    outcome: bitcoin_genealogy_explorer::esplora::TorCheckOutcome,
) {
    let context = app.ctx.clone();
    let state = app.state_mut();
    let endpoint = state.tor_endpoint().unwrap();
    state.tor_checks.start(
        state.session.route_id,
        endpoint,
        move || check_report(outcome),
        context,
    );
    wait_for_check(app);
}

fn wait_for_check(app: &mut Harness<'_, ExplorerApp>) {
    let until = Instant::now() + server::WAIT;
    while app.state().tor_checks.is_running() && Instant::now() < until {
        thread::sleep(Duration::from_millis(5));
        app.step();
    }
    assert!(!app.state().tor_checks.is_running());
    app.run();
}
