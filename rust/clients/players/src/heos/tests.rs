use super::*;

const LIST: &str =
    r#"{"heos":{"command":"player/get_players"},"payload":[{"ip":"receiver","pid":42}]}"#;
const ACK: &str = r#"{"heos":{"command":"system/register_for_change_events","result":"success"}}"#;
const PLAY: &str = r#"{"heos":{"command":"player/get_play_state","message":"pid=42&state=play"}}"#;
const PAUSE: &str =
    r#"{"heos":{"command":"player/get_play_state","message":"pid=42&state=pause"}}"#;
const POSITION: &str = r#"{"heos":{"command":"event/player_now_playing_progress","message":"pid=42&cur_pos=100&duration=500"}}"#;

const CHANGE: &str =
    r#"{"heos":{"command":"event/player_now_playing_changed","message":"pid=42"}}"#;
const MEDIA: &str = r#"{"heos":{"command":"player/get_now_playing_media","message":"pid=42"},"payload":{"sid":17}}"#;

fn playing() -> Observer {
    let mut s = listing();
    for line in [LIST, ACK, PLAY] {
        answer(&mut s, 1, line);
    }
    s
}

#[test]
fn stale_metadata_cannot_cross_track_changes_or_erase_new_progress() {
    let mut s = playing();
    answer(&mut s, 2, POSITION);
    for (at, revision) in [(3, 1), (4, 2)] {
        let changed = answer(&mut s, at, CHANGE).unwrap();
        assert_eq!(changed.revision, revision);
        assert_eq!((changed.source, changed.position), (None, None));
    }
    assert_eq!(s.socket.0.writes.len(), 1);
    assert_eq!(answer(&mut s, 5, POSITION).unwrap().position, Some(100));
    assert_eq!(answer(&mut s, 6, &MEDIA.replace("42", "7")), None);
    let late = answer(&mut s, 7, MEDIA).unwrap();
    assert_eq!((late.source, late.position), (None, Some(100)));
    assert_eq!(s.socket.0.writes.len(), 2);
    assert_eq!(
        s.socket.0.writes[1],
        b"heos://player/get_now_playing_media?pid=42\r\n"
    );
    let current = answer(&mut s, 8, &MEDIA.replace("17", "29")).unwrap();
    assert_eq!((current.source, current.revision), (Some(29), 2));
    assert_eq!(answer(&mut s, 9, MEDIA), None);
    assert_eq!(s.player.progress().unwrap().source, Some(29));
    assert_eq!(s.poll_at(QUIET + 5, &|| false), Ok(None));
    assert_eq!(answer(&mut s, QUIET + 6, PLAY).unwrap().position, None);
}

#[test]
fn still_missing_old_metadata_forces_fresh_discovery_only_after_a_change() {
    let mut s = playing();
    answer(&mut s, 2, POSITION);
    assert_eq!(s.poll_at(ANSWER + 3, &|| false), Ok(None));
    answer(&mut s, ANSWER + 4, CHANGE);
    answer(&mut s, ANSWER * 2 + 3, CHANGE);
    assert_eq!(s.poll_at(ANSWER * 2 + 4, &|| false), Err(Gap::Unavailable));
}

#[test]
fn resume_discards_a_paused_clock_and_stop_ignores_late_progress() {
    let mut s = playing();
    answer(&mut s, 2, POSITION);
    assert_eq!(answer(&mut s, 3, PAUSE).unwrap().position, Some(100));
    assert_eq!(answer(&mut s, 4, PLAY).unwrap().position, None);
    let live = answer(&mut s, 5, &POSITION.replace("500", "0")).unwrap();
    assert_eq!((live.position, live.duration), (Some(100), None));
    let stop = PLAY.replace("=play", "=stop");
    assert_eq!(answer(&mut s, 6, &stop).unwrap().position, None);
    assert_eq!(answer(&mut s, 7, POSITION), None);
    assert_eq!(answer(&mut s, 8, PLAY).unwrap().position, None);
}

#[test]
fn a_second_address_match_with_missing_id_is_still_ambiguous() {
    let mut s = listing();
    let ambiguous = LIST.replace("}]", r#"},{"ip":"receiver"}]"#);
    s.socket
        .0
        .replies
        .push_back(format!("{ambiguous}\r\n").into_bytes());
    assert_eq!(s.poll_at(1, &|| false), Err(Gap::NoMatch));
    assert!(s.socket.0.writes.is_empty());
}

fn listing() -> Observer {
    let mut s = Observer::new("receiver", Device(platform::Socket::default()));
    s.next = ANSWER;
    s.socket.0.active = true;
    s
}
fn answer(s: &mut Observer, at: u64, line: &str) -> Option<Progress> {
    s.socket
        .0
        .replies
        .push_back(format!("{line}\r\n").into_bytes());
    s.poll_at(at, &|| false).unwrap()
}

#[test]
fn requires_a_valid_list_subscription_and_known_state() {
    let mut s = listing();
    assert_eq!(s.poll_at(ANSWER, &|| false), Err(Gap::DiscoveryTimeout));
    for missing in [ACK, PLAY] {
        let mut s = listing();
        for line in [LIST, ACK, PLAY, POSITION] {
            if missing != line {
                assert_eq!(answer(&mut s, 1, line), None);
            }
        }
        assert_eq!(s.poll_at(ANSWER + 1, &|| false), Err(Gap::StateTimeout));
    }
    let mut s = listing();
    s.host = "other".into();
    s.socket
        .0
        .replies
        .push_back(format!("{LIST}\r\n").into_bytes());
    assert_eq!(s.poll_at(10, &|| false), Err(Gap::NoMatch));
    assert!(s.socket.0.writes.is_empty());
}

#[test]
fn position_expires_while_playing_but_a_paused_player_can_be_quiet() {
    for state in [PLAY, PAUSE] {
        let mut s = listing();
        answer(&mut s, 1, LIST);
        answer(&mut s, 2, ACK);
        answer(&mut s, 3, state);
        assert_eq!(answer(&mut s, 4, POSITION).unwrap().position, Some(100));
        for at in [5, QUIET, QUIET + 4] {
            assert_eq!(s.poll_at(at, &|| false), Ok(None));
        }
        assert_eq!(s.socket.0.writes.len(), 2);
        assert_eq!(
            s.socket.0.writes[1],
            b"heos://player/get_play_state?pid=42\r\n"
        );
        let confirmed = answer(&mut s, QUIET + 5, state).unwrap();
        assert_eq!(confirmed.position, (state == PAUSE).then_some(100));
        assert_eq!(s.poll_at(2 * QUIET + 5, &|| false), Ok(None));
        assert_eq!(
            answer(&mut s, 2 * QUIET + 6, &PLAY.replace("42", "9")),
            None
        );
        assert_eq!(
            s.poll_at(2 * QUIET + 5 + ANSWER, &|| false),
            Err(Gap::Unavailable)
        );
    }
}

#[test]
fn cancel_before_subscribing_and_never_reuse_an_incomplete_packet() {
    let mut s = listing();
    s.socket
        .0
        .replies
        .push_back(format!("{LIST}\r\n").into_bytes());
    assert_eq!(s.poll_at(2, &|| true), Err(Gap::Unavailable));
    assert!(s.socket.0.writes.is_empty());
    let mut previous = listing();
    previous
        .socket
        .0
        .replies
        .push_back(LIST.as_bytes()[..14].to_vec());
    assert_eq!(previous.poll_at(3, &|| false), Ok(None));
    assert!(!previous.pending.is_empty());
    let mut new = listing();
    answer(&mut new, 4, LIST);
    answer(&mut new, 5, PAUSE);
    let current = answer(&mut new, 6, ACK).unwrap();
    assert_eq!(current.state, "PAUSED");
    assert_eq!(current.position, None);
}

#[test]
fn cancellation_stops_discovery_and_discards_late_data() {
    let mut socket = Device(platform::Socket::default());
    socket.0.active = true;
    assert!(matches!(
        Observer::connected("receiver", &mut socket, &|| true),
        Err(Fault::Cancelled)
    ));
    assert!(socket.0.writes.is_empty());

    let mut client = Observer::connected("receiver", socket, &|| false).unwrap();
    assert_eq!(client.socket.0.writes[0], b"heos://player/get_players\r\n");
    assert_eq!(client.poll(&|| false), Ok(None));
    client
        .socket
        .0
        .replies
        .push_back(format!("{LIST}\r\n").into_bytes());
    assert_eq!(client.poll(&|| true), Err(Gap::Unavailable));
    assert_eq!(client.poll(&|| false), Err(Gap::Unavailable));
    assert_eq!(client.socket.0.replies.len(), 1);
    assert_eq!(client.socket.0.writes.len(), 1);
}

#[test]
fn an_idle_stream_and_a_lost_connection_are_different() {
    struct Interrupted(usize);
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            self.0 += 1;
            match self.0 {
                1 => Err(io::ErrorKind::Interrupted.into()),
                2 => Err(io::ErrorKind::TimedOut.into()),
                3 => Ok(0),
                _ => panic!("read after EOF"),
            }
        }
    }
    impl Write for Interrupted {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut client = Observer::connected("receiver", Interrupted(0), &|| false).unwrap();
    assert_eq!(client.poll(&|| false), Ok(None));
    assert_eq!(client.poll(&|| false), Ok(None));
    assert_eq!(client.poll(&|| false), Err(Gap::Unavailable));
    assert_eq!(client.poll(&|| false), Err(Gap::Unavailable));
}
