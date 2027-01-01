use super::*;
use crate::value::{Doc, Document};
use json_values::{Json, JsonExt, json};
use player_wire::{
    Prefix,
    android::Status,
    cast,
    heos::{Change, HeosPlayer},
    webos,
};

#[test]
fn disconnected_and_fragmented_streams() {
    let mut s = Stream::default();
    let mut ws = WebSocket::default();
    assert!(s.write(b"offline").is_err() && s.packet(Prefix::Varint, 0).is_err());
    assert!(ws.send(b"offline".to_vec()).is_err() && ws.receive(0).is_err());
    for (prefix, head) in [
        (Prefix::Varint, b"\x82\x01".as_slice()),
        (Prefix::Network32, b"\0\0\0\x82"),
    ] {
        let full = [head, &[b'x'; 130]].concat();
        let mut input = Stream::default();
        input.channel.active = true;
        input.channel.replies.extend(full.iter().map(|v| vec![*v]));
        input.channel.replies.push_back(full.clone());
        for _ in 0..2 {
            assert_eq!(input.packet(prefix, 0).unwrap().unwrap(), [b'x'; 130]);
        }
        assert!(input.pending.is_empty());
    }
}

#[test]
fn ambiguous_hosts_and_old_metadata() {
    let mut player = HeosPlayer::default();
    let mut raw = [0; 192];
    let start = player.requests(Change::Discover, &mut raw).unwrap();
    assert_eq!(&raw[..start], b"heos://player/get_players\r\n");
    let parse = |p: &mut HeosPlayer, v: &str| {
        p.accept("receiver", Document::default().read(v.as_bytes()).unwrap())
            .unwrap()
    };
    assert_eq!(
        parse(
            &mut player,
            r#"{"heos":{"command":"player/get_players"},"payload":[{"ip":"receiver","pid":-9},{"ip":"receiver","pid":0}]}"#
        ),
        Change::Report
    );
    assert!(!player.progress().unwrap().matched);
    player = HeosPlayer::default();
    let change = parse(
        &mut player,
        r#"{"heos":{"command":"player/get_players"},"payload":[{"ip":"other","pid":9},{"ip":"receiver","pid":-9}]}"#,
    );
    assert_eq!(change, Change::Subscribe);
    let n = player.requests(change, &mut raw).unwrap();
    let writes = std::str::from_utf8(&raw[..n]).unwrap();
    assert_eq!(writes.lines().count(), 3);
    assert_eq!(writes.matches("pid=-9\r\n").count(), 2);
    assert_eq!(
        parse(
            &mut player,
            r#"{"heos":{"command":"event/player_state_changed","message":"pid=9&state=play"}}"#
        ),
        Change::Ignore
    );
    parse(
        &mut player,
        r#"{"heos":{"command":"player/get_now_playing_media","message":"pid=-9"},"payload":{"sid":17,"song":"not public"}}"#,
    );
    assert_eq!(player.progress().unwrap().source, Some(17));
    parse(
        &mut player,
        r#"{"heos":{"command":"event/player_now_playing_progress","message":"cur_pos=0&pid=-9&duration=4294967295"}}"#,
    );
    let p = player.progress().unwrap();
    assert_eq!((p.position, p.duration), (Some(0), Some(u32::MAX)));
    let change = parse(
        &mut player,
        r#"{"heos":{"command":"event/player_now_playing_changed","message":"pid=-9"}}"#,
    );
    let p = player.progress().unwrap();
    assert_eq!(
        (p.revision, p.position, p.duration, p.source),
        (1, None, None, None)
    );
    let n = player.requests(change, &mut raw).unwrap();
    assert_eq!(&raw[..n], b"heos://player/get_now_playing_media?pid=-9\r\n");
}

#[test]
fn only_joined_application_can_supply_playback() {
    let payload = br#"{"type":"MEDIA_STATUS","requestId":7,"status":[{"playerState":"PLAYING","currentTime":1.5,"media":{"streamType":"LIVE","duration":30,"contentType":"audio/mp4; codecs=\"opus\""}}]}"#;
    let topic = cast::MEDIA.as_bytes();
    let raw = [
        &b"\x12\x03box\x1a\x01*\x22"[..],
        &[topic.len() as u8],
        topic,
        &[50, payload.len() as u8, 1],
        payload,
    ]
    .concat();
    let packet = cast::Envelope::parse(&raw).unwrap().unwrap();
    let receive = |target: &[u8], id| {
        packet.action(target, cast::Request::Media(id), "MEDIA_STATUS", Some(7))
    };
    assert_eq!(receive(b"other", 7), cast::Action::Ignore);
    assert_eq!(receive(b"box", 6), cast::Action::Ignore);
    assert_eq!(receive(b"box", 7), cast::Action::Media);
    let mut doc = Document::default();
    let parsed = doc.read(packet.body).unwrap();
    let r = cast::playback(Doc(parsed.0.get("status").unwrap())).unwrap();
    assert!(r.live);
    assert_eq!(
        (r.position, r.duration, r.codecs),
        (Some(1500), None, "opus")
    );
}

#[test]
fn cast_captions_are_per_item_and_preserve_unknown_selection() {
    let read = |tracks: &str, active: &str| {
        let raw = format!(r#"[{{"playerState":"PLAYING","media":{{{tracks}}}{active}}}]"#);
        let mut doc = Document::default();
        cast::playback(doc.read(raw.as_bytes()).unwrap())
            .unwrap()
            .captions
    };
    let tracks = r#""tracks":[{"trackId":1,"type":"AUDIO"},{"trackId":22,"type":"TEXT","subtype":"CAPTIONS"},{"trackId":3,"type":"TEXT","subtype":"SUBTITLES"},{"trackId":9,"type":"TEXT","subtype":"CHAPTERS"}]"#;
    for (active, selected) in [
        ("", None),
        (r#","activeTrackIds":[]"#, Some(0)),
        (r#","activeTrackIds":[1,9]"#, Some(0)),
        (r#","activeTrackIds":[1,22]"#, Some(1)),
        (r#","activeTrackIds":[22,3]"#, Some(2)),
        (r#","activeTrackIds":[3,3]"#, None),
        (r#","activeTrackIds":[99,22]"#, None),
        (r#","activeTrackIds":["22"]"#, None),
        (r#","activeTrackIds":false"#, None),
    ] {
        assert_eq!(
            read(tracks, active),
            Some(cast::Captions {
                listed: 2,
                selected
            })
        );
    }
    assert_eq!(
        read(r#""tracks":[]"#, ""),
        Some(cast::Captions {
            listed: 0,
            selected: None
        })
    );
    for invalid in [
        "",
        r#""tracks":{}"#,
        r#""tracks":[{"trackId":1,"type":"TEXT"}]"#,
        r#""tracks":[{"trackId":1,"type":"AUDIO"},{"trackId":1,"type":"TEXT","subtype":"CAPTIONS"}]"#,
        r#""tracks":[{"trackId":-1,"type":"VIDEO"}]"#,
    ] {
        assert_eq!(read(invalid, r#","activeTrackIds":[]"#), None);
    }
    let rows: Vec<_> = (0..33)
        .map(|i| format!(r#"{{"trackId":{i},"type":"TEXT","subtype":"CAPTIONS"}}"#))
        .collect();
    let list = |n: usize| format!(r#""tracks":[{}]"#, rows[..n].join(","));
    assert_eq!(
        read(&list(32), r#","activeTrackIds":[0,31]"#),
        Some(cast::Captions {
            listed: 32,
            selected: Some(2)
        })
    );
    assert_eq!(read(&list(33), ""), None);
}

#[test]
fn android_stale_key_and_short_output_do_not_send() {
    let s = Status {
        app: b"video",
        on: Some(true),
        features: 2,
        revision: 11,
        ..Default::default()
    };
    let mut out = [0; 192];
    assert_eq!(s.press("play", 10, &mut out).unwrap(), None);
    assert!(s.press("play", 11, &mut out[..2]).is_err());
    assert_eq!(s.press("play", 11, &mut out).unwrap(), Some(7));
    assert_eq!(s.keys().count(), 17);
    let (next, _) = s
        .receive(b"\xa2\x01\x05\x0a\x03\x62\x01A", &mut out)
        .unwrap();
    assert_eq!((next.app, next.revision), (b"A".as_slice(), 12));
    let s = Status {
        app: &[],
        revision: 5,
        ..s
    };
    assert_eq!(s.press("play", 5, &mut out).unwrap(), None);
    assert_eq!(s.press("up", 5, &mut out).unwrap(), Some(7));
    assert_eq!(&out[..7], b"\x06\x52\x04\x08\x13\x10\x03");
    let (_, n) = s.receive(b"\x42\x02\x08\x2a", &mut out).unwrap();
    assert_eq!(&out[..n], b"\x04\x4a\x02\x08\x2a");
    assert!(s.receive(b"\x0a\x04\x01", &mut out).is_err());
}

#[test]
fn exact_webos_keys_and_registration() {
    use webos::Query;
    let keys = "up down left right select home back settings channel_up channel_down guide home_hub netflix prime more tv_cc info exit play pause stop rewind forward red green yellow blue 0 1 2 3 4 5 6 7 8 9 wheel_up wheel_down";
    assert!(webos::keys().eq(keys.split(' ')));
    let write = |query: Query, value: &str| {
        let mut buf = String::new();
        query
            .write(&mut buf, value, 0, 0, bounded_json::quoted)
            .ok()?;
        Some(buf)
    };
    assert!(write(Query::Press, "pairingType").is_none());
    assert_eq!(
        write(Query::Press, "settings").unwrap(),
        "type:button\nname:QMENU\n\n"
    );
    assert_eq!(
        write(Query::Hello, "hi\"").unwrap(),
        r#"{"id":"hello","payload":{"appName":"hi\"","deviceModel":"hi\""},"type":"hello"}"#
    );
    let register = Json::parse(write(Query::Register, "").unwrap()).unwrap();
    let payload = &register["payload"];
    assert!(!payload.contains("client-key"));
    assert_eq!(payload["manifest"]["permissions"].entries().len(), 10);
}

#[test]
fn webos_filters_invalid_ids_and_marks_standby() {
    let c = webos::Context {
        power: "Active",
        app: "A",
        host: "tv",
        collecting: "",
    };
    let mut doc = Document::default();
    let data = doc.read(br#"{"id":"inputs","payload":{"devices":[{"id":"one","appId":"A"},{"id":"no space"},{"id":"two","label":"Second"}]}}"#).unwrap();
    let mut rows = Vec::new();
    let reply = c.accept(data, |v| rows.push((v.id, v.label, v.app)));
    assert_eq!(reply, webos::Event::Inputs);
    assert_eq!(rows, [("one", "one", "A"), ("two", "Second", "")]);
    let reply = c.accept(
        doc.read(br#"{"id":"power","payload":{"state":"Standby"}}"#)
            .unwrap(),
        |_| {},
    );
    assert_eq!(
        reply,
        webos::Event::Source {
            source: webos::Source::Power("Standby"),
            on: Some(false),
            changed: true
        }
    );
}

#[test]
fn pem_buffers_add_one_terminator_and_reject_interior_nuls() {
    let mut id = Identity {
        certificate: "certificate".into(),
        key: zeroize::Zeroizing::new("key".into()),
    };
    let pem = id.pem().unwrap();
    assert_eq!(pem.certificate, b"certificate\0");
    assert_eq!(&*pem.key, b"key\0");
    id.certificate.push('\0');
    assert!(id.pem().is_none());
    id.certificate.pop();
    id.key.push_str("\0extra");
    assert!(id.pem().is_none());
    assert!(Identity::default().pem().is_none());
}

#[test]
fn webos_registration_never_saves_an_out_of_order_or_oversized_key() {
    use webos::{Registration, Stage};
    let mut doc = Document::default();
    let accepted = br#"{"type":"registered","payload":{"client-key":"example"}}"#;
    let mut saved = String::new();
    let mut receive = |stage: Stage, bytes: &[u8]| {
        let message = doc.read(bytes).unwrap();
        stage.accept(message, |key| key.clone_into(&mut saved))
    };
    assert_eq!(receive(Stage::Hello, accepted), Registration::Ignore);
    assert_eq!(
        receive(Stage::Hello, br#"{"type":"hello"}"#),
        Registration::Register
    );
    assert_eq!(
        receive(Stage::Resume, br#"{"type":"response"}"#),
        Registration::Rejected
    );
    let excessive =
        json!({"type":"registered","payload":{"client-key":"x".repeat(513)}}).to_string();
    assert_eq!(
        receive(Stage::Pair, excessive.as_bytes()),
        Registration::Invalid
    );
    assert!(saved.is_empty());
    let message = doc.read(accepted).unwrap();
    assert_eq!(
        Stage::Pair.accept(message, |key| key.clone_into(&mut saved)),
        Registration::Registered
    );
    assert_eq!(saved, "example");
}

#[test]
fn webos_settings_borrow_only_the_current_request_and_keep_the_wire_type() {
    use webos::{Context, Event, Setting::*};
    let context = Context {
        power: "Active",
        app: "TV",
        host: "tv",
        collecting: "settings2.",
    };
    let mut doc = Document::default();
    for (token, value) in [
        (r#""Wide""#, Text("Wide")),
        (r#""0""#, Text("0")),
        ("false", Boolean(false)),
        ("-42", Integer("-42")),
        ("18446744073709551615", Integer("18446744073709551615")),
        ("18446744073709551616", Missing),
        ("1.5", Missing),
        ("null", Missing),
    ] {
        let message =
            format!(r#"{{"id":"settings2.mode","payload":{{"settings":{{"mode":{token}}}}}}}"#);
        let packet = doc.read(message.as_bytes()).unwrap();
        let reply = context.accept(packet, |_| panic!("unexpected input"));
        assert_eq!(reply, Event::Setting { key: "mode", value });
    }
    let late = doc
        .read(br#"{"id":"settings1.mode","payload":{"settings":{"mode":true}}}"#)
        .unwrap();
    assert_eq!(context.accept(late, |_| {}), Event::Ignore);
}
