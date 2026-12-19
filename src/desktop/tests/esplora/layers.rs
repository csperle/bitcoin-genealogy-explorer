use super::*;
use serde_json::Value;

#[test]
fn uses_the_current_run_cutoff_for_esplora_layer_requests() {
    let responses = fixture();
    let mut starts = 0;
    with_server(
        |path, stream| {
            if path == "/blocks/tip/hash" {
                starts += 1;
                let cutoff = if starts == 1 { OLD_CUTOFF } else { NEW_CUTOFF };
                reply(stream, hex::encode(cutoff.hash).as_bytes());
            } else if starts == 1 && path == tx_path(SECOND_COINBASE) {
                // Model a contradictory lookup while layer zero is already established.
                let mut candidate: Value = serde_json::from_slice(&responses[path]).unwrap();
                candidate["status"] = block_status(202, 22);
                reply(stream, &serde_json::to_vec(&candidate).unwrap());
            } else {
                assert!(starts != 1 || path != block_path(22, "/txids"));
                reply(stream, &responses[path]);
            }
        },
        |base_url| {
            let mut app = esplora_app(base_url);
            load_history(&mut app);
            let first = analysis(app.state());
            assert_eq!(first.cutoff(), OLD_CUTOFF);
            assert_eq!(first.graph().nodes().len(), 1);

            trace_layer(&mut app, FIRST_LAYER);
            let first = analysis(app.state()).graph();
            assert_eq!(edges(first), [(FIRST_PAYMENT, FIRST_COINBASE)]);
            let inputs = first.nodes()[0].inputs().unwrap();
            assert_eq!(inputs[1].predecessor, Err(OpenReason::Inconsistent));
            assert!(!first.paths_complete());

            load_history(&mut app);
            let second = analysis(app.state());
            assert_eq!(second.cutoff(), NEW_CUTOFF);
            assert_eq!(second.graph().nodes().len(), 2);
            assert_eq!(second.graph().edges().count(), 0);

            trace_layer(&mut app, FIRST_LAYER);
            let second = analysis(app.state()).graph();
            assert_eq!(
                edges(second),
                [
                    (FIRST_PAYMENT, FIRST_COINBASE),
                    (FIRST_PAYMENT, SECOND_COINBASE),
                    (LATER_PAYMENT, LATER_COINBASE),
                ]
            );
            assert!(second.paths_complete());
            app.get_by_label("Abstammungspfade vollständig");
        },
    );
    assert_eq!(starts, 2);
}

#[test]
fn resumes_an_esplora_layer_at_its_original_cutoff_after_http_cancellation() {
    let responses = fixture();
    let mut uninterrupted = None;
    with_server(
        |path, stream| {
            if path == "/blocks/tip/hash" {
                reply(stream, hex::encode(OLD_CUTOFF.hash).as_bytes());
            } else {
                reply(stream, &responses[path]);
            }
        },
        |base_url| {
            let mut app = esplora_app(base_url);
            load_history(&mut app);
            trace_layer(&mut app, FIRST_LAYER);
            uninterrupted = Some(analysis(app.state()).clone());
        },
    );
    let uninterrupted = uninterrupted.unwrap();

    let (waiting, phase) = mpsc::channel();
    let (release, proceed) = mpsc::channel();
    let (started, blocked) = mpsc::channel();
    let mut started = Some(started);
    let mut held = None;
    let held_request = &mut held;
    let mut waiting_for_position = true;
    let paths = Mutex::new(Vec::new());
    let seen_paths = &paths;
    let fixture_responses = &responses;
    with_server(
        move |path, stream| {
            seen_paths.lock().unwrap().push(path.to_owned());
            if waiting_for_position
                && (path == block_path(20, "/txid/1") || path == block_path(10, "/txids"))
            {
                waiting_for_position = path != block_path(10, "/txids");
                waiting.send(path.to_owned()).unwrap();
                proceed.recv_timeout(server::WAIT).unwrap();
            }
            if path == tx_path(SECOND_COINBASE)
                && let Some(started) = started.take()
            {
                *held_request = Some(hold_response(stream, fixture_responses[path].len()));
                started.send(()).unwrap();
            } else if path == "/blocks/tip/hash" {
                let cutoff = if started.is_some() {
                    OLD_CUTOFF
                } else {
                    NEW_CUTOFF
                };
                reply(stream, hex::encode(cutoff.hash).as_bytes());
            } else {
                reply(stream, &fixture_responses[path]);
            }
        },
        |base_url| {
            let mut app = esplora_app(base_url);
            load_history(&mut app);
            let original_start = analysis(app.state()).started_at();
            submit_layer(&mut app, FIRST_LAYER);
            let progress_text = "0 von 2 Inputs bearbeitet";
            for path in [block_path(20, "/txid/1"), block_path(10, "/txids")] {
                assert_eq!(phase.recv_timeout(server::WAIT).unwrap(), path);
                app.run();
                app.get_by_role_and_label(Role::ProgressIndicator, "Layer 0 wird untersucht …");
                app.get_by_label(progress_text);
                release.send(()).unwrap();
            }
            blocked.recv_timeout(server::WAIT).unwrap();
            wait_for_progress(&mut app, "1 von 2 Inputs bearbeitet");
            let bar =
                app.get_by_role_and_label(Role::ProgressIndicator, "Layer 0 wird untersucht …");
            assert_eq!(bar.accesskit_node().numeric_value(), Some(50.0));
            app.get_by_label("1 von 2 Inputs bearbeitet");
            assert_eq!(analysis(app.state()).graph().edges().count(), 0);
            assert!(app.state().session.layer_trace.is_running());
            app.get_by_role_and_label(Role::Button, "Abbrechen").click();
            app.step();
            finish_layer(&mut app);
            assert!(app.query_by_role(Role::ProgressIndicator).is_none());
            let progress = app
                .state()
                .session
                .layer_worker
                .as_ref()
                .unwrap()
                .progress()
                .unwrap();
            assert_eq!(
                (progress.total, progress.processed, progress.unresolved),
                (Some(2), 2, 1)
            );
            let interrupted = analysis(app.state());
            assert_eq!(interrupted.cutoff(), OLD_CUTOFF);
            assert_eq!(
                edges(interrupted.graph()),
                [(FIRST_PAYMENT, FIRST_COINBASE)]
            );
            assert_eq!(
                interrupted.graph().nodes()[0].inputs().unwrap()[1].predecessor,
                Err(OpenReason::Pending)
            );

            let retry_start = paths.lock().unwrap().len();
            trace_layer(&mut app, FIRST_LAYER);
            let resumed = analysis(app.state());
            assert_eq!(resumed.cutoff(), OLD_CUTOFF);
            assert_eq!(resumed.started_at(), original_start);
            assert_eq!(
                edges(resumed.graph()),
                [
                    (FIRST_PAYMENT, FIRST_COINBASE),
                    (FIRST_PAYMENT, SECOND_COINBASE)
                ]
            );
            assert!(resumed.graph().paths_complete());
            let nodes = |analysis: &Analysis| {
                analysis
                    .graph()
                    .nodes()
                    .iter()
                    .map(|node| (node.output.clone(), node.layer, node.inspection.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(nodes(resumed), nodes(&uninterrupted));
            assert_eq!(resumed.statistics(), uninterrupted.statistics());
            assert_eq!(
                paths.lock().unwrap()[retry_start..],
                [tx_path(SECOND_COINBASE), block_path(9, "/txids")]
            );
        },
    );
    held.unwrap().join().unwrap();
}

#[test]
fn changing_api_on_the_same_socks_route_preserves_the_running_provider() {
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
            if let Some(path) = path.strip_prefix("/second") {
                second_paths.lock().unwrap().push(path.to_owned());
                reply(stream, response(path));
                return;
            }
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
        |proxy| {
            let first_url = TOR_API;
            let second_url = "http://esplora.test/api/second";
            let mut app = app_harness(crate::create_app);
            select_provider(&mut app, DataProvider::OFFLINE_LABEL);
            set_tor_route(&mut app, proxy.ip(), proxy.port());
            let route = app.state().session.route_id;
            app.set_size(vec2(500.0, 360.0));
            app.run();
            edit_custom_url(&mut app, "ftp://example.test/api");
            app.get_by_label(settings_ui::APPLY).click();
            app.run();
            let error = app
                .get_by_label_contains("Gib eine vollständige HTTP- oder HTTPS-URL")
                .rect();
            let apply = app.get_by_label(settings_ui::APPLY).rect();
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0));
            assert!(
                viewport.contains_rect(error.union(apply)),
                "error {error:?}, apply {apply:?}"
            );
            assert!(error.bottom() < apply.top());
            app.key_press(egui::Key::Escape);
            app.run();
            app.get_by_label("Blockstream");
            assert!(app.query_by_label(settings_ui::API_URL).is_none());

            apply_custom_url(&mut app, first_url);
            confirm_custom_url(&mut app, first_url, &first_paths);
            let history_paths = first_paths.lock().unwrap().clone();
            assert_eq!(history_paths[0], "/blocks/tip/hash");
            assert!(
                history_paths
                    .iter()
                    .any(|path| path.ends_with("/txs/chain"))
            );
            assert_eq!(analysis(app.state()).cutoff(), OLD_CUTOFF);

            submit_layer(&mut app, FIRST_LAYER);
            blocked.recv_timeout(server::WAIT).unwrap();
            wait_for_progress(&mut app, "1 von 2 Inputs bearbeitet");
            apply_custom_url(&mut app, second_url);
            assert_eq!(app.state().session.route_id, route);
            app.get_by_label("Eigener Esplora-Anbieter  ·  Stichtag: Block 200");
            app.get_by_role_and_label(Role::Button, "Abbrechen").click();
            app.step();
            finish_layer(&mut app);
            assert_eq!(
                edges(analysis(app.state()).graph()),
                [(FIRST_PAYMENT, FIRST_COINBASE)]
            );

            let retry_start = first_paths.lock().unwrap().len();
            trace_layer(&mut app, FIRST_LAYER);
            assert!(analysis(app.state()).graph().paths_complete());
            let completed_paths = first_paths.lock().unwrap().clone();
            assert_eq!(
                completed_paths[retry_start..],
                [tx_path(SECOND_COINBASE), block_path(9, "/txids")]
            );
            assert!(second_paths.lock().unwrap().is_empty());

            confirm_custom_url(&mut app, second_url, &second_paths);
            app.get_by_label("Eigener Esplora-Anbieter  ·  Stichtag: Block 200");
            assert_eq!(analysis(app.state()).cutoff(), OLD_CUTOFF);
            assert_eq!(*second_paths.lock().unwrap(), history_paths);
            apply_custom_url(&mut app, first_url);
            trace_layer(&mut app, FIRST_LAYER);
            app.get_by_label("Eigener Esplora-Anbieter  ·  Stichtag: Block 200");
            assert!(analysis(app.state()).graph().paths_complete());
            assert_eq!(*first_paths.lock().unwrap(), completed_paths);
            let paths = second_paths.lock().unwrap();
            let layer = &paths[history_paths.len()..];
            assert_eq!(
                layer[..3],
                [
                    block_path(20, "/txid/1"),
                    tx_path(FIRST_PAYMENT),
                    tx_path(FIRST_COINBASE),
                ]
            );
            let mut parallel = layer[3..5].to_vec();
            parallel.sort();
            assert_eq!(
                parallel,
                [block_path(10, "/txids"), tx_path(SECOND_COINBASE)]
            );
            assert_eq!(layer[5..], [block_path(9, "/txids")]);

            open_network(&mut app);
            app.get_by_label(settings_ui::DIRECT_MODE).click();
            app.run();
            app.get_by_label(settings_ui::APPLY).click();
            app.run();
            assert_eq!(app.state().preferences.route, Some(HttpRoute::Direct));
            submit_history(&mut app);
            app.run();
            app.get_by_label(privacy_notice::TITLE);
            app.get_by_label_contains(
                "Bei einer direkten Verbindung kann der Anbieter deine IP-Adresse",
            );
            assert_eq!(*first_paths.lock().unwrap(), completed_paths);
            app.key_press(egui::Key::Escape);
            app.run();

            open_network(&mut app);
            app.get_by_label(TOR_MODE).click();
            app.run();
            assert_eq!(
                app.get_by_role_and_label(Role::TextInput, "SOCKS-Port")
                    .accesskit_node()
                    .value(),
                Some(proxy.port().to_string())
            );
        },
    );
    held.unwrap().join().unwrap();
}

#[test]
fn direct_mode_routes_a_private_ip_to_lan_and_loads_history_and_layer() {
    let ip: IpAddr = if let Ok(value) = std::env::var("ESPLORA_TEST_LAN_IP") {
        value.parse().unwrap()
    } else {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        if socket.connect("192.0.2.1:9").is_err() {
            return;
        }
        let ip = socket.local_addr().unwrap().ip();
        if bitcoin_genealogy_explorer::esplora::LanApiEndpoint::parse(&format!("http://{ip}/"))
            .is_err()
        {
            return;
        }
        ip
    };
    let paths = Mutex::new(Vec::new());
    let responses = fixture();
    let tip = hex::encode(OLD_CUTOFF.hash);
    let mut app = app_harness(crate::create_app);
    with_listener(
        TcpListener::bind((ip, 0)).unwrap(),
        |_| {},
        |path, stream| {
            paths.lock().unwrap().push(path.to_owned());
            let body = if path == "/blocks/tip/hash" {
                tip.as_bytes()
            } else {
                &responses[path]
            };
            reply(stream, body);
        },
        |url| {
            select_provider(&mut app, DataProvider::OFFLINE_LABEL);
            apply_custom_url(&mut app, url);
            assert!(matches!(
                app.state().preferences.route,
                Some(HttpRoute::Lan(_))
            ));
            confirm_custom_url(&mut app, url, &paths);
            trace_layer(&mut app, FIRST_LAYER);
            assert!(analysis(app.state()).graph().paths_complete());
            assert!(paths.lock().unwrap().contains(&tx_path(SECOND_COINBASE)));
        },
    );
    submit_history(&mut app);
    wait_for_history(&mut app);
    app.get_by_label_contains("Stichtag konnte nicht ermittelt werden.");
    assert!(app.query_by_label("Einstellungen öffnen").is_none());
}
