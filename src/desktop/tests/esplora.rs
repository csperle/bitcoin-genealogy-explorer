use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
};

use bitcoin::{Address, Network};
use bitcoin_genealogy_explorer::esplora::{Esplora, EsploraInputSource, HttpTransport};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::super::privacy_notice;
use super::*;

#[path = "../../../tests/support/esplora_http.rs"]
mod server;
use server::{reply, reply_header, with_listener, with_server};

const OLD_CUTOFF: ChainCutoff = ChainCutoff {
    height: 200,
    hash: [20; 32],
};
const NEW_CUTOFF: ChainCutoff = ChainCutoff {
    height: 302,
    hash: [30; 32],
};
const FIRST_COINBASE: u8 = 1;
const SECOND_COINBASE: u8 = 2;
const LATER_COINBASE: u8 = 3;
const FIRST_PAYMENT: u8 = 4;
const LATER_PAYMENT: u8 = 5;

#[test]
fn shows_block_list_progress_and_can_cancel_during_an_http_lookup() {
    let responses = fixture();
    let (started, blocked) = mpsc::channel();
    with_server(
        move |path, stream| {
            if path == "/blocks/tip/hash" {
                reply(stream, hex::encode(NEW_CUTOFF.hash).as_bytes());
            } else if path.ends_with("/txids") {
                started
                    .send((
                        path.to_owned(),
                        stream.try_clone().unwrap(),
                        responses[path].clone(),
                    ))
                    .unwrap();
            } else {
                reply(stream, &responses[path]);
            }
        },
        |url| {
            let mut app = esplora_app(url);
            submit_history(&mut app);
            app.run();
            app.get_by_label(privacy_notice::CONTINUE).click();
            app.step();

            let mut lookups = [
                blocked.recv_timeout(server::WAIT).unwrap(),
                blocked.recv_timeout(server::WAIT).unwrap(),
            ];
            lookups.sort_by(|left, right| right.0.cmp(&left.0));
            let [(first_path, mut first, body), (second_path, second, _)] = lookups;
            assert_eq!(first_path, block_path(30, "/txids"));
            assert_eq!(second_path, block_path(20, "/txids"));
            app.run();
            app.get_by_label("0 von 2 Blöcken");
            assert_eq!(
                app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL)
                    .accesskit_node()
                    .numeric_value(),
                Some(0.0)
            );
            reply(&mut first, &body);
            wait_for_progress(&mut app, "1 von 2 Blöcken");
            app.set_size(vec2(500.0, 360.0));
            app.run();
            app.get_by_label("1 von 2 Blöcken");
            app.get_by_label("Gefundene Ausgangs-Outputs: 1");
            let bar = app.get_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL);
            assert_eq!(bar.accesskit_node().numeric_value(), Some(50.0));
            let cancel = app.get_by_role_and_label(Role::Button, CANCEL_HISTORY);
            assert!(bar.rect().right() <= cancel.rect().left());
            assert!((bar.rect().center().y - cancel.rect().center().y).abs() < 24.0);
            cancel.click();
            app.step();
            wait_for_history(&mut app);
            app.get_by_label("Abruf der Historie abgebrochen.");
            app.get_by_label("Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
            let nodes = analysis(app.state()).graph().nodes();
            assert_eq!(nodes.len(), 1);
            assert_eq!(nodes[0].output.txid, [LATER_PAYMENT; 32]);
            assert!(
                app.query_by_role_and_label(Role::ProgressIndicator, HISTORY_PROGRESS_LABEL)
                    .is_none()
            );
            drop(second);
        },
    );
}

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
                        app.get_by_label(browser::TITLE);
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
                        assert!(app.query_by_label(browser::TITLE).is_none());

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
                        assert!(app.query_by_label(browser::TITLE).is_none());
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
    assert!(app.query_by_label(browser::TITLE).is_none());
    app.get_by_label(settings::APPLY).click();
    app.run();

    open_network(&mut app);
    reveal_tor_installation(&mut app, LABEL);
    app.get_by_role_and_label(Role::Link, LABEL)
        .click_modifiers(egui::Modifiers::CTRL);
    app.step();
    assert_browser_output(&app, None);
    app.run();
    app.get_by_label(browser::TITLE);
    app.get_by_label_contains("Netzwerkeinstellungen deines Browsers");
    app.get_by_label(browser::TITLE)
        .parent()
        .unwrap()
        .get_by_role_and_label(Role::Button, "Abbrechen")
        .click();
    app.step();
    assert_browser_output(&app, None);
    app.run();
    app.get_by_label(settings::APPLY);
    assert!(app.query_by_label(browser::TITLE).is_none());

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
    app.get_by_label(settings::APPLY);
    assert!(app.query_by_label(browser::TITLE).is_none());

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

fn reveal_tor_installation(app: &mut Harness<'_, ExplorerApp>, label: &str) {
    app.get_by_label("Tor einrichten").scroll_to_me();
    app.run();
    app.get_by_label("Tor einrichten").click();
    app.run_steps(8);
    app.get_by_role_and_label(Role::Link, label).scroll_to_me();
    app.run();
}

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
                            DataProvider::offline_example(),
                        ),
                        (
                            ProviderId::new("provider-a"),
                            esplora_provider("Anbieter A", first_url),
                        ),
                        (
                            ProviderId::new("provider-b"),
                            esplora_provider("Anbieter B", second_url),
                        ),
                    ]);
                    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
                    app.set_size(vec2(500.0, 360.0));
                    app.run();
                    super::load_history(&mut app);
                    assert!(app.query_by_label(privacy_notice::TITLE).is_none());
                    app.get_by_label(ROOT_A).click();
                    app.run();
                    let offline = Arc::clone(app.state().analysis.as_ref().unwrap());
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
                    assert!(!app.state().history_load.is_running());
                    assert!(
                        app.get_by_role_and_label(Role::Button, settings::TITLE)
                            .accesskit_node()
                            .is_disabled()
                    );
                    app.get_by_role_and_label(Role::Button, "Abbrechen").click();
                    app.run();
                    assert!(app.query_by_label(privacy_notice::TITLE).is_none());
                    assert!(first_paths.lock().unwrap().is_empty());
                    assert!(Arc::ptr_eq(
                        &offline,
                        app.state().analysis.as_ref().unwrap()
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
            assert!(app.state().layer_trace.is_running());
            app.get_by_role_and_label(Role::Button, "Abbrechen").click();
            app.step();
            finish_layer(&mut app);
            assert!(app.query_by_role(Role::ProgressIndicator).is_none());
            let progress = app
                .state()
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
            let route = app.state().route_id;
            app.set_size(vec2(500.0, 360.0));
            app.run();
            edit_custom_url(&mut app, "ftp://example.test/api");
            app.get_by_label(settings::APPLY).click();
            app.run();
            let error = app
                .get_by_label_contains("Gib eine vollständige HTTP- oder HTTPS-URL")
                .rect();
            let apply = app.get_by_label(settings::APPLY).rect();
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 360.0));
            assert!(
                viewport.contains_rect(error.union(apply)),
                "error {error:?}, apply {apply:?}"
            );
            assert!(error.bottom() < apply.top());
            app.key_press(egui::Key::Escape);
            app.run();
            app.get_by_label("Blockstream");
            assert!(app.query_by_label(settings::API_URL).is_none());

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
            assert_eq!(app.state().route_id, route);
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
            app.get_by_label(settings::DIRECT_MODE).click();
            app.run();
            app.get_by_label(settings::APPLY).click();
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

fn wait_for_progress(app: &mut Harness<'_, ExplorerApp>, text: &str) {
    let deadline = Instant::now() + WORKER_TIMEOUT;
    while app.query_by_label(text).is_none() {
        assert!(Instant::now() < deadline, "progress did not reach {text}");
        thread::yield_now();
        app.step();
    }
}

fn hold_response(stream: &mut std::net::TcpStream, length: usize) -> thread::JoinHandle<()> {
    reply_header(stream, "200 OK", length);
    let mut stream = stream.try_clone().unwrap();
    thread::spawn(move || {
        let mut byte = [0];
        match stream.read(&mut byte) {
            Ok(0) => {}
            Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
            result => panic!("cancelled HTTP request should close its connection: {result:?}"),
        }
    })
}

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
    app.get_by_label(settings::APPLY).click();
    app.run();
    assert_eq!(creations.load(Ordering::Relaxed), 1);
    assert_eq!(app.state().address, example::ADDRESS);

    app.get_by_role_and_label(Role::Button, settings::TITLE)
        .click();
    app.run();
    app.get_by_label(settings::DIRECT_MODE).click();
    app.run();
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .click();
    app.run();
    assert_eq!(
        app.get_by_role_and_label(Role::TextInput, settings::API_URL)
            .accesskit_node()
            .value()
            .as_deref(),
        Some(endpoint),
    );
    assert_eq!(creations.load(Ordering::Relaxed), 1);
}

fn edit_custom_url(app: &mut Harness<'_, ExplorerApp>, endpoint: &str) {
    app.get_by_role_and_label(Role::Button, settings::TITLE)
        .click();
    app.run();
    if app.state().preferences.route.is_none() {
        app.get_by_label(settings::DIRECT_MODE).click();
        app.run();
    }
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .scroll_to_me();
    app.run();
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .click();
    app.run();
    edit_network_field(app, settings::API_URL, endpoint);
}

fn apply_custom_url(app: &mut Harness<'_, ExplorerApp>, endpoint: &str) {
    edit_custom_url(app, endpoint);
    app.get_by_label(settings::APPLY).click();
    app.run();
    assert!(app.query_by_label(settings::API_URL).is_none());
}

fn confirm_custom_url(
    app: &mut Harness<'_, ExplorerApp>,
    endpoint: &str,
    paths: &Mutex<Vec<String>>,
) {
    submit_history(app);
    app.run();
    app.get_by_label(privacy_notice::TITLE);
    app.get_by_label(endpoint.trim_end_matches('/'));
    assert!(paths.lock().unwrap().is_empty());
    app.get_by_label(privacy_notice::CONTINUE).click();
    app.step();
    finish_history(app);
}

fn esplora_app(base_url: &str) -> Harness<'static, ExplorerApp> {
    let mut app = build_app_with_providers([(
        ProviderId::new("esplora-fixture"),
        esplora_provider("Esplora", base_url),
    )]);
    select_provider(&mut app, "Esplora");
    app.get_by_role_and_label(Role::TextInput, "Mainnet-Adresse")
        .click();
    app.run();
    app.event(egui::Event::Text(example::ADDRESS.to_owned()));
    app.run();
    app
}

fn esplora_provider(label: &str, base_url: &str) -> DataProvider {
    let base_url = base_url.to_owned();
    let timeout = 3 * server::WAIT;
    let history = Esplora::new(HttpTransport::new(&base_url, timeout).unwrap());
    DataProvider::new(label, Some(base_url.clone()), history, move |cutoff| {
        let transport = HttpTransport::new(&base_url, timeout)?;
        Ok(Box::new(EsploraInputSource::new(transport, cutoff)))
    })
}

fn load_history(app: &mut Harness<'_, ExplorerApp>) {
    submit_history(app);
    app.run();
    if let Some(confirm) = app.query_by_label(privacy_notice::CONTINUE) {
        confirm.click();
        app.step();
    }
    finish_history(app);
}

fn edges(graph: &bitcoin_genealogy_explorer::Ancestry) -> Vec<(u8, u8)> {
    let mut edges: Vec<_> = graph
        .edges()
        .map(|(from, to)| {
            (
                graph.nodes()[from].output.txid[0],
                graph.nodes()[to].output.txid[0],
            )
        })
        .collect();
    edges.sort_unstable();
    edges
}

fn fixture() -> HashMap<String, Vec<u8>> {
    let target_script = example::ADDRESS
        .parse::<Address<_>>()
        .unwrap()
        .require_network(Network::Bitcoin)
        .unwrap()
        .script_pubkey();
    let script_hash = hex::encode(Sha256::digest(target_script.as_bytes()));
    let [coinbase, mut payment]: [Value; 2] = serde_json::from_str(include_str!(
        "../../../tests/fixtures/esplora/transactions.json"
    ))
    .unwrap();
    let target = json!({"scriptpubkey": hex::encode(target_script.as_bytes()), "value": 1000});
    let funding_output = json!({"scriptpubkey": "51", "value": 1000});
    payment["vin"][0]["prevout"] = funding_output.clone();
    let mut first_payment = payment.clone();
    first_payment["txid"] = json!(hash(FIRST_PAYMENT));
    first_payment["status"] = block_status(OLD_CUTOFF.height, 20);
    first_payment["vout"] = json!([target]);
    let mut second_input = payment["vin"][0].clone();
    second_input["txid"] = json!(hash(SECOND_COINBASE));
    first_payment["vin"] = json!([payment["vin"][0], second_input]);

    let mut later_payment = payment;
    later_payment["txid"] = json!(hash(LATER_PAYMENT));
    later_payment["status"] = block_status(NEW_CUTOFF.height, 30);
    later_payment["vout"] = json!([target]);
    later_payment["vin"][0]["txid"] = json!(hash(LATER_COINBASE));

    let mut responses = HashMap::new();
    for (id, height, block) in [
        (FIRST_COINBASE, 100, 10),
        (SECOND_COINBASE, 99, 9),
        (LATER_COINBASE, 202, 22),
    ] {
        let mut transaction = coinbase.clone();
        transaction["txid"] = json!(hash(id));
        transaction["status"] = block_status(height, block);
        transaction["vout"] = json!([funding_output]);
        responses.insert(tx_path(id), serde_json::to_vec(&transaction).unwrap());
        responses.insert(
            block_path(block, "/txids"),
            serde_json::to_vec(&[hash(id)]).unwrap(),
        );
    }

    for (transaction, id, cutoff, filler_coinbase) in [
        (&first_payment, FIRST_PAYMENT, OLD_CUTOFF, 6),
        (&later_payment, LATER_PAYMENT, NEW_CUTOFF, 7),
    ] {
        let block = cutoff.hash[0];
        responses.insert(
            block_path(block, ""),
            serde_json::to_vec(&json!({"id": hash(block), "height": cutoff.height})).unwrap(),
        );
        responses.insert(
            block_path(block, "/txids"),
            serde_json::to_vec(&[hash(filler_coinbase), hash(id)]).unwrap(),
        );
        responses.insert(block_path(block, "/txid/1"), hash(id).into_bytes());
        responses.insert(tx_path(id), serde_json::to_vec(transaction).unwrap());
    }

    responses.insert(
        format!("/scripthash/{script_hash}/txs/chain"),
        serde_json::to_vec(&[later_payment, first_payment]).unwrap(),
    );
    responses.insert(
        format!("/scripthash/{script_hash}"),
        serde_json::to_vec(&json!({
            "scripthash": script_hash,
            "chain_stats": { "tx_count": 2, "funded_txo_count": 2, "funded_txo_sum": 2000 }
        }))
        .unwrap(),
    );
    responses
}

fn block_path(block: u8, suffix: &str) -> String {
    format!("/block/{}{suffix}", hash(block))
}

fn tx_path(txid: u8) -> String {
    format!("/tx/{}", hash(txid))
}

fn hash(byte: u8) -> String {
    hex::encode([byte; 32])
}

fn block_status(height: u32, block: u8) -> Value {
    json!({
        "confirmed": true,
        "block_height": height,
        "block_hash": hash(block),
        "block_time": 1_713_571_767
    })
}

const TOR_API: &str = "http://esplora.test/api";
const TOR_MODE: &str = settings::TOR_MODE;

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
                    let route = app.state().route_id;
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
                    let old_run = app.state().run.as_ref().unwrap().id;
                    let root = app.get_by_label_contains("Output #0 · Block 200");
                    let root_label = root.accesskit_node().label().unwrap().to_owned();
                    root.click();
                    app.run();

                    set_tor_route(&mut app, "::ffff:127.0.0.1".parse().unwrap(), first.port());
                    assert_eq!(app.state().route_id, route);
                    submit_layer(&mut app, FIRST_LAYER);
                    blocked.recv_timeout(server::WAIT).unwrap();
                    app.get_by_label(settings::TITLE).click();
                    app.run();
                    assert!(app.get_by_label(TOR_MODE).accesskit_node().is_disabled());
                    assert!(
                        app.get_by_label(settings::CHECK_TOR)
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
                    let old_analysis = Arc::clone(app.state().analysis.as_ref().unwrap());
                    let first_count = first_paths.lock().unwrap().len();

                    set_tor_route(&mut app, second.ip(), second.port());
                    app.get_by_label_contains("Netzwerkroute geändert");
                    assert!(
                        app.get_by_label(&root_label).accesskit_node().toggled()
                            == Some(egui::accesskit::Toggled::True)
                    );
                    app.state_mut().trace_layer(0);
                    set_tor_route(&mut app, first.ip(), first.port());
                    assert_ne!(app.state().route_id, route);
                    assert!(!app.state().accepts_event(old_run));
                    app.state_mut().trace_layer(0);
                    assert!(app.query_by_label(FIRST_LAYER).is_none());
                    assert_eq!(first_paths.lock().unwrap().len(), first_count);
                    assert!(second_paths.lock().unwrap().is_empty());
                    assert!(Arc::ptr_eq(
                        app.state().analysis.as_ref().unwrap(),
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
                    let loader = app_state.history_loader.as_mut().unwrap();
                    let real_events = std::mem::replace(&mut loader.events, receive);
                    app_state.poll_history(&egui::Context::default());
                    assert!(app_state.history_load.is_running());
                    assert!(app_state.analysis.is_none());
                    app_state.history_loader.as_mut().unwrap().events = real_events;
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
                        &mut app_state.layer_worker.as_mut().unwrap().results,
                        receive,
                    );
                    app_state.poll_layer(&egui::Context::default());
                    assert!(app_state.layer_trace.is_running());
                    app_state.layer_worker.as_mut().unwrap().results = real_events;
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
fn tor_settings_validate_locally_show_help_and_report_the_unreachable_proxy() {
    let unused = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = unused.local_addr().unwrap();
    drop(unused);
    let mut app = app_harness(crate::create_app);
    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
    open_network(&mut app);
    app.get_by_label(TOR_MODE).click();
    app.run();
    app.get_by_label("Tor einrichten").scroll_to_me();
    app.run();
    app.get_by_label("Tor einrichten").click();
    app.run_steps(8);
    app.get_by_label("Lokaler Dienst");
    app.get_by_label("Tor Browser");
    app.get_by_label("Dienst im LAN");
    app.set_size(vec2(500.0, 360.0));
    app.run();
    let title = app
        .get_by_role_and_label(Role::Label, settings::TITLE)
        .rect();
    let apply = app.get_by_label(settings::APPLY).rect();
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
    app.get_by_label("Tor einrichten").scroll_to_me();
    app.run();
    app.get_by_label("Tor einrichten").click();
    app.run_steps(8);
    edit_network_field(&mut app, "SOCKS-Port", "0");
    app.get_by_label(settings::APPLY).click();
    app.run();
    app.get_by_label_contains("SOCKS-Port von 1 bis 65535");
    assert!(app.state().network.is_none());

    edit_network_field(&mut app, "SOCKS-Port", &endpoint.port().to_string());
    app.get_by_label(settings::APPLY).click();
    app.run();
    assert!(matches!(
        app.state().preferences.route,
        Some(HttpRoute::Tor(_))
    ));

    edit_custom_url(&mut app, "http://[::ffff:c0a8:114]/api");
    app.get_by_label(settings::APPLY).click();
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
    app.get_by_label("Tor-Prüfung fehlgeschlagen");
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

fn open_network(app: &mut Harness<'_, ExplorerApp>) {
    app.get_by_label(settings::TITLE).click();
    app.run();
}

fn set_tor_route(app: &mut Harness<'_, ExplorerApp>, address: IpAddr, port: u16) {
    open_network(app);
    app.get_by_label(TOR_MODE).click();
    app.run();
    edit_network_field(app, "SOCKS-Adresse", &address.to_string());
    edit_network_field(app, "SOCKS-Port", &port.to_string());
    app.get_by_label(settings::APPLY).click();
    app.run();
    assert!(app.state().settings_dialog.is_none());
}

fn edit_network_field(app: &mut Harness<'_, ExplorerApp>, field: &str, value: &str) {
    app.get_by_role_and_label(Role::TextInput, field)
        .scroll_to_me();
    app.run();
    app.get_by_role_and_label(Role::TextInput, field).click();
    app.run();
    app.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    app.event(egui::Event::Text(value.to_owned()));
    app.run();
}

fn with_socks(handle: impl FnMut(&str, &mut TcpStream) + Send, run: impl FnOnce(SocketAddr)) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    with_listener(listener, accept_socks, handle, |_| run(endpoint));
}

fn accept_socks(stream: &mut TcpStream) {
    let mut greeting = [0; 3];
    stream.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [5, 1, 0]);
    stream.write_all(&[5, 0]).unwrap();
    let mut header = [0; 5];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(header[..4], [5, 1, 0, 3]);
    let mut target = vec![0; usize::from(header[4]) + 2];
    stream.read_exact(&mut target).unwrap();
    assert_eq!(target, b"esplora.test\0P");
    stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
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
        app.get_by_label(settings::CHECK_TOR)
            .accesskit_node()
            .is_disabled()
    );
    app.key_press(egui::Key::Escape);
    app.run();
    set_tor_route(&mut app, endpoint.ip(), endpoint.port());
    let size = vec2(500.0, 360.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let check_status = app.get_by_label("Tor-Prüfung noch nicht ausgeführt").rect();
    let led = app
        .get_by_role_and_label(Role::Image, "SOCKS-Verbindung noch nicht geprüft")
        .rect();
    assert!(viewport.contains_rect(check_status.union(led)));
    assert!(check_status.right() < led.left());

    open_network(&mut app);
    assert!(
        !app.get_by_label(settings::CHECK_TOR)
            .accesskit_node()
            .is_disabled()
    );
    edit_network_field(&mut app, "SOCKS-Port", "0");
    assert!(
        app.get_by_label(settings::CHECK_TOR)
            .accesskit_node()
            .is_disabled()
    );
    edit_network_field(&mut app, "SOCKS-Port", &endpoint.port().to_string());
    app.get_by_label(settings::CHECK_TOR).click();
    app.step();
    wait_for_check(&mut app);
    app.get_by_label("Tor-Prüfung fehlgeschlagen");
    app.get_by_role_and_label(Role::Image, "Verbindungsaufbau über SOCKS fehlgeschlagen");
    app.get_by_label_contains(&format!(
        "Tor-Prüfung · SOCKS-Endpunkt {endpoint} ist nicht erreichbar"
    ));
    assert!(app.query_by_label(status_bar::BLOCKED).is_none());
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
            app.state_mut().start_tor_check(&context);
            assert!(!app.state().tor_checks.is_running());
            app.get_by_label(privacy_notice::CONTINUE).click();
            app.step();
            let mut cutoff = cutoff_request.recv_timeout(server::WAIT).unwrap();
            open_network(&mut app);
            assert!(
                app.get_by_label(settings::CHECK_TOR)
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
            let route = app_state.route_id;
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
            app.get_by_label("Tor-Prüfung läuft");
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
            assert!(!app.state().layer_trace.is_running() && app.state().pending_start.is_none());
            release.send(()).unwrap();
            wait_for_check(&mut app);
            app.get_by_label("Tor-Ausgang nicht erkannt");
            app.get_by_label(status_bar::BLOCKED);

            finish_check_with(&mut app, Failed);
            app.get_by_label("Tor-Prüfung fehlgeschlagen");
            app.get_by_label("Zuletzt kein Tor-Ausgang erkannt");
            app.get_by_label(status_bar::BLOCKED);
            app.state_mut().load_history(&context);
            app.state_mut().trace_layer(0);
            assert!(!app.state().layer_trace.is_running() && app.state().pending_start.is_none());
            assert_eq!(requests.load(Ordering::Relaxed), count);

            apply_custom_url(&mut app, "https://other-esplora.test");
            app.get_by_label(status_bar::BLOCKED);
            set_tor_route(&mut app, other.ip(), other.port());
            assert!(app.state().can_load_history());
            app.get_by_label("Tor-Prüfung noch nicht ausgeführt");
            assert!(app.query_by_label(status_bar::BLOCKED).is_none());
            set_tor_route(
                &mut app,
                "::ffff:127.0.0.1".parse().unwrap(),
                endpoint.port(),
            );
            app.get_by_label("Tor-Prüfung fehlgeschlagen");
            app.get_by_label(status_bar::BLOCKED);
            assert!(!app.state().can_load_history());

            finish_check_with(&mut app, Recognized);
            app.get_by_label("Tor-Prüfung erfolgreich");
            assert!(app.state().can_load_history());
            assert!(app.query_by_label(status_bar::BLOCKED).is_none());
            app.get_by_label_contains("Netzwerkroute geändert");
            select_provider(&mut app, DataProvider::OFFLINE_LABEL);
            app.get_by_role_and_label(Role::Image, "Tor ausgeschaltet");
            assert!(app.query_by_label_contains("Tor-Prüfung").is_none());
            assert!(app.state().can_load_history());
        },
    );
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
        state.route_id,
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
