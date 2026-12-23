mod browser;
mod fixtures;
mod history;
mod layers;
mod privacy;
mod settings;
mod tor;

#[path = "../../../tests/support/socks.rs"]
mod socks;

use std::{
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
};

use bitcoin_genealogy_explorer::esplora::{Esplora, EsploraInputSource, HttpTransport};
use fixtures::*;

use super::super::{browser as browser_ui, privacy_notice, settings as settings_ui};
use super::*;

#[path = "../../../tests/support/esplora_http.rs"]
mod server;
use server::{reply, reply_header, with_listener, with_server};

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

fn edit_custom_url(app: &mut Harness<'_, ExplorerApp>, endpoint: &str) {
    app.get_by_role_and_label(Role::Button, settings_ui::TITLE)
        .click();
    app.run();
    if app.state().preferences.route.is_none() {
        app.get_by_label(settings_ui::DIRECT_MODE).click();
        app.run();
    }
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .scroll_to_me();
    app.run();
    app.get_by_role_and_label(Role::RadioButton, CUSTOM_ESPLORA_LABEL)
        .click();
    app.run();
    edit_network_field(app, settings_ui::API_URL, endpoint);
}

fn apply_custom_url(app: &mut Harness<'_, ExplorerApp>, endpoint: &str) {
    edit_custom_url(app, endpoint);
    app.get_by_label(settings_ui::APPLY).click();
    app.run();
    assert!(app.query_by_label(settings_ui::API_URL).is_none());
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

const TOR_API: &str = "http://esplora.test/api";
const TOR_MODE: &str = settings_ui::TOR_MODE;

fn open_network(app: &mut Harness<'_, ExplorerApp>) {
    app.get_by_label(settings_ui::TITLE).click();
    app.run();
}

fn set_tor_route(app: &mut Harness<'_, ExplorerApp>, address: IpAddr, port: u16) {
    open_network(app);
    app.get_by_label(TOR_MODE).click();
    app.run();
    edit_network_field(
        app,
        "Tor SOCKS-Adresse (siehe README)",
        &address.to_string(),
    );
    edit_network_field(app, "SOCKS-Port", &port.to_string());
    app.get_by_label(settings_ui::APPLY).click();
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
    socks::read_named_socks_target(stream, "esplora.test", 80);
    stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
}
