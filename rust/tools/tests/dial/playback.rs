use super::*;
use puck_config::Button;
use puck_sim::TvLink;

#[test]
fn infrared_hides_frame() {
    let mut trace = Trace::new(settings::parse(&example("ir-buttons.example.json")).unwrap());
    assert_eq!(trace.dial.face.pages.home.labels[0], "AVR info");
    trace.tap(Key::IrTop, 233, 55);
    assert_eq!(trace.dial.face.notice, "IR preview  /  AVR info");
    assert_eq!(trace.dial.phase(trace.now), "preview");
    assert_eq!(trace.count("Denon/DNK-04-01  /  INFO / OSD"), 1);
    let redraws = (0..28)
        .filter(|_| {
            trace.now += 125;
            trace.dial.tick(trace.now)
        })
        .count();
    assert_eq!(redraws, 1);
    assert_eq!(trace.dial.phase(trace.now), "ready");
    assert!(trace.dial.face.notice.is_empty());
    trace.tap(Key::IrLeft, 55, 233);
    assert_eq!(trace.dial.face.notice, "IR preview  /  Menu");
    assert_eq!(trace.count("Panasonic"), 1);
    trace.tap(Key::IrRight, 411, 233);
    assert_eq!(trace.dial.face.notice, "IR preview  /  Sample");
    assert_eq!(trace.count("(right)  Private frame  /  No signal sent"), 1);
    assert_eq!(trace.count("Sample"), 0);
    trace.tap(Key::Scenes, 233, 411);
    trace.tap(Key::Home, 233, 411);
    assert!(trace.dial.face.notice.is_empty());
}

#[test]
fn running_clock() {
    let start = 72000;
    let mut d = Dial::new(factory().model.clone(), start);
    assert_eq!(d.face.time(), "-56:53");
    assert!(!d.tick(start + 125));
    assert!(d.tick(start + 500));
    assert_eq!(d.face.time(), "-56:52");
    assert!(d.tick(start + 7500));
    assert_eq!(d.face.time(), "-56:45");
    assert!(d.run.host.log.lines.is_empty());
    d.press(Key::Play, start + 7500);
    assert!(!d.tick(start + 17500) && !d.face.playing && d.face.time() == "-56:45");
    assert_eq!(d.run.host.log.lines[0].0, 79500);
    d.press(Key::Play, start + 17500);
    assert!(d.tick(start + 20000) && d.face.playing && d.face.time() == "-56:43");
    d.tick(start + 77499);
    assert_eq!(d.face.screen, Screen::Awake);
    assert!(d.tick(start + 77500) && d.face.screen == Screen::Dark);
    assert!(!d.tick(start + 78500));
    d.press(Key::Play, start + 78500);
    assert!(
        !d.tick(start + 78501)
            && d.face.screen == Screen::Awake
            && d.face.playing
            && d.run.host.log.lines.len() == 2
    );
    assert!(d.tick(start + 138500) && d.face.screen == Screen::Dark);
    d.room_event("h", start + 138501);
    assert!(!d.tick(start + 138501) && d.face.volume == "-32.0");
    assert!(d.turn(-1, start + 138502) && d.face.volume == "--");
    assert_eq!(
        count(&d.run.host.log, "Checking Denon volume after wake"),
        1
    );
    assert!(d.tick(start + 138627) && d.face.volume == "-34.0");
    assert_eq!(
        count(&d.run.host.log, "Sent Denon volume -0.5 dB to -34.5"),
        1
    );
    assert!(d.tick(start + 138752) && d.face.volume == "-34.5");
    let n = d.run.host.log.lines.len();
    d.tick(start + 148752);
    assert!(d.run.host.log.lines.len() == n && d.face.volume == "-34.5");
    d.press(Key::Scenes, start + 148753);
    assert!(!d.tick(start + 150753) && d.face.view == View::Scenes);
}

#[test]
fn scene_feedback() {
    let mut c = cfg();
    c.pages.by_scene.entry("shield".into()).or_default().center = Some(Key::PauseOnly);
    c.pages
        .by_scene
        .entry("roku".into())
        .or_default()
        .ring
        .insert(1, Button::Key(Key::None));
    let mut trace = Trace::new(c);
    assert_eq!(trace.dial.face.home_scene.as_deref(), Some("shield"));
    assert_eq!(trace.dial.face.pages.home.center, Key::PauseOnly);
    assert_eq!(
        trace.dial.readings(0),
        "Media Player\tOn\tShield\tAuto  /  Compression Off  /  Dynamic Vol Off\tOn\tOn"
    );
    trace.event("n");
    assert_eq!(trace.dial.face.home_scene.as_deref(), Some(""));
    assert_eq!(trace.dial.face.pages.home.center, Key::Play);
    assert_eq!(
        trace.dial.readings(1),
        "Unknown\tUnknown\tUnknown\t\tUnknown\tUnknown"
    );
    trace.event("i");
    assert_eq!(
        trace.dial.readings(2),
        "Unknown\tUnknown\tUnknown\t\tUnknown\tUnknown"
    );
    trace.event("n");
    assert!(trace.dial.readings(3).starts_with("CBL/SAT\tOn\tWaiting\t"));
    trace.tick();
    assert_eq!(trace.dial.face.home_scene.as_deref(), Some("roku"));
    assert_eq!(trace.dial.face.pages.home.ring[1], Key::None);
    assert!(trace.dial.readings(128).starts_with("CBL/SAT\tOn\tRoku\t"));
    trace.event("s 1 lost");
    assert!(trace.dial.readings(129).ends_with("\tOn\tUnknown"));
    trace.event("s 1 normal");
    trace.event("s 1 stale");
    trace.dial.tick(5130);
    assert!(trace.dial.readings(5130).ends_with("\tOn\tStale"));
    trace.dial.press(Key::Scenes, 5140);
    trace.dial.press(Key::Scene2, 5141);
    trace.dial.tick(5142);
    assert_eq!(trace.dial.face.home_scene.as_deref(), Some(""));
    assert_eq!(trace.dial.face.pages.home.ring[1], Key::Next);
    let mut guard = fixed(cfg());
    guard.press(Key::Off, 1);
    guard.tick(126);
    guard.tick(251);
    assert_eq!(guard.run.host.status().phase, Phase::Lead);
    let at = 251 + guard.run.host.status().remaining;
    assert!(guard.room_event("s 1 stale", 252));
    guard.tick(at);
    assert_eq!(guard.run.host.seen.outlet(1).at(at), Power::Off);
    assert!(guard.readings(at).ends_with("\tOff\tStale"));
    let mut c = cfg();
    c.targets[c.initial].input = "Private route".into();
    let custom = fixed(c);
    assert_eq!(custom.home.input, "Private route");
    assert!(custom.readings(0).starts_with("custom input\tOn\tShield\t"));
}

#[test]
fn tv_link_during_reconnect() {
    let mut d = fixed(cfg());
    assert!(d.room_event("cec standby", 0));
    d.press(Key::Scene4, 1);
    for now in (126..=3251).step_by(125) {
        d.tick(now);
    }
    assert_eq!(d.devices.pending().unwrap().device(), Device::Tv);
    assert!(d.room_event("n", 3252));
    assert!(d.room_event("n", 3253));
    assert!(!d.run.host.pending());
    d.room_event("cec independent", 3254);
    assert_eq!(d.devices.link, TvLink::Standby);
    d.tick(3376);
    assert!(d.run.host.room_off(3376));
    d.room_event("cec independent", 3377);
    assert_eq!(d.devices.link, TvLink::Independent);
    d.press(Key::Scene2, 3378);
    assert_eq!(d.devices.pending().unwrap().device(), Device::Receiver);
}
