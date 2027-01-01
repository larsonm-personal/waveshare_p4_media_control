use super::*;
use std::{cell::Cell, net::TcpListener, thread};

const HOST: &str = "127.0.0.1";
const PATH: &str = "/goform/formiPhoneAppVolume.xml?1+-45.5";

fn exchange(cancel: bool, reply: &'static [u8]) -> SendResult {
    let listener = TcpListener::bind((HOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut buf = [0; 256];
        let mut seen = Vec::new();
        while !seen.ends_with(b"\r\n\r\n") {
            let count = stream.read(&mut buf).unwrap();
            if count == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..count]);
        }
        if cancel {
            assert!(seen.is_empty(), "even the GET line can change volume");
        } else {
            assert_eq!(
                seen,
                format!("GET {PATH} HTTP/1.1\r\nHost: {HOST}:{port}\r\nConnection: close\r\n\r\n")
                    .as_bytes()
            );
            stream.write_all(reply).unwrap();
        }
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err(), "a command was retried");
    });
    let once = Cell::new(false);
    let result = send(HOST, port, PATH, now() + 1500, || {
        once.replace(true) && cancel
    });
    peer.join().unwrap();
    result
}

#[test]
fn revoked_after_open_sends_no_bytes() {
    assert_eq!(exchange(true, b""), SendResult::Skipped);
}

#[test]
fn only_complete_success_acknowledges_one_get() {
    for reply in [
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".as_slice(),
        b"HTTP/1.0 200 OK\r\n\r\nOK",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nOK\r\n0\r\n\r\n",
    ] {
        assert_eq!(exchange(false, reply), SendResult::Acknowledged);
    }
    for reply in [
        b"".as_slice(),
        b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /elsewhere\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab",
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nab",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nOK\r\n",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffff\r\n",
    ] {
        assert_eq!(exchange(false, reply), SendResult::Uncertain);
    }
}

#[test]
fn fragmented_bodies_trailers_and_bounds() {
    fn ack(bytes: &[u8]) -> bool {
        accepted(&mut BufReader::with_capacity(1, bytes)).is_some()
    }
    assert!(ack(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK"));
    assert!(ack(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nO\r\n1\r\nK\r\n0\r\nResult: yes\r\n\r\n"));
    assert!(!ack(
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
    ));
    assert!(!ack(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\naXX0\r\n\r\n"
    ));
    let huge_header = format!("HTTP/1.1 200 OK\r\nX-Long: {}\r\n\r\n", "a".repeat(HEAD));
    assert!(!ack(huge_header.as_bytes()));
    let mut full = b"HTTP/1.0 200 OK\r\n\r\n".to_vec();
    full.resize(full.len() + MAX_REPLY, 0);
    assert!(accepted(&mut full.as_slice()).is_some());
    full.push(0);
    assert!(accepted(&mut full.as_slice()).is_none());
}
