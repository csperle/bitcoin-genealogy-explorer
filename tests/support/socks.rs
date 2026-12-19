use std::io::{Read, Write};
use std::net::TcpStream;

pub fn read_named_socks_target(stream: &mut TcpStream, hostname: &str, port: u16) {
    let mut greeting = [0; 3];
    stream.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [5, 1, 0]);
    stream.write_all(&[5, 0]).unwrap();
    let mut header = [0; 5];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(header, [5, 1, 0, 3, hostname.len() as u8]);
    let mut target = vec![0; hostname.len() + 2];
    stream.read_exact(&mut target).unwrap();
    assert_eq!(&target[..hostname.len()], hostname.as_bytes());
    assert_eq!(&target[hostname.len()..], &port.to_be_bytes());
}
