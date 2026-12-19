use std::{
    io::{BufRead, BufReader, ErrorKind, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
    time::Duration,
};

pub const WAIT: Duration = Duration::from_secs(5);

pub fn with_server(handle: impl FnMut(&str, &mut TcpStream) + Send, run: impl FnOnce(&str)) {
    with_listener(
        TcpListener::bind("127.0.0.1:0").unwrap(),
        |_| {},
        handle,
        run,
    );
}

pub fn with_listener(
    listener: TcpListener,
    mut prepare: impl FnMut(&mut TcpStream) + Send,
    mut handle: impl FnMut(&str, &mut TcpStream) + Send,
    run: impl FnOnce(&str),
) {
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
                        prepare(&mut stream);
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

pub fn reply(stream: &mut TcpStream, body: &[u8]) {
    reply_header(stream, "200 OK", body.len());
    stream.write_all(body).unwrap();
}

pub fn reply_header(stream: &mut TcpStream, status: &str, length: usize) {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
}
