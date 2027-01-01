use super::*;

#[test]
fn decoded_values_are_owned_bounded_and_sanitized() {
    let r = decode(
        "id",
        200,
        r#"{"entity_id":"id","state":"o\u0000n","attributes":{"app_name":"Line\nTwo","sound_mode_raw":"SDR","sound_mode":"fallback","volume_level":1.1,"media_position":1.2,"media_duration":1.1}}"#,
    ).unwrap();
    assert_eq!(
        (r.state.as_str(), r.title.as_str(), r.sound_mode.as_str()),
        ("o n", "Line Two", "SDR")
    );
    assert!(r.volume.is_none() && r.media.is_none());
    let title = "x".repeat(255);
    let clipped = decode(
        "id",
        200,
        format!(
            r#"{{"entity_id":"id","state":"on","attributes":{{"media_title":"{title}\u00e8"}}}}"#
        ),
    )
    .unwrap();
    assert_eq!(clipped.title, title);
    let r = decode(
        "id",
        200,
        r#"{"entity_id":"id","state":"on","values":[0,1,2,3,4,5,6,7,8,9]}"#,
    )
    .unwrap();
    assert_eq!(r.state, "on");
    let r = decode(
        "id",
        200,
        r#"{"entity_id":"id","state":"playing","attributes":{"media_position":12.5,"media_duration":50,"media_position_updated_at":"2026-03-01T00:00:00Z"}}"#,
    ).unwrap();
    let media = r.media.unwrap();
    assert_eq!(
        (media.position, media.duration, media.updated_at.as_str()),
        (12500, 50000, "2026-03-01T00:00:00Z")
    );
    let live = decode(
        "id",
        200,
        r#"{"entity_id":"id","state":"playing","attributes":{"media_position":10,"media_duration":0}}"#,
    ).unwrap();
    assert!(live.media.is_none());
    for (status, data, outcome) in [
        (
            200,
            r#"{"entity_id":"wrong","state":"idle"}"#,
            Outcome::StopEntity,
        ),
        (404, "", Outcome::StopEntity),
        (401, "", Outcome::StopSession),
        (302, "", Outcome::StopSession),
        (
            200,
            r#"{"entity_id":"id","entity_id":"other","state":"on"}"#,
            Outcome::Retry,
        ),
        (
            200,
            r#"{"entity_id":"id","state":"on","attributes":null}"#,
            Outcome::Retry,
        ),
    ] {
        assert_eq!(decode("id", status, data).unwrap_err().outcome(), outcome);
    }
}

#[test]
fn expired_replies_and_per_entity_retries() {
    let mut receiver = Entity::new("media_player.example");
    let valid = decode(
        &receiver.id,
        200,
        r#"{"entity_id":"media_player.example","state":"on","attributes":{"volume_level":0,"is_volume_muted":false,"sound_mode":"Stereo"}}"#,
    ).unwrap();
    assert_eq!(
        (valid.volume, valid.muted, valid.sound_mode.as_str()),
        (Some(0.0), Some(false), "Stereo")
    );
    receiver.record(Ok(valid.clone()), 100, 1300);
    assert!(receiver.current(12099).is_some() && receiver.current(12100).is_none());
    assert!(!receiver.timer.due(6299) && receiver.timer.due(6300));
    receiver.record(Ok(valid), 13000, 25000);
    assert!(receiver.current(25000).is_none() && receiver.timer.outcome() == Outcome::Retry);
    let mut p = Entity::new("id");
    p.record(decode("id", 200, "{"), 1, 100);
    assert!(!p.timer.due(2099) && p.timer.due(2100));
    p.record(decode("id", 503, ""), 2100, 2300);
    assert!(!p.timer.due(6299) && p.timer.due(6300));
    p.record(
        decode("id", 200, r#"{"entity_id":"id","state":"paused"}"#),
        6300,
        6320,
    );
    assert_eq!(p.timer.failures(), 0);
    assert_eq!(p.current(6320).unwrap().state, "paused");
    for _ in 0..MAX_ATTEMPTS {
        let start = p.timer.next_poll();
        assert!(p.timer.due(start));
        p.record(
            Err(RequestError::Transport(http::Error::Offline)),
            start,
            start + 10,
        );
    }
    assert!(p.timer.outcome() == Outcome::StopEntity && !p.timer.due(99999) && p.timer.exhausted());
    p.retry();
    assert!(p.timer.due(99999) && p.timer.failures() == 0);
    p.record(decode("id", 404, ""), 99999, 100000);
    p.retry();
    assert!(!p.timer.due(110000));
}

#[test]
fn state_list_filters_and_limits() {
    let data = br#"[{"entity_id":"light.lamp","state":"on"},{"entity_id":"scene.movie","state":"unknown"},{"entity_id":"switch.1","state":"unknown"},
        {"entity_id":"remote.tv"},{"entity_id":"infrared.learn","attributes":{"device_class":"receiver"}},
        {"entity_id":"infrared.send","attributes":{"device_class":"emitter","friendly_name":"Beam"}}]"#;
    let list = Choices::Switches.parse(data).unwrap();
    assert_eq!(
        list.iter().map(|v| v.state.as_str()).collect::<Vec<_>>(),
        ["on", "ready", "unavailable"]
    );
    let ir = Choices::Emitters.parse(data).unwrap();
    assert_eq!(ir.len(), 2);
    assert_eq!(ir[1].name, "Beam");
    let many = vec![json!({ "entity_id": "switch.outlet" }); 129];
    assert_eq!(
        Choices::Switches
            .parse(serde_json::to_string(&many).unwrap().as_bytes())
            .err(),
        Some("Too many HA choices")
    );
    for bad in ["{}", "[1]", "[{}]false", "[[]]", "[{"] {
        assert!(Choices::Switches.parse(bad.as_bytes()).is_err());
    }
}

#[test]
fn origins_and_entity_ids() {
    for bad in [
        "",
        "https://",
        "https://-a",
        "https://host:0",
        "https://host:65536",
        "http://host",
        "https://host:x",
        "https://user@other",
        "https://host/x",
        "https://host..other",
        "https://bad/name",
    ] {
        assert!(server(bad, false).is_none());
    }
    assert_eq!(server("https://host.local:8123", false).unwrap().port, 8123);
    assert_eq!(server("http://127.0.0.1", true).unwrap().port, 80);
    assert!(!switch("switch.") && !switch("switch./") && !accessory("light.foo/other"));
    assert!(
        accessory("switch.room_3")
            && accessory("light.lamp")
            && remote("remote.lounge")
            && scene("scene.movie")
    );
}

#[test]
fn write_status_never_depends_on_returned_state() {
    let response = |status| {
        Ok(Response {
            status,
            body: br#"{"entity_id":"switch.other","state":"on"}"#.to_vec(),
        })
    };
    assert_eq!(service_result(response(200)), Ok(()));
    for (response, issue, outcome) in [
        (response(401), RequestIssue::Access, Outcome::StopSession),
        (response(404), RequestIssue::Missing, Outcome::StopEntity),
        (response(429), RequestIssue::RateLimit, Outcome::Retry),
        (
            Err(http::Error::Timeout),
            RequestIssue::Transport,
            Outcome::Retry,
        ),
        (
            Err(http::Error::Certificate),
            RequestIssue::Certificate,
            Outcome::StopSession,
        ),
    ] {
        let reply = service_result(response);
        assert_eq!(reply.unwrap_err().issue(), issue);
        assert_eq!(service_outcome(reply), outcome);
    }
}

#[cfg(windows)]
#[test]
fn a_veto_after_connect_suppresses_the_service_body() {
    use std::{cell::Cell, io::Read, net::TcpListener, time::Duration};

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut session = Session::new(Server::new(
        "127.0.0.1",
        listener.local_addr().unwrap().port(),
        false,
    ));
    for id in [
        "switch.first",
        "light.lamp",
        "scene.movie",
        "remote.hall",
        "infrared.wardrobe",
    ] {
        let approved = Cell::new(true);
        let allowed = || approved.replace(false);
        let result = if remote(id) {
            session.ir("fixture", id, "TV", "Up", &allowed)
        } else {
            session.write("fixture", id, true, &allowed, || panic!("reported sent"))
        };
        assert_eq!(result, Err(RequestError::Transport(http::Error::Cancelled)));
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_nonblocking(false).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut bytes = Vec::new();
        if let Err(error) = peer.read_to_end(&mut bytes) {
            assert_eq!(error.kind(), std::io::ErrorKind::ConnectionReset);
        }
        // An aborted connection may also lose some or all of the headers.
        assert!(!bytes.contains(&b'{'));
    }
}

#[test]
fn a_switch_requires_binary_readback() {
    let state = |name: &str| {
        let body = json!({"entity_id":"switch.one","state":name});
        switch_state(&decode("switch.one", 200, body.to_string()))
    };
    assert_eq!(state("on"), Ok(true));
    assert_eq!(state("off"), Ok(false));
    assert_eq!(state("unavailable"), Err(Outcome::Retry));
    assert_eq!(state("unknown"), Err(Outcome::Retry));
    assert_eq!(
        switch_state(&Err(RequestError::Response(Failure::Http(401)))),
        Err(Outcome::StopSession)
    );
    assert_eq!(
        switch_state(&Err(RequestError::Response(Failure::WrongEntity))),
        Err(Outcome::StopEntity)
    );
}
