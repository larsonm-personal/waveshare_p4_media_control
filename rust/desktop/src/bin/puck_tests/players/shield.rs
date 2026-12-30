use super::*;
fn demo(rig: &mut Rig<'_>) {
    let mut demo = ShieldRemote::new(true, "");
    let mut now = 10;
    let tap = |rig: &mut Rig<'_>, demo: &mut ShieldRemote, now: &mut u64, x, y| {
        rig.render(&demo.snapshot(*now));
        let hit = rig.tap(x, y);
        *now += 1;
        assert!(demo.press(hit, *now).is_none());
        hit
    };
    rig.capture(&demo.snapshot(now), "shield-home");
    assert!(
        tap(rig, &mut demo, &mut now, CX, CY + 178).dial_key() == Key::None
            && tap(rig, &mut demo, &mut now, CX + 53, CY).dial_key() == Key::None
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX + 112, CY).dial_key() == Key::NavRight
            && tap(rig, &mut demo, &mut now, CX, CY + 94).dial_key() == Key::NavDown
    );
    assert!(demo.snapshot(now).tv_screen.unwrap().focus == 3);
    tap(rig, &mut demo, &mut now, CX, CY);
    assert!(
        demo.snapshot(now).tv_screen.unwrap().opened
            && demo.snapshot(now).tv_screen.unwrap().playing
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX + 112, CY + 94).dial_key() == Key::Next
            && demo.snapshot(now).tv_screen.unwrap().clip == 2
    );
    rig.render(&demo.snapshot(now));
    assert!(rig.display.touch(CX, CY + 178, true).dial_key() == Key::None);
    rig.render(&demo.snapshot(now));
    assert!(
        rig.display.touch(CX, CY + 178, true).dial_key() == Key::None
            && demo.snapshot(now).tv_screen.unwrap().playing
    );
    let play = rig.display.touch(CX, CY + 178, false);
    now += 1;
    assert!(play.dial_key() == Key::Play && demo.press(play, now).is_none());
    assert!(!demo.snapshot(now).tv_screen.unwrap().playing);
    rig.capture(&demo.snapshot(now), "shield-pause");
    assert!(
        tap(rig, &mut demo, &mut now, 706, 533) == Tap::Tool(Tool::Input)
            && demo.snapshot(now).status == "Other input"
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX, CY + 178).dial_key() == Key::None
            && tap(rig, &mut demo, &mut now, CX, CY).dial_key() == Key::None
    );
    rig.capture(&demo.snapshot(now), "shield-other-input");
    assert!(
        tap(rig, &mut demo, &mut now, 706, 533) == Tap::Tool(Tool::Input)
            && !demo.snapshot(now).tv_screen.unwrap().playing
    );
    assert!(
        tap(rig, &mut demo, &mut now, 862, 533) == Tap::Tool(Tool::Loss)
            && demo.snapshot(now).status == "Input unknown"
    );
    assert!(tap(rig, &mut demo, &mut now, CX + 112, CY + 94).dial_key() == Key::None);
    assert!(
        tap(rig, &mut demo, &mut now, 862, 533) == Tap::Tool(Tool::Loss)
            && demo.snapshot(now).tv_screen.unwrap().clip == 2
    );
    assert!(
        tap(rig, &mut demo, &mut now, 862, 587) == Tap::Tool(Tool::Link)
            && !demo.snapshot(now).connected
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX, CY + 178).dial_key() == Key::None
            && tap(rig, &mut demo, &mut now, CX, CY).dial_key() == Key::None
    );
    assert!(
        tap(rig, &mut demo, &mut now, 862, 587) == Tap::Tool(Tool::Link)
            && !demo.snapshot(now).tv_screen.unwrap().playing
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX - 112, CY + 94).dial_key() == Key::Previous
            && demo.snapshot(now).tv_screen.unwrap().clip == 1
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX - 112, CY - 94).dial_key() == Key::Back
            && !demo.snapshot(now).tv_screen.unwrap().opened
    );
    assert!(
        tap(rig, &mut demo, &mut now, 706, 587) == Tap::Tool(Tool::Standby)
            && !demo.snapshot(now).face.controls.navigation
    );
    assert!(tap(rig, &mut demo, &mut now, CX + 112, CY - 94).dial_key() == Key::None);
    tap(rig, &mut demo, &mut now, 706, 587);
    assert!(
        tap(rig, &mut demo, &mut now, CX - 112, CY).dial_key() == Key::NavLeft
            && tap(rig, &mut demo, &mut now, CX, CY - 94).dial_key() == Key::NavUp
    );
    assert!(
        tap(rig, &mut demo, &mut now, CX + 112, CY - 94).dial_key() == Key::Home
            && demo.snapshot(now).tv_screen.unwrap().focus == 0
    );
}
fn independent(rig: &mut Rig<'_>) {
    let mut now = 10;
    let mut remote = ShieldRemote::new(false, "");
    assert!(remote.press(Tap::Key(Key::Play), now).is_none());
    remote.feed(
        b"{\"revision\":4,\"is_on\":true,\"model\":\"Example\",\"app_id\":\"example.video\"}\n",
        now,
    );
    let preview = remote.snapshot(now);
    assert!(preview.face.source == "SHIELD PREVIEW" && !preview.face.controls.volume);
    rig.capture(&preview, "shield-preview");
    remote.presented(&preview);
    for key in [Key::Mute, Key::Power] {
        assert!(remote.press(Tap::Key(key), now).is_none());
    }
    assert_eq!(
        remote.press(Tap::Key(Key::Play), now).as_deref(),
        Some("4 toggle\n")
    );
    assert!(remote.press(Tap::Key(Key::Next), now).is_none());
    remote.feed(
        b"{\"revision\":5,\"is_on\":true,\"result\":\"Screen changed\",\"live\":true}\n",
        now,
    );
    assert_eq!(remote.snapshot(now).status, "Screen changed");
    for key in [Key::Play, Key::Select] {
        assert!(remote.press(Tap::Key(key), now).is_none());
    }
    remote.presented(&remote.snapshot(now));
    assert_eq!(
        remote.press(Tap::Key(Key::Select), now).as_deref(),
        Some("5 select\n")
    );
    remote.feed(
        b"{\"revision\":5,\"is_on\":true,\"result\":\"Key submitted\",\"live\":true}\n",
        now,
    );
    assert_eq!(remote.snapshot(now).face.source, "SHIELD LIVE");
    now += 3000;
    assert!(remote.press(Tap::Key(Key::Home), now).is_none());
    assert_eq!(remote.snapshot(now).status, "Feed expired");
    for (revision, power, status) in [
        (6, "false", "Standby"),
        (7, "null", "Power unknown"),
        (8, "true", "Ready"),
    ] {
        remote.feed(
            format!("{{\"revision\":{revision},\"is_on\":{power}}}\n").as_bytes(),
            now,
        );
        assert!(remote.press(Tap::Key(Key::Select), now).is_none());
        assert_eq!(remote.snapshot(now).status, status);
    }
    remote.finish();
    assert_eq!(remote.snapshot(now).status, "Disconnected");

    let mut changed = ShieldRemote::new(false, "");
    let present = |rig: &mut Rig<'_>, remote: &mut ShieldRemote, t| {
        let frame = remote.snapshot(t);
        rig.render(&frame);
        remote.presented(&frame);
    };
    changed.feed(
        b"{\"revision\":4,\"is_on\":true,\"app_id\":\"first\"}\n",
        now,
    );
    present(rig, &mut changed, now);
    changed.feed(
        b"{\"revision\":5,\"is_on\":true,\"app_id\":\"second\"}\n",
        now + 1,
    );
    assert!(changed.snapshot(now + 1).face.controls.playback);
    let stale = rig.tap(CX, CY + 178);
    assert!(stale.dial_key() == Key::Play && changed.press(stale, now + 2).is_none());
    present(rig, &mut changed, now + 2);
    let fresh = rig.tap(CX, CY + 178);
    assert_eq!(changed.press(fresh, now + 3).as_deref(), Some("5 toggle\n"));
}
fn linked(rig: &mut Rig<'_>) {
    let mut remote = ShieldRemote::new(false, "Media Player");
    let mut avr = Poll::default();
    let mut z = reading("Media Player", "Stereo", -45.);
    fn read(
        remote: &mut ShieldRemote,
        avr: &mut Poll,
        z: &Reading,
        start: u64,
        end: u64,
    ) -> String {
        avr.record(z.clone(), start, end, false);
        assert!(avr.details().is_none());
        remote.update_input(avr, end).unwrap_or_default()
    }
    fn tap(remote: &mut ShieldRemote, t: u64) -> bool {
        remote.presented(&remote.snapshot(t));
        assert!(remote.press(Tap::Key(Key::Play), t).is_none());
        remote.checking()
    }
    remote.feed(
        b"{\"revision\":1,\"is_on\":true,\"app_id\":\"example.video\"}\n",
        0,
    );
    assert!(!tap(&mut remote, 1));
    assert!(read(&mut remote, &mut avr, &z, 2, 10).is_empty() && tap(&mut remote, 20));
    assert!(read(&mut remote, &mut avr, &z, 15, 30).is_empty());
    assert!(remote.press(Tap::Key(Key::Next), 40).is_none());
    assert_eq!(read(&mut remote, &mut avr, &z, 50, 60), "1 toggle\n");
    assert!(remote.update_input(&avr, 70).is_none());
    remote.feed(b"{\"revision\":1,\"is_on\":true,\"app_id\":\"example.video\",\"result\":\"Preview only\"}\n",80);
    rig.capture(&remote.snapshot(80), "shield-linked");
    assert!(tap(&mut remote, 90));
    z.zone.input = "Media Player 2".into();
    assert!(read(&mut remote, &mut avr, &z, 100, 110).is_empty() && !tap(&mut remote, 120));
    assert_eq!(remote.snapshot(120).status, "Other input");
    z.zone.input = "Media Player".into();
    assert!(read(&mut remote, &mut avr, &z, 130, 140).is_empty() && tap(&mut remote, 150));
    remote.feed(
        b"{\"revision\":2,\"is_on\":true,\"app_id\":\"other.app\"}\n",
        160,
    );
    assert!(read(&mut remote, &mut avr, &z, 155, 170).is_empty() && !remote.checking());
    assert!(tap(&mut remote, 180) && read(&mut remote, &mut avr, &z, 190, 1180).is_empty());
    assert!(!remote.checking() && remote.snapshot(1180).status == "Tap cancelled");
    assert!(tap(&mut remote, 1200));
    avr.failed("Disconnected", 1210);
    assert!(remote.update_input(&avr, 1210).is_none() && !tap(&mut remote, 1220));
    z.zone.power = Power::Standby;
    assert!(read(&mut remote, &mut avr, &z, 1230, 1240).is_empty() && !tap(&mut remote, 1250));
    assert_eq!(remote.snapshot(1250).status, "Denon standby");
}
pub fn check(rig: &mut Rig<'_>) {
    demo(rig);
    independent(rig);
    linked(rig);
}
