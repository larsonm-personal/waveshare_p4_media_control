use super::*;
use json_values::json;

fn packet(source: &[u8], topic: &str, body: &str) -> Vec<u8> {
    let mut data = vec![0; 4];
    for (tag, value) in [
        (18, source),
        (26, b"*".as_slice()),
        (34, topic.as_bytes()),
        (50, body.as_bytes()),
    ] {
        if tag == 50 {
            data.extend_from_slice(&[40, 0]);
        }
        data.push(tag);
        let n = value.len();
        assert!(n < 16384);
        if n >= 128 {
            data.extend_from_slice(&[n as u8 | 128, (n >> 7) as u8]);
        } else {
            data.push(n as u8);
        }
        data.extend_from_slice(value);
    }
    let length = (data.len() - 4) as u32;
    data[..4].copy_from_slice(&length.to_be_bytes());
    data
}

fn receiver(request: u32, session: &str, transport: &str) -> Vec<u8> {
    packet(
        PLATFORM,
        "urn:x-cast:com.google.cast.receiver",
        &json!({
            "type":"RECEIVER_STATUS","requestId":request,
            "status":{"isActiveInput":true,"applications":[{
                "sessionId":session,"transportId":transport,"namespaces":[{"name":cast::MEDIA}]
            }]}
        })
        .to_string(),
    )
}

fn media() -> Vec<u8> {
    packet(
        b"app",
        cast::MEDIA,
        r#"{"type":"MEDIA_STATUS","requestId":2,"status":[{"playerState":"PLAYING","currentTime":12}]}"#,
    )
}

fn read(replies: impl IntoIterator<Item = Vec<u8>>) -> Reading {
    let mut client = Monitor::new("fixture");
    client.channel.channel.replies.extend(replies);
    let report = client.read().unwrap();
    assert!(client.channel.channel.replies.is_empty());
    assert_eq!(report.active_input, Some(true));
    report
}

#[test]
fn same_session_and_transport_must_surround_playback() {
    let before = receiver(1, "one", "app");
    let valid = read([before.clone(), media(), receiver(3, "one", "app")]);
    assert_eq!(valid.playback.unwrap().position_ms, Some(12000));
    for end in [
        receiver(3, "two", "app"),
        receiver(3, "one", "other"),
        receiver(3, "", "app"),
    ] {
        assert!(read([before.clone(), media(), end]).playback.is_none());
    }
    // Without a session the fixture has no media response to give.
    assert!(read([receiver(1, "", "app")]).playback.is_none());
}

#[test]
fn intervening_change_revokes_a_reply_even_if_the_first_app_returns() {
    let r = read([
        receiver(1, "one", "app"),
        media(),
        receiver(0, "two", "app"),
        receiver(3, "one", "app"),
    ]);
    assert!(r.playback.is_none());
    let r = read([
        receiver(1, "one", "app"),
        receiver(0, "one", "app"),
        media(),
        receiver(3, "one", "app"),
    ]);
    assert!(r.playback.is_some());
}
