//! Local HTTP peer, no installed player. Requests are compared with
//! captures from the independent Python fixture using panacotta 0.2.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

fn serve(script: &'static [(&'static str, &'static str)]) -> (Observer, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let observer = Observer::at(Ipv4Addr::LOCALHOST, listener.local_addr().unwrap().port());
    let task = thread::Builder::new().stack_size(16384).spawn(move || {
        for &(command, row) in script {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
                assert!(headers.len() < 4096);
            }
            assert!(headers.starts_with("POST /WAN/dvdr/dvdr_ctrl.cgi HTTP/1.1\r\n"));
            let headers = headers.to_ascii_lowercase();
            assert!(headers.contains("\r\nuser-agent: mei-lan-remote-call\r\n"));
            assert!(headers.contains("\r\ncontent-type: application/x-www-form-urlencoded\r\n"));
            assert!(!headers.contains("authorization"));
            let n = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let expected = format!("cCMD_{command}.x=100&cCMD_{command}.y=100");
            assert_eq!(n, expected.len());
            let mut body = vec![0; n];
            reader.read_exact(&mut body).unwrap();
            assert_eq!(body, expected.as_bytes());
            let response = match row {
                "FE" => "FE\r\n".into(),
                "redirect" => {
                    stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    continue;
                }
                "truncated" => {
                    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 128\r\nConnection: close\r\n\r\n00,\"\",1\r\n1,22,0,0\r\n").unwrap();
                    continue;
                }
                "large" => "x".repeat(2049),
                _ => format!("00,\"\",1\r\n{row}\r\n"),
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            )
            .unwrap();
        }
    }).unwrap();
    (observer, task)
}

#[cfg_attr(test, test)]
pub(super) fn limited_observer_drops_elapsed_mode_after_a_disconnect() {
    let (mut player, server) = serve(&[
        ("PST", "1,82,0,0"),
        ("GET_STATUS", "FE"),
        ("PST", "2,85,0,0"),
        ("PST", "0,-2,0,0"),
        ("PST", "FE"),
        ("PST", "1,4,0,0"),
        ("GET_STATUS", "0,0,0,4,123"),
    ]);
    let a = player.read().unwrap();
    assert_eq!(
        (a.state, a.position_ms, a.duration_ms),
        (State::Playing, Some(82000), None)
    );
    let b = player.read().unwrap();
    assert_eq!(
        (b.state, b.position_ms, b.duration_ms),
        (State::Paused, Some(85000), None)
    );
    assert_eq!(player.read().unwrap().state, State::Stopped);
    assert!(player.read().is_none());
    assert_eq!(player.read().unwrap().duration_ms, Some(123000));
    server.join().unwrap();
}

#[cfg_attr(test, test)]
pub(super) fn failed_reads_never_reuse_the_last_title_or_report_power() {
    let (mut player, server) = serve(&[
        ("PST", "2,40,0,0"),
        ("GET_STATUS", "0,0,0,40,80"),
        ("PST", "0,0,0,0"),
        ("GET_STATUS", "redirect"),
        ("PST", "1,0,0,0"),
        ("GET_STATUS", "bad"),
        ("PST", "large"),
        ("PST", "truncated"),
        ("PST", "0,0,0,0"),
        ("GET_STATUS", "0,0,0,0,0"),
    ]);
    assert_eq!(player.read().unwrap().duration_ms, Some(80000));
    for _ in 0..3 {
        assert!(player.read().is_none());
    }
    // The SDK reports a connection error on the intentionally short
    // response. Keep it separate from all the successful requests.
    println!("Panasonic short body begins.");
    assert!(player.read().is_none());
    println!("Panasonic short body rejected.");
    assert_eq!(player.read().unwrap().state, State::Standby);
    server.join().unwrap();
}
