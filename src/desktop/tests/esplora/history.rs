use super::*;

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
