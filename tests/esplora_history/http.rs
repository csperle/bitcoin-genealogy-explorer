use std::{
    io::Write,
    net::TcpStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use bitcoin_genealogy_explorer::{
    AnalysisStart, AnalysisStartProgress, BlockListProgress, ChainCutoff, HistoryError,
    HistoryRequest, esplora::HttpTransport,
};
use serde_json::json;

use super::{
    ADDRESS, CUTOFF, Esplora, FixtureTransport, HistoryIssue, HistoryProgress, HistoryStatus,
    SCRIPT_HASH, Transport, TransportError, at_block, load_address_history, page_path,
    paginated_fixture, transactions,
};

#[path = "../support/esplora_http.rs"]
mod server;
use server::{WAIT, reply, reply_header, with_server};
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const TIP_PATH: &str = "/blocks/tip/hash";
const NEW_CUTOFF: ChainCutoff = ChainCutoff {
    height: 102,
    hash: [102; 32],
};

#[test]
fn reads_a_new_cutoff_for_each_analysis_start() {
    let [coinbase, _] = transactions();
    let mut payment = coinbase.clone();
    payment["txid"] = json!(super::hash(2));
    payment["vout"] = json!([coinbase["vout"][0]]);
    let mut history = FixtureTransport::new(2, 3, 0);
    history.page(None, &[at_block(payment, 102), at_block(coinbase, 101)]);
    history.block_txids(101, [1]);
    history.block_txids(102, [2]);
    let mut tip = CUTOFF;
    let mut awaiting_block = None;
    with_server(
        |path, stream| {
            if path == TIP_PATH {
                assert!(awaiting_block.replace(tip).is_none());
                reply(stream, format!("{}\n", hex::encode(tip.hash)).as_bytes());
            } else if let Some(cutoff) = awaiting_block.take() {
                assert_eq!(path, block_path(cutoff));
                reply_block(stream, cutoff);
            } else {
                // The history includes a payment mined after the first cutoff was fixed.
                tip = NEW_CUTOFF;
                reply(stream, &history.get(path).unwrap());
            }
        },
        |base_url| {
            let mut source = Esplora::new(HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap());
            let cancelled = AtomicBool::new(false);
            let mut progress = Vec::new();
            let first = AnalysisStart::new(ADDRESS)
                .unwrap()
                .load_cancellable(&mut source, &cancelled, |update| progress.push(update))
                .unwrap();
            assert_eq!(first.cutoff(), CUTOFF);
            assert!(first.can_trace());
            assert_eq!(first.graph().nodes().len(), 2);
            assert!(
                first
                    .graph()
                    .nodes()
                    .iter()
                    .all(|node| node.output.block_height == CUTOFF.height)
            );
            assert_eq!(
                progress,
                [
                    AnalysisStartProgress::CutoffResolved(CUTOFF),
                    AnalysisStartProgress::History(HistoryProgress {
                        verified_pages: 0,
                        starting_outputs: 0,
                        block_lists: Some(BlockListProgress {
                            loaded: 0,
                            total: 1
                        }),
                    }),
                    AnalysisStartProgress::History(HistoryProgress {
                        verified_pages: 0,
                        starting_outputs: 2,
                        block_lists: Some(BlockListProgress {
                            loaded: 1,
                            total: 1
                        }),
                    }),
                    AnalysisStartProgress::History(HistoryProgress {
                        verified_pages: 1,
                        starting_outputs: 2,
                        block_lists: Some(BlockListProgress {
                            loaded: 1,
                            total: 1
                        }),
                    }),
                ]
            );

            let second = AnalysisStart::new(ADDRESS)
                .unwrap()
                .load_cancellable(&mut source, &cancelled, |_| {})
                .unwrap();
            assert_eq!(second.cutoff(), NEW_CUTOFF);
            assert!(second.can_trace());
            assert_eq!(second.graph().nodes().len(), 3);
            assert!(
                second
                    .graph()
                    .nodes()
                    .iter()
                    .any(|node| node.output.block_height == NEW_CUTOFF.height)
            );
        },
    );
}

#[test]
fn rejects_invalid_or_inconsistent_cutoff_responses() {
    let tip_hash = hex::encode(CUTOFF.hash);
    let mut block_responses = [
        json!({"id": tip_hash}),
        json!({"id": tip_hash, "height": -1}),
        json!({"id": "invalid", "height": CUTOFF.height}),
        json!({"id": hex::encode(NEW_CUTOFF.hash), "height": CUTOFF.height}),
    ]
    .into_iter();
    let mut first_tip_request = true;
    with_server(
        |path, stream| {
            if path == TIP_PATH {
                if std::mem::take(&mut first_tip_request) {
                    reply(stream, b"invalid");
                } else {
                    reply(stream, tip_hash.as_bytes());
                }
            } else {
                assert_eq!(path, block_path(CUTOFF));
                reply(
                    stream,
                    &serde_json::to_vec(&block_responses.next().unwrap()).unwrap(),
                );
            }
        },
        |base_url| {
            let mut source = Esplora::new(HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap());
            for issue in [HistoryIssue::InvalidResponse; 4]
                .into_iter()
                .chain([HistoryIssue::InconsistentHistory])
            {
                assert_eq!(
                    AnalysisStart::new(ADDRESS)
                        .unwrap()
                        .load_cancellable(&mut source, &AtomicBool::new(false), |_| {
                            panic!("invalid cutoff must not report progress")
                        })
                        .err(),
                    Some(HistoryError::Unverifiable(issue))
                );
            }
        },
    );
}

#[test]
fn cancels_an_in_flight_cutoff_request() {
    let (started, in_flight) = mpsc::channel();
    let (release, released) = mpsc::channel();
    with_server(
        move |path, stream| {
            if path == TIP_PATH {
                reply(stream, hex::encode(CUTOFF.hash).as_bytes());
                return;
            }
            assert_eq!(path, block_path(CUTOFF));
            started.send(()).unwrap();
            released.recv_timeout(REQUEST_TIMEOUT).unwrap();
        },
        |base_url| {
            let mut source = Esplora::new(HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap());
            let cancelled = AtomicBool::new(false);
            let (finished, result) = mpsc::channel();
            thread::scope(|scope| {
                scope.spawn(|| {
                    let outcome = AnalysisStart::new(ADDRESS).unwrap().load_cancellable(
                        &mut source,
                        &cancelled,
                        |_| panic!("cancelled cutoff must not report progress"),
                    );
                    finished.send(outcome.err()).unwrap();
                });
                let actual = (|| {
                    in_flight.recv_timeout(WAIT)?;
                    cancelled.store(true, Ordering::Relaxed);
                    result.recv_timeout(WAIT)
                })();
                release.send(()).unwrap();
                assert_eq!(
                    actual.expect("cutoff lookup must return before server release"),
                    Some(HistoryError::Interrupted(HistoryIssue::Cancelled))
                );
            });
        },
    );
}

#[test]
fn times_out_a_cutoff_request_with_an_incomplete_body() {
    let (release, released) = mpsc::channel();
    with_server(
        move |path, stream| {
            assert_eq!(path, TIP_PATH);
            reply_header(stream, "200 OK", 64);
            stream.write_all(b"0").unwrap();
            released.recv_timeout(WAIT).unwrap();
        },
        |base_url| {
            let mut source =
                Esplora::new(HttpTransport::new(base_url, Duration::from_millis(250)).unwrap());
            let actual = source.latest_cutoff(&AtomicBool::new(false));
            release.send(()).unwrap();
            assert_eq!(
                actual,
                Err(HistoryError::Interrupted(HistoryIssue::Unavailable))
            );
        },
    );
}

fn block_path(cutoff: ChainCutoff) -> String {
    format!("/block/{}", hex::encode(cutoff.hash))
}

fn reply_block(stream: &mut TcpStream, cutoff: ChainCutoff) {
    let block = json!({"id": hex::encode(cutoff.hash), "height": cutoff.height});
    reply(stream, &serde_json::to_vec(&block).unwrap());
}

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
                assert!(progress.is_empty());
                assert_eq!(analysis.cutoff(), CUTOFF);
                assert_eq!(
                    analysis.history_status(),
                    HistoryStatus::Interrupted(HistoryIssue::Cancelled)
                );
                assert!(!analysis.can_trace());
                assert!(analysis.graph().nodes().is_empty());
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
            for (expected, output_count) in [
                (
                    HistoryStatus::Unverifiable(HistoryIssue::HttpStatus(404)),
                    2,
                ),
                (HistoryStatus::Interrupted(HistoryIssue::HttpStatus(429)), 0),
                (HistoryStatus::Interrupted(HistoryIssue::HttpStatus(503)), 0),
            ] {
                let actual = load_address_history(ADDRESS, CUTOFF, &mut source).unwrap();
                assert_eq!(actual.status, expected);
                assert_eq!(actual.outputs.len(), output_count);
            }
        },
    );
}

#[test]
fn overlaps_three_requests_then_retries_and_spaces_serial_requests_across_clones() {
    let mut first_wave = Vec::new();
    let mut seen = Vec::new();
    with_server(
        |path, stream| {
            seen.push((path.to_owned(), Instant::now()));
            if seen.len() <= 3 {
                first_wave.push((path.to_owned(), stream.try_clone().unwrap()));
                if first_wave.len() == 3 {
                    // No request can complete until all three have arrived.
                    for (path, mut stream) in first_wave.drain(..) {
                        if path == "/b" {
                            stream.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        } else {
                            reply(&mut stream, path.as_bytes());
                        }
                    }
                }
            } else {
                reply(stream, path.as_bytes());
            }
        },
        |base_url| {
            let mut transport = HttpTransport::new(base_url, Duration::from_secs(3)).unwrap();
            let mut clone = transport.clone();
            let paths = ["/a", "/b", "/c", "/d", "/e"].map(str::to_owned);
            let mut received = Vec::new();
            transport.get_many_cancellable(&paths, &AtomicBool::new(false), &mut |body| {
                received.push(body.unwrap());
                true
            });
            assert_eq!(received, paths.map(String::into_bytes));
            assert_eq!(clone.get("/f").unwrap(), b"/f");
        },
    );
    let first_wave: std::collections::BTreeSet<_> =
        seen[..3].iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(first_wave, ["/a", "/b", "/c"].into());
    assert_eq!(
        seen[3..]
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["/b", "/d", "/e", "/f"]
    );
    assert!(seen[3].1.duration_since(seen[2].1) >= Duration::from_secs(1));
    assert!(
        seen[3..]
            .windows(2)
            .all(|pair| pair[1].1.duration_since(pair[0].1) >= Duration::from_millis(500))
    );
}

#[test]
fn cancels_during_retry_after_wait_without_sending_another_request() {
    let (sent, throttled) = mpsc::channel();
    with_server(
        |path, stream| {
            assert_eq!(path, "/throttle");
            stream.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 60\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            sent.send(()).unwrap();
        },
        |base_url| {
            let mut transport = HttpTransport::new(base_url, REQUEST_TIMEOUT).unwrap();
            let cancelled = AtomicBool::new(false);
            let (done, completion) = mpsc::channel();
            thread::scope(|scope| {
                scope.spawn(|| {
                    let result = transport.get_cancellable("/throttle", &cancelled);
                    done.send(result).unwrap();
                });
                throttled.recv_timeout(WAIT).unwrap();
                assert_eq!(
                    completion.recv_timeout(Duration::from_millis(100)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                );
                cancelled.store(true, Ordering::Relaxed);
                assert_eq!(
                    completion.recv_timeout(WAIT).unwrap(),
                    Err(TransportError::Cancelled)
                );
            });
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
