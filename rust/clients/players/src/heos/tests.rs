use super::*;

const LIST: &str =
    r#"{"heos":{"command":"player/get_players"},"payload":[{"ip":"receiver","pid":42}]}"#;
const ACK: &str = r#"{"heos":{"command":"system/register_for_change_events","result":"success"}}"#;
const PLAY: &str = r#"{"heos":{"command":"player/get_play_state","message":"pid=42&state=play"}}"#;
const PAUSE: &str =
    r#"{"heos":{"command":"player/get_play_state","message":"pid=42&state=pause"}}"#;
const POSITION: &str = r#"{"heos":{"command":"event/player_now_playing_progress","message":"pid=42&cur_pos=100&duration=500"}}"#;

fn listing() -> Observer {
    let mut s = Observer {
        host: "receiver".into(),
        next: ANSWER,
        ..Observer::default()
    };
    s.socket.active = true;
    s
}
fn answer(s: &mut Observer, at: u64, line: &str) -> Option<Progress> {
    s.socket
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
        .replies
        .push_back(format!("{LIST}\r\n").into_bytes());
    assert_eq!(s.poll_at(10, &|| false), Err(Gap::NoMatch));
    assert!(s.socket.writes.is_empty());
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
        assert_eq!(s.socket.writes.len(), 2);
        assert_eq!(
            s.socket.writes[1],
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
        .replies
        .push_back(format!("{LIST}\r\n").into_bytes());
    assert_eq!(s.poll_at(2, &|| true), Err(Gap::Unavailable));
    assert!(s.socket.writes.is_empty());
    let mut previous = listing();
    previous
        .socket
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
