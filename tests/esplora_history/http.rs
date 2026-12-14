use std::{
    io::{BufRead, BufReader, ErrorKind, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use bitcoin_genealogy_explorer::{HistoryRequest, esplora::HttpTransport};

use super::{
    ADDRESS, CUTOFF, Esplora, HistoryIssue, HistoryProgress, HistoryStatus, SCRIPT_HASH, Transport,
    TransportError, load_address_history, page_path, paginated_fixture,
};

const WAIT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[test]
fn loads_the_paginated_fixture_over_http() {
    let mut fixture = paginated_fixture();
    with_server(
        |path, stream| reply(stream, &fixture.get(path).unwrap()),
        |base_url| {
            let mut source = Esplora::new(HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap());
            let actual = load_address_history(ADDRESS, CUTOFF, &mut source).unwrap();
            let expected = paginated_fixture().load();
            assert_eq!(actual.cutoff, expected.cutoff);
            assert_eq!(actual.status, expected.status);
            assert_eq!(actual.outputs, expected.outputs);
        },
    );
}

#[test]
fn cancels_while_waiting_for_page_headers() {
    cancel_and_retry(false);
}

#[test]
fn cancels_while_waiting_for_the_rest_of_a_page_body() {
    cancel_and_retry(true);
}

fn cancel_and_retry(send_partial_body: bool) {
    let mut fixture = paginated_fixture();
    let mut stall_second_page = true;
    let (started, in_flight) = mpsc::channel();
    let (release, released) = mpsc::channel();
    with_server(
        move |path, stream| {
            let body = fixture.get(path).unwrap();
            if path == page_path(Some(24)) && stall_second_page {
                stall_second_page = false;
                if send_partial_body {
                    reply_header(stream, "200 OK", body.len());
                    stream.write_all(&body[..1]).unwrap();
                }
                started.send(()).unwrap();
                released.recv_timeout(REQUEST_TIMEOUT).unwrap();
                return;
            }
            reply(stream, &body);
        },
        |base_url| {
            let mut source = Esplora::new(HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap());
            let expected = paginated_fixture().load();
            let cancelled = AtomicBool::new(false);
            let (finished, result) = mpsc::channel();
            let first_page = HistoryProgress {
                verified_pages: 1,
                starting_outputs: 2,
            };

            thread::scope(|scope| {
                scope.spawn(|| {
                    let request = HistoryRequest::new(ADDRESS, CUTOFF).unwrap();
                    let mut progress = Vec::new();
                    let analysis = request
                        .load_cancellable(&mut source, &cancelled, |update| progress.push(update));
                    finished.send((analysis, progress)).unwrap();
                });

                let partial = (|| {
                    in_flight.recv_timeout(WAIT)?;
                    cancelled.store(true, Ordering::Relaxed);
                    result.recv_timeout(WAIT)
                })();
                release.send(()).unwrap();
                let (analysis, progress) =
                    partial.expect("history must return before server release");
                assert_eq!(progress, [first_page]);
                assert_eq!(analysis.cutoff(), CUTOFF);
                assert_eq!(
                    analysis.history_status(),
                    HistoryStatus::Interrupted(HistoryIssue::Cancelled)
                );
                assert!(!analysis.can_trace());
                let nodes = analysis.graph().nodes();
                assert_eq!(nodes.len(), 2);
                for (node, output) in nodes.iter().zip(&expected.outputs) {
                    assert_eq!(&node.output, output);
                    assert_eq!(node.layer, 0);
                    assert!(node.is_root);
                }
            });

            let retry = load_address_history(ADDRESS, CUTOFF, &mut source).unwrap();
            assert_eq!(retry.cutoff, expected.cutoff);
            assert_eq!(retry.status, expected.status);
            assert_eq!(retry.outputs, expected.outputs);
        },
    );
}

#[test]
fn maps_http_response_codes_to_the_existing_history_statuses() {
    let mut fixture = paginated_fixture();
    let mut responses = [
        "404 Not Found",
        "429 Too Many Requests",
        "503 Service Unavailable",
    ]
    .into_iter();
    with_server(
        |path, stream| {
            if path == page_path(Some(24)) {
                reply_header(stream, responses.next().unwrap(), 0);
            } else {
                reply(stream, &fixture.get(path).unwrap());
            }
        },
        |base_url| {
            let mut source = Esplora::new(HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap());
            for expected in [
                HistoryStatus::Unverifiable(HistoryIssue::HttpStatus(404)),
                HistoryStatus::Interrupted(HistoryIssue::HttpStatus(429)),
                HistoryStatus::Interrupted(HistoryIssue::HttpStatus(503)),
            ] {
                let actual = load_address_history(ADDRESS, CUTOFF, &mut source).unwrap();
                assert_eq!(actual.status, expected);
                assert_eq!(actual.outputs.len(), 2);
            }
        },
    );
}

#[test]
fn times_out_an_incomplete_body() {
    let (release, released) = mpsc::channel();
    with_server(
        move |path, stream| {
            assert_eq!(path, format!("/scripthash/{SCRIPT_HASH}"));
            reply_header(stream, "200 OK", 64);
            stream.write_all(b"0").unwrap();
            released.recv_timeout(WAIT).unwrap();
        },
        |base_url| {
            let mut source =
                Esplora::new(HttpTransport::new(base_url, Duration::from_millis(250)).unwrap());
            let result = load_address_history(ADDRESS, CUTOFF, &mut source);
            release.send(()).unwrap();
            assert_eq!(
                result.unwrap().status,
                HistoryStatus::Interrupted(HistoryIssue::Unavailable)
            );
        },
    );
}

#[test]
fn returns_redirect_status_without_following_it() {
    with_server(
        |path, stream| {
            assert_eq!(path, "/redirect");
            stream
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: /api/target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        },
        |base_url| {
            let mut transport = HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap();
            assert_eq!(
                transport.get("/redirect"),
                Err(TransportError::HttpStatus(302))
            );
        },
    );
}

fn with_server(mut handle: impl FnMut(&str, &mut TcpStream) + Send, run: impl FnOnce(&str)) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    thread::scope(|scope| {
        let (stop, stopped) = mpsc::channel::<()>();
        scope.spawn(move || {
            loop {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_read_timeout(Some(WAIT)).unwrap();
                        stream.set_write_timeout(Some(WAIT)).unwrap();
                        let path = request_path(&stream);
                        handle(
                            path.strip_prefix("/api").expect("missing API prefix"),
                            &mut stream,
                        );
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        if stopped.recv_timeout(Duration::from_millis(1))
                            != Err(mpsc::RecvTimeoutError::Timeout)
                        {
                            break;
                        }
                    }
                    Err(error) => panic!("accept failed: {error}"),
                }
            }
        });
        run(&format!("http://{address}/api/"));
        drop(stop);
    });
}

fn request_path(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).unwrap();
    let mut words = request.split_whitespace();
    assert_eq!(words.next(), Some("GET"));
    let path = words.next().expect("missing request path");
    let mut header = String::new();
    loop {
        assert!(reader.read_line(&mut header).unwrap() > 0);
        if header == "\r\n" {
            return path.to_owned();
        }
        header.clear();
    }
}

fn reply(stream: &mut TcpStream, body: &[u8]) {
    reply_header(stream, "200 OK", body.len());
    stream.write_all(body).unwrap();
}

fn reply_header(stream: &mut TcpStream, status: &str, length: usize) {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
}
