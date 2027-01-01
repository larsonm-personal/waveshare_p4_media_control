use super::*;

const NEW_APP: &[u8] = b"\x08\xa2\x01\x05\x0a\x03\x62\x01B";
const UP: &[u8] = b"\x06\x52\x04\x08\x13\x10\x03";

// Expected frames serialized independently with the project's pinned
// androidtvremote2 RemoteMessage schema, including the outer length.
const APP: &[u8] = b"\x0a\xa2\x01\x07\x0a\x05\x08\x25\x62\x01\x41";
const FOCUS: &[u8] = b"\x0e\xa2\x01\x0b\x0a\x05\x08\x25\x62\x01\x41\x12\x02\x08\x51";
const SHOW: &[u8] = b"\x07\xb2\x01\x04\x12\x02\x08\x51";
const OTHER_FIELD: &[u8] = b"\x07\xb2\x01\x04\x12\x02\x08\x52";
const EDIT: &[u8] =
    b"\x1b\xaa\x01\x18\x08\x25\x10\x51\x1a\x12\x08\x01\x12\x0e\x08\x08\x10\x08\x1a\x08Blue sky";

fn keyboard(packets: &[&[u8]]) -> Remote {
    let mut r = connected();
    r.reading.features |= 4;
    for p in packets {
        r.channel.channel.replies.push_back(p.to_vec());
    }
    assert!(matches!(r.poll(), Poll::Ready(_)));
    r
}

#[test]
fn text_requires_explicit_focus_and_matches_a_single_reference_edit() {
    for frames in [&[FOCUS][..], &[APP, SHOW][..]] {
        let mut r = keyboard(frames);
        let revision = r.reading.text_revision;
        assert!(r.reading.typing());
        assert_eq!(
            r.insert("Blue sky", revision, || false),
            Delivery::Submitted
        );
        assert_eq!(r.channel.channel.writes, [EDIT]);
    }
    let mut r = keyboard(&[FOCUS]);
    assert_eq!(
        r.insert("caf\u{e9}", r.reading.text_revision, || false),
        Delivery::Submitted
    );
    let expected = b"\x18\xaa\x01\x15\x08\x25\x10\x51\x1a\x0f\x08\x01\x12\x0b\x08\x04\x10\x04\x1a\x05caf\xc3\xa9";
    assert_eq!(r.channel.channel.writes, [expected.as_slice()]);
}

#[test]
fn app_focus_and_interrupted_reports_revoke_captured_text() {
    for frame in [NEW_APP, OTHER_FIELD, EDIT, &OTHER_FIELD[..5]] {
        let mut r = keyboard(&[FOCUS]);
        let before = r.reading.text_revision;
        r.channel.channel.replies.push_back(frame.to_vec());
        assert_eq!(r.insert("a", before, || false), Delivery::Unavailable);
        assert!(r.channel.channel.writes.is_empty());
    }
    let mut r = keyboard(&[FOCUS]);
    let before = r.reading.text_revision;
    for frame in [OTHER_FIELD, SHOW] {
        r.channel.channel.replies.push_back(frame.to_vec());
    }
    assert_eq!(r.insert("a", before, || false), Delivery::Unavailable);
    assert_eq!(
        r.insert("a", r.reading.text_revision, || true),
        Delivery::Unavailable
    );
    r.close();
    assert!(!r.reading.typing());
    assert!(r.channel.channel.writes.is_empty());
}

#[test]
fn invalid_input_or_missing_capability_never_writes() {
    for frames in [&[APP][..], &[SHOW][..]] {
        let mut r = keyboard(frames);
        assert!(!r.reading.typing());
        assert_eq!(
            r.insert("a", r.reading.text_revision, || false),
            Delivery::Unavailable
        );
    }
    let mut r = keyboard(&[FOCUS]);
    let rev = r.reading.text_revision;
    for text in [
        "",
        "  ",
        "a\nb",
        "a\u{2028}b",
        "a\0",
        &"x".repeat(97),
        &"\u{e9}".repeat(49),
    ] {
        assert_eq!(r.insert(text, rev, || false), Delivery::Unavailable);
    }
    r.reading.features = 2;
    assert_eq!(r.insert("a", rev, || false), Delivery::Unavailable);
    assert!(r.channel.channel.writes.is_empty());
    r.reading.features = 4;
    assert_eq!(
        r.insert(&"x".repeat(96), rev, || false),
        Delivery::Submitted
    );
}

#[test]
fn field_in_a_ping_replaces_the_edit_but_keeps_playback() {
    let mut r = keyboard(&[FOCUS]);
    let route = r.reading.revision;
    let revision = r.reading.text_revision;
    let changed = b"\x0b\x42\x02\x08\x23\xb2\x01\x04\x12\x02\x08\x52";
    r.channel.channel.replies.push_back(changed.to_vec());
    assert_eq!(r.insert("a", revision, || false), Delivery::Unavailable);
    assert_eq!(r.reading.revision, route);
    assert_ne!(r.reading.text_revision, revision);
    assert_eq!(r.press("up", route, || false), Delivery::Submitted);
    assert_eq!(
        r.channel.channel.writes,
        [b"\x04\x4a\x02\x08\x23".as_slice(), UP]
    );
}

fn connected() -> Remote {
    let mut remote = Remote::default();
    remote.channel.channel.active = true;
    remote.last_message = now();
    remote.reading.on = Some(true);
    remote.reading.features = 2;
    remote.reading.app = "A".into();
    remote
}

#[test]
fn incomplete_app_change_blocks_even_before_revision_advances() {
    for cut in 1..NEW_APP.len() {
        let mut remote = connected();
        remote
            .channel
            .channel
            .replies
            .push_back(NEW_APP[..cut].to_vec());
        assert_eq!(remote.press("up", 0, || false), Delivery::Unavailable);
        assert!(remote.channel.channel.writes.is_empty());
        remote
            .channel
            .channel
            .replies
            .push_back(NEW_APP[cut..].to_vec());
        assert_eq!(remote.press("up", 0, || false), Delivery::Unavailable);
        assert_eq!(remote.reading.app, "B");
        assert_eq!(remote.press("up", 1, || false), Delivery::Submitted);
        assert_eq!(remote.channel.channel.writes, [UP]);
    }
}

#[test]
fn a_full_poll_batch_cannot_hide_the_next_app() {
    let mut remote = connected();
    let mut frames = b"\x04\x42\x02\x08\x2a".repeat(32);
    frames.extend_from_slice(NEW_APP);
    remote.channel.channel.replies.push_back(frames);
    assert_eq!(remote.press("up", 0, || false), Delivery::Unavailable);
    assert_eq!(
        remote.channel.channel.writes,
        [b"\x04\x4a\x02\x08\x2a".as_slice(); 32]
    );
    assert_eq!(remote.press("up", 0, || false), Delivery::Unavailable);
    assert_eq!(remote.reading.app, "B");
    assert_eq!(remote.press("up", 1, || false), Delivery::Submitted);
    assert_eq!(remote.channel.channel.writes.last().unwrap(), UP);
}
