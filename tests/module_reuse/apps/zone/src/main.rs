//! A read-only zone display. The fixture owns an ephemeral loopback
//! port. It accepts only model checks and the five zone queries.
use denon_client::{
    Power, Receiver,
    reply::{IDENTITY, MAIN_ZONE, Query},
    sample::{self, http},
};
use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

fn main() -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let peer = thread::spawn(move || serve(listener));
    let mut receiver = Receiver::new("127.0.0.1", "AVR-X3900H", port);

    let playing = receiver.read_zone().expect("initial zone");
    assert_eq!(playing.power, Power::On);
    assert_eq!(playing.input, "MPLAY");
    assert_eq!(playing.db, Some(-43.0));
    println!("{} at {} dB", playing.input, playing.db.unwrap());

    // None means unavailable. Never keep displaying the last volume
    // as current, or infer standby from lack of a reply.
    assert!(receiver.read_zone().is_none(), "interrupted zone");
    assert!(receiver.read_zone().is_none(), "unexpected model");
    println!("No reading after a disconnect or a change of receiver");

    let fresh = receiver.read_zone().expect("receiver returned");
    assert_eq!(fresh.power, Power::Standby);
    assert_eq!(fresh.db, None);
    println!("Standby confirmed by a fresh reading");
    peer.join().expect("fixture failed")
}

fn connection(listener: &TcpListener, query: Query) -> io::Result<TcpStream> {
    let limit = Duration::from_secs(5);
    let start = Instant::now();
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && start.elapsed() < limit => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(e) => return Err(e),
        }
    };
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(limit))?;
    stream.set_write_timeout(Some(limit))?;
    assert_eq!(
        http::receive(&mut stream, &[(query, ())]),
        Some(()),
        "unexpected request for {}",
        query.path
    );
    Ok(stream)
}

fn serve(listener: TcpListener) -> io::Result<()> {
    // WinHTTP cannot vouch for connection reuse. Expect a model check
    // before every read. There must be no zone request on a mismatch.
    listener.set_nonblocking(true)?;
    let answer = |query, body: &[u8]| http::reply(&mut connection(&listener, query)?, 200, body);
    answer(IDENTITY, sample::MODEL)?;
    answer(MAIN_ZONE, sample::PLAYER)?;
    answer(IDENTITY, sample::MODEL)?;
    connection(&listener, MAIN_ZONE)?.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Length: 128\r\nConnection: close\r\n\r\n<rx><cmd>",
    )?;
    answer(
        IDENTITY,
        b"<Device_Info><ModelName>Other</ModelName></Device_Info>",
    )?;
    answer(IDENTITY, sample::MODEL)?;
    answer(MAIN_ZONE, sample::STANDBY)
}
