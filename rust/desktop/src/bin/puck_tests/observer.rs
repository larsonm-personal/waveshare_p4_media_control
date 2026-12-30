use super::*;
use assistant_client::{self as assistant, Outcome, RequestError};
use puck_desktop::observation::Endpoint;

fn endpoint() -> Endpoint {
    Endpoint::parse(
        &json!({"origin":"https://ha.local","denon":"media_player.receiver",
        "lg":"media_player.tv","player":"media_player.player","subwoofers":[]}),
    )
    .unwrap()
}
fn record(ep: &mut Endpoint, i: usize, state: &str, attributes: &Json, start: u64, now: u64) {
    let e = &mut ep.sources[i].entity;
    let value = json!({"entity_id":e.id,"state":state,"attributes":attributes});
    e.record(assistant::decode(&e.id, 200, value.to_string()), start, now);
}
fn frame(ep: &Endpoint, now: u64) -> Dashboard {
    observed(ep, now, 1767225615, Settings::default())
}
fn observations(rig: &mut Rig<'_>) {
    let mut doc = json!({"origin":"https://ha.local:8123","denon":"media_player.denon","lg":"media_player.tv",
        "player":"media_player.shield","subwoofers":["switch.sub1","switch.sub2"]});
    let mut ep = Endpoint::parse(&doc).unwrap();
    assert!(ep.server.tls && ep.server.port == 8123 && ep.server.host == "ha.local");
    for origin in [
        "http://ha.local",
        "https://user@ha.local",
        "https://ha.local/path",
        "https://ha.local:99999",
        "https://ha.local?query",
    ] {
        doc.set("origin", origin);
        assert!(Endpoint::parse(&doc).is_err());
    }
    doc.set("origin", "https://ha.local:8123");
    doc["subwoofers"] = json!(["switch.sub1", "switch.sub1"]);
    assert!(Endpoint::parse(&doc).is_err());
    doc["subwoofers"] = json!([]);
    assert_eq!(Endpoint::parse(&doc).unwrap().sources.len(), 3);
    let player = json!({"media_title":"23\u{b0} \u{6771}\u{4eac} \u{20000}  A long title with more words than fit"});
    let zone =
        json!({"source":"Media Player","volume_level":0.48,"sound_mode_raw":"Dolby Surround"});
    record(&mut ep, 2, "on", &player, 100, 100);
    record(&mut ep, 0, "on", &zone, 100, 100);
    record(&mut ep, 3, "on", &json!({}), 100, 100);
    record(&mut ep, 1, "on", &json!({"source":"HDMI 2"}), 100, 100);
    assert_eq!(frame(&ep, 100).rows[3].1, "Unknown");
    record(&mut ep, 4, "off", &json!({}), 200, 200);
    let d = frame(&ep, 200);
    assert!(d.face.read_only() && d.connected && d.face.volume == "48" && d.face.units == "%");
    assert_eq!(d.face.audio, "Mode  Dolby Surround");
    assert!(d.rows[1].1 == "HDMI 2" && d.rows[3].1 == "1 / 2 on");
    rig.capture(&d, "observer");
    record(&mut ep, 2, "on", &player, 4000, 4000);
    let aged = frame(&ep, 12100);
    assert!(aged.face.volume == "--" && !aged.face.detail.is_empty());
    assert!(aged.face.warning && aged.face.notice == "Denon unavailable");
    assert!(aged.rows[3].1 == "Unknown" && aged.rows[2].1 == "on");
    record(&mut ep, 0, "unavailable", &zone, 12200, 12200);
    record(&mut ep, 3, "unknown", &json!({}), 12200, 12200);
    let unknown = frame(&ep, 12200);
    assert!(
        unknown.face.volume == "--"
            && unknown.rows[0].1 == "unavailable"
            && unknown.rows[3].1 == "Unknown"
    );
    record(&mut ep, 3, "on", &json!({}), 12250, 12250);
    let sub = &mut ep.sources[4].entity;
    sub.record(
        assistant::decode(&sub.id, 200, br#"{"entity_id":"switch.sub1","state":"on"}"#),
        12250,
        12250,
    );
    assert_eq!(sub.timer.outcome(), Outcome::StopEntity);
    assert_eq!(frame(&ep, 12250).rows[3].1, "Unknown");
}

fn playback(rig: &mut Rig<'_>) {
    let mut ep = endpoint();
    record(
        &mut ep,
        0,
        "on",
        &json!({"source":"Media Player","sound_mode":"Stereo","volume_level":0.38}),
        100,
        200,
    );
    record(&mut ep, 1, "on", &json!({"source":"HDMI 2"}), 100, 200);
    let mut media = json!({"media_title":"A sample chapter","media_position":45,"media_duration":120,
        "media_position_updated_at":"2026-01-01T00:00:00.000000+00:00"});
    record(&mut ep, 2, "playing", &media, 100, 200);
    let playing = frame(&ep, 200);
    assert!(
        playing.face.percentage() == Some(50)
            && playing.face.time() == "-1:00"
            && playing.face.playing
    );
    let prefs = Settings {
        elapsed: true,
        show_audio: false,
        ..Default::default()
    };
    let compact = observed(&ep, 200, 1767225615, prefs);
    assert!(
        compact.face.time() == "1:00" && compact.face.percentage() == playing.face.percentage()
    );
    assert!(compact.face.audio.is_empty() && compact.face.detail == "A sample chapter");
    rig.capture(&playing, "observer-progress");
    assert_eq!(rig.key(CX, CY), Key::None);
    assert!(!playing.face.controls.playback && frame(&ep, 12100).face.progress.is_none());
    for (i, state) in ["paused", "idle", "playing", "playing"].iter().enumerate() {
        if i == 2 {
            media
                .as_object_mut()
                .unwrap()
                .remove("media_position_updated_at");
        }
        if i == 3 {
            media.as_object_mut().unwrap().remove("media_duration");
        }
        record(&mut ep, 2, state, &media, 100, 200);
        let f = frame(&ep, 300 + 100 * i as u64).face;
        if i % 2 == 0 {
            assert_eq!(f.time(), "-1:15");
        } else {
            assert!(f.progress.is_none());
        }
        if i == 0 {
            assert!(!f.playing);
        }
    }
}
fn retries(rig: &mut Rig<'_>) {
    let mut ep = endpoint();
    record(
        &mut ep,
        0,
        "on",
        &json!({"source":"Media Player","volume_level":0.48,"sound_mode":"Stereo"}),
        0,
        100,
    );
    record(&mut ep, 1, "on", &json!({"source":"HDMI 2"}), 100, 200);
    let failure = || {
        Err(RequestError::Transport(
            media_transport::http::Error::Timeout,
        ))
    };
    ep.sources[2].entity.record(failure(), 200, 3700);
    let d = frame(&ep, 3700);
    assert!(d.connected && d.face.volume == "48" && d.rows[2].1 == "Unknown");
    assert!(d.face.read_only() && d.status == "Player unavailable" && d.face.notice == d.status);
    assert!(ep.next(5099).is_none() && ep.next(5100) == Some(0));
    rig.capture(&d, "observer-partial");
    assert_eq!(rig.key(CX, CY), Key::None);
    assert!(rig.tap(830, 580) == Tap::None && rig.tap(710, 480) == Tap::None);
    let player = &mut ep.sources[2].entity;
    player.record(failure(), 5700, 5900);
    player.record(failure(), 9900, 10000);
    let stopped = frame(&ep, 10000);
    rig.capture(&stopped, "observer-retry");
    assert!(stopped.retry && rig.tap(830, 580) == Tap::Tool(Tool::Retry));
    assert!(rig.tap(710, 580) == Tap::None && rig.key(CX, CY) == Key::None);
    for s in &mut ep.sources {
        s.entity.retry();
    }
    assert!(ep.next(10001) == Some(2) && !frame(&ep, 10001).retry);
    assert!(
        ep.sources[..2]
            .iter()
            .all(|s| s.entity.current(10001).is_some())
    );
    ep.sources[0]
        .entity
        .record(assistant::decode("id", 401, ""), 10002, 10003);
    assert!(ep.next(99999).is_none() && !frame(&ep, 10003).retry);
}
pub fn check(rig: &mut Rig<'_>) {
    observations(rig);
    playback(rig);
    retries(rig);
}

#[cfg(windows)]
pub fn peer(port: u16) -> Result<()> {
    let mut ep = Endpoint::parse(
        &json!({"origin":format!("http://127.0.0.1:{port}"),"denon":"media_player.denon",
        "lg":"media_player.lg","player":"media_player.slow","subwoofers":[]}),
    )?;
    fn read(ep: &mut Endpoint, start: u64, end: u64) {
        let i = ep.next(start).unwrap();
        let e = &mut ep.sources[i].entity;
        e.record(assistant::desktop_read(&ep.server, &e.id), start, end);
    }
    read(&mut ep, 0, 100);
    read(&mut ep, 100, 200);
    read(&mut ep, 200, 3800);
    let d = frame(&ep, 3800);
    assert!(d.face.volume == "48" && d.rows[1].1 == "HDMI 2");
    assert_eq!(
        ep.sources[2].entity.error().unwrap().to_string(),
        "Timed out"
    );
    assert_eq!(ep.sources[2].entity.timer.outcome(), Outcome::Retry);
    read(&mut ep, 5100, 5150);
    read(&mut ep, 5200, 5250);
    assert_eq!(ep.next(5799), None);
    read(&mut ep, 5800, 5950);
    assert_eq!(frame(&ep, 5950).status, "Connected");
    assert_eq!(ep.sources[2].entity.timer.failures(), 0);
    for (id, reason, outcome) in [
        ("blocked", "HTTP 401", Outcome::StopSession),
        ("redirect", "HTTP 302", Outcome::StopSession),
        ("bad", "Invalid response", Outcome::Retry),
        ("closed", "No complete HA response", Outcome::Retry),
    ] {
        let reply = assistant::desktop_read(&ep.server, &format!("media_player.{id}")).unwrap_err();
        assert_eq!(reply.to_string(), reason);
        assert_eq!(reply.outcome(), outcome);
    }
    Ok(())
}
