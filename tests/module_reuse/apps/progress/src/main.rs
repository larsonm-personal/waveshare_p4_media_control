//! A playback indicator with a recorded HEOS stream and a hard disconnect.
use player_clients::heos::{Gap, Observer, Progress};
use std::io::{self, Read, Write};

const ADDRESS: &str = "192.0.2.8";

fn main() {
    let playing = observe(42, "play", true);
    assert_eq!(playing.state, "PLAYING");
    assert_eq!(playing.position, Some(2500));
    println!("Playing at 2500 ms before disconnect");

    // The host address survived the restart, but its player ID did not.
    let resumed = observe(73, "pause", false);
    assert_eq!(resumed.state, "PAUSED");
    assert_eq!(resumed.position, None);
    assert_eq!(resumed.duration, None);
    println!("Paused after rediscovery, no position reported");
}

fn observe(pid: u32, state: &str, with_position: bool) -> Progress {
    let mut tape = recording(pid, state, with_position);
    let running = || false;
    let mut session = Observer::connected(ADDRESS, &mut tape, &running).unwrap();
    let mut last = None;
    loop {
        match session.poll(&running) {
            Ok(Some(progress)) => last = Some(progress),
            Ok(None) => continue, // A partial line is not a gap.
            Err(Gap::Unavailable) => break,
            Err(gap) => panic!("unexpected HEOS gap: {gap:?}"),
        }
    }
    assert_eq!(session.poll(&running), Err(Gap::Unavailable));
    drop(session);
    assert!(tape.input.is_empty());
    // Only discovery, event registration and read requests are allowed.
    let expected = format!(
        "heos://player/get_players\r\n\
         heos://system/register_for_change_events?enable=on\r\n\
         heos://player/get_play_state?pid={pid}\r\n\
         heos://player/get_now_playing_media?pid={pid}\r\n"
    );
    assert_eq!(tape.output, expected.as_bytes());
    last.expect("reading before the disconnect")
}

// Split replies across polls, including one idle read and an incomplete
// line at EOF. The application never has to reassemble protocol frames.
struct Tape {
    input: std::collections::VecDeque<u8>,
    output: Vec<u8>,
    idle: bool,
}

impl Read for Tape {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if std::mem::take(&mut self.idle) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let chunk = 17.min(bytes.len());
        self.input.read(&mut bytes[..chunk])
    }
}

impl Write for Tape {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn recording(pid: u32, state: &str, with_position: bool) -> Tape {
    let mut lines = vec![
        format!(
            r#"{{"heos":{{"command":"player/get_players"}},"payload":[{{"ip":"192.0.2.9","pid":5}},{{"ip":"{ADDRESS}","pid":{pid}}}]}}"#
        ),
        r#"{"heos":{"command":"system/register_for_change_events","result":"success"}}"#.into(),
        format!(
            r#"{{"heos":{{"command":"player/get_play_state","message":"pid={pid}&state={state}"}}}}"#
        ),
    ];
    if with_position {
        lines.push(format!(r#"{{"heos":{{"command":"event/player_now_playing_progress","message":"pid={pid}&cur_pos=2500&duration=60000"}}}}"#));
    }
    lines.push(r#"{"heos":{"command":"event/"#.into());
    Tape {
        input: lines.join("\r\n").into_bytes().into(),
        output: Vec::new(),
        idle: true,
    }
}
