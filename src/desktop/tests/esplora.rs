use std::{
    collections::HashMap,
    io::{ErrorKind, Read},
};

use bitcoin::{Address, Network};
use bitcoin_genealogy_explorer::esplora::{Esplora, EsploraInputSource, HttpTransport};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::super::privacy_notice;
use super::*;

#[path = "../../../tests/support/esplora_http.rs"]
mod server;
use server::{reply, reply_header, with_server};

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
fn opens_the_selected_transaction_and_block_in_the_configured_explorer() {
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
            let mut app = esplora_app(url);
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
                app.get_by_label("Transaktion und Block").click();
                app.run();
                for (link, url) in [
                    ("Transaktion in mempool.space öffnen", &transaction_url),
                    ("Block in mempool.space öffnen", &block_url),
                ] {
                    app.get_by_role_and_label(Role::Link, link).scroll_to_me();
                    app.run();
                    app.get_by_role_and_label(Role::Link, link).click();
                    app.step();
                    assert!(app.output().platform_output.commands.iter().any(
                        |command| matches!(command, egui::OutputCommand::OpenUrl(open) if open.url == *url)
                    ));
                }
            }
        },
    );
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
            let LayerTrace::Running { progress, .. } = &app.state().layer_trace else {
                panic!("expected a running layer");
            };
            let progress = Arc::clone(progress);
            app.get_by_role_and_label(Role::Button, "Abbrechen").click();
            app.step();
            finish_layer(&mut app);
            assert!(app.query_by_role(Role::ProgressIndicator).is_none());
            let progress = progress.lock().unwrap().unwrap();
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
fn custom_url_changes_take_effect_on_the_next_run_even_at_the_same_cutoff() {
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
    with_server(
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
        |first_url| {
            with_server(
                |path, stream| {
                    second_paths.lock().unwrap().push(path.to_owned());
                    reply(stream, response(path));
                },
                |second_url| {
                    let mut app = app_harness(|context| crate::create_app(context).unwrap());
                    select_provider(&mut app, DataProvider::OFFLINE_LABEL);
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
                    app.get_by_label(DataProvider::OFFLINE_LABEL);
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
                },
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
                (
                    ProviderId::new("blockstream"),
                    DataProvider::blockstream().unwrap(),
                ),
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
        app.state().configured_provider.online_endpoint(),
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
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .click();
    app.run();
    app.get_by_role_and_label(Role::TextInput, settings::API_URL)
        .click();
    app.run();
    app.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    app.event(egui::Event::Text(endpoint.to_owned()));
    app.run();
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
