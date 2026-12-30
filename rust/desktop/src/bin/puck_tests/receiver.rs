use super::*;
use denon_client::{Command, Power, Reading, SendResult, Signal, Zone};
use puck_desktop::{
    device::{denon::Model, step::Trial},
    recording::Replay,
};
use puck_monitor::{
    Monitor, Poll,
    step::{Reply, Step},
};
use puck_sim::Fault;
mod trial;
fn zone(level: f64) -> Zone {
    Zone {
        power: Power::On,
        input: "BD".into(),
        db: Some(level),
        muted: Some(false),
        mode: "Stereo".into(),
    }
}
fn pcm() -> Signal {
    Signal {
        codec: "PCM".into(),
        sample_rate: "48 kHz".into(),
        hdmi_in: "2160p".into(),
        hdmi_out: "1080p".into(),
        ..Default::default()
    }
}
fn sample(z: &Zone, details: bool) -> Reading {
    Reading {
        zone: z.clone(),
        signal: details.then(pcm),
    }
}
fn snapshot(p: &Poll, t: u64) -> Dashboard {
    monitor(p, t, Settings::default())
}

fn polling() {
    let mut z = zone(-40.);
    let mut p = Poll::default();
    assert!(p.due(0) && p.details().is_none());
    p.record(sample(&z, false), 0, 100, true);
    let d = snapshot(&p, 100);
    assert!(d.face.volume == "-40.0" && d.face.detail.is_empty());
    assert!(p.due(100) && p.details().unwrap().input == "BD");
    p.record(sample(&z, true), 100, 400, true);
    assert!(!p.due(400) && p.due(2100) && p.details().is_none());
    z.db = Some(-42.);
    p.record(sample(&z, false), 2100, 2200, true);
    let d = snapshot(&p, 2200);
    assert!(d.face.volume == "-42.0" && !d.face.detail.is_empty() && !p.due(2200));
    p.record(sample(&z, false), 4200, 4400, true);
    assert!(p.due(4400) && p.details().is_some());
    let d = snapshot(&p, 6100);
    assert!(d.face.detail.is_empty() && d.face.video.is_empty() && d.connected);
    p.record(sample(&z, true), 4400, 6200, true);
    z.input = "MPLAY".into();
    p.record(sample(&z, false), 6400, 6500, true);
    assert!(snapshot(&p, 6500).face.detail.is_empty() && p.details().unwrap().input == "MPLAY");
    p.failed("Denon unreachable", 6600);
    assert!(
        !snapshot(&p, 6600).connected && !p.due(11599) && p.due(11600) && p.details().is_none()
    );
    z.power = Power::Standby;
    p.record(sample(&z, false), 11600, 11700, true);
    assert!(
        snapshot(&p, 11700).face.audio == "Standby"
            && p.details().is_none()
            && !snapshot(&p, 17600).connected
    );
    z.power = Power::On;
    p.record(sample(&z, false), 18000, 18050, true);
    p.record(sample(&z, true), 18050, 18100, true);
    assert!(!snapshot(&p, 18100).face.video.is_empty());
    z.mode = "Direct".into();
    p.record(sample(&z, false), 18200, 18300, true);
    let d = snapshot(&p, 18300);
    assert!(d.face.detail.is_empty() && d.face.video.is_empty() && p.details().is_some());
    assert_eq!(p.input_since(), 18050);
    p.record(sample(&z, false), 18300, 18400, true);
    assert!(snapshot(&p, 18400).connected && !p.due(18400));

    let mut dial = Monitor::new(0, puck_config::files::factory_face());
    let z = zone(-40.);
    for (start, details) in [(0, false), (100, true), (4100, false)] {
        dial.begin(start);
        dial.finish(Some(sample(&z, details)), start + 100, true);
    }
    assert!(dial.poll.details().is_some() && !dial.face.detail.is_empty());
    dial.begin(4200);
    assert!(!dial.tick(6099) && dial.tick(6100) && dial.pending());
    assert!(
        dial.face.detail.is_empty()
            && dial.face.video.is_empty()
            && dial.face.volume == "-40.0"
            && !dial.face.warning
    );
    dial.finish(Some(sample(&z, false)), 6200, true);
    assert!(!dial.pending() && dial.face.volume == "-40.0" && dial.face.detail.is_empty());
}
fn replay(rig: &mut Rig<'_>) {
    let mut r = Replay::read(&include_bytes!("../../../../../denon.example.jsonl")[..]).unwrap();
    let settings = Settings::default();
    assert!(!r.snapshot(0, settings).connected);
    assert_eq!(r.snapshot(125, settings).face.audio, "Standby");
    let pcm = r.snapshot(2500, settings);
    assert!(
        pcm.face.observer == "DENON REPLAY" && pcm.face.read_only() && pcm.status == "Replaying"
    );
    assert!(pcm.face.detail == "PCM  2.0  48 kHz" && pcm.extra_rows[0].1 == "--");
    assert_eq!(r.snapshot(4375, settings).face.volume, "-46.5");
    assert!(r.snapshot(6500, settings).face.detail.is_empty());
    let disc = r.snapshot(6750, settings);
    assert!(
        disc.face.audio == "Mode  Dolby Surround"
            && disc.face.detail == "Dolby Digital  5.1  48 kHz"
    );
    assert_eq!(disc.face.video, "2160p HDR10 > 2160p SDR");
    assert!(disc.extra_rows[0].1 == "Medium" && disc.extra_rows[3].1 == "Off");
    let prefs = Settings {
        volume_ring: false,
        show_audio: false,
        ..settings
    };
    let compact = r.snapshot(6750, prefs);
    assert!(
        !compact.face.settings.volume_ring
            && compact.face.audio.is_empty()
            && compact.face.detail.is_empty()
    );
    assert!(compact.extra_rows[0] == disc.extra_rows[0] && compact.note == disc.note);
    rig.capture(&disc, "denon-replay");
    assert_eq!(rig.key(CX, CY), Key::None);
    assert!(r.snapshot(8625, settings).face.muted);
    assert_eq!(r.snapshot(11000, settings).face.detail, pcm.face.detail);
    let lost = r.snapshot(14625, settings);
    assert!(!lost.connected && lost.face.detail.is_empty() && lost.rows[0].1 == "Unknown");
    rig.capture(&lost, "denon-replay-lost");
    assert_eq!(r.snapshot(19750, settings).rows[3].1, "--");
    assert_eq!(r.snapshot(20000, settings).rows[3].1, "Off");
    assert_eq!(r.snapshot(30000, prefs).face.audio, "Standby");
    assert_eq!(r.snapshot(30000, settings).status, "Replay complete");
    r.step(-1, 30000);
    let paused = r.snapshot(50000, settings);
    assert!(paused.face.detail == "Signal  PCM  48 kHz" && paused.status == "Paused");
    r.step(-3, 50000);
    assert!(!r.snapshot(50000, settings).face.muted);
    r.toggle(50000);
    assert_eq!(r.snapshot(50125, settings).face.detail, pcm.face.detail);
    r.restart(51000);
    assert!(!r.snapshot(51000, settings).connected);

    let slow = br#"{"at_ms":2000,"read_ms":1900,"zone":{"on":true,"input":"BD"}}
{"at_ms":8100,"read_ms":6100,"zone":{"on":true,"input":"BD"}}"#;
    let mut delay = Replay::read(&slow[..]).unwrap();
    assert!(delay.snapshot(6099, settings).connected);
    for t in [6100, 8100] {
        assert_eq!(delay.snapshot(t, settings).status, "Reading expired");
    }
    let broken = br#"{"at_ms":20,"read_ms":5,"unavailable":true}
{"at_ms":"#;
    assert!(Replay::read(&broken[..]).err().unwrap().contains("line 2"));
}

fn wake(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let mut fresh = Dial::new(cfg.clone(), 0);
    fresh.power.screen = Screen::Dark;
    fresh.turn(-1, 6000);
    assert_eq!(fresh.face.volume, "--");
    fresh.tick(6125);
    assert_eq!(fresh.face.volume, "-32.0");
    fresh.tick(6250);
    assert_eq!(fresh.face.volume, "-32.5");
    let idle = cfg.policy.sleep_after + 13000;
    for powered in [true, false] {
        let mut config = cfg.clone();
        if !powered {
            Arc::make_mut(&mut config).initial = 0;
        }
        let mut d = Dial::new(config, 0);
        d.apply_test(Fault::Offline, 0);
        d.press(Key::Off, 1);
        for t in (126..=13000).step_by(125) {
            d.tick(t);
        }
        d.tick(idle);
        assert!(d.snapshot(idle).retry);
        if powered {
            assert_eq!(d.face.screen, Screen::Dark);
            continue;
        }
        assert_eq!(d.face.screen, Screen::Asleep);
        assert!(!d.turn(1, idle + 1));
        assert!(d.face.screen == Screen::Asleep && d.snapshot(idle + 2).retry);
        d.press(Key::Power, idle + 3);
        d.tick(idle + 4);
        assert!(d.face.screen == Screen::Awake && d.snapshot(idle + 4).retry);
        d.power.screen = Screen::Dark;
        d.turn(1, idle + 5);
        assert!(
            d.face.screen == Screen::Awake
                && d.run.host.seen.receiver.at(idle + 5) == puck_room::Power::Off
        );
    }
    let mut m = Model::default();
    rig.render(&m.snapshot());
    m.press(rig.key(CX, CY + 177), 1);
    assert_eq!(m.snapshot().face.screen, Screen::Dark);
    m.tool(Tool::Remote, 5000);
    m.update(5100);
    m.turn(-1, 5200);
    m.update(5499);
    let d = m.snapshot();
    assert_eq!(requests(&m), 0);
    assert!(d.face.volume == "--" && d.face.detail == "Turn  -0.5 dB");
    rig.capture(&d, "denon-wake");
    m.update(5500);
    assert_eq!(m.last_path, "/goform/formiPhoneAppVolume.xml?1+-47.5");
    m.update(5800);
    assert_level(&m, "-47.5", 1);
    m.press(Key::ScreenOff, 5900);
    rig.render(&m.snapshot());
    m.press(rig.key(CX, CY - 178), 6000);
    m.update(6030);
    assert!(!m.snapshot().face.muted && m.snapshot().face.screen == Screen::Awake);
    m.press(Key::ScreenOff, 6100);
    m.tool(Tool::Loss, 6101);
    m.turn(1, 6200);
    m.update(7400);
    m.update(7425);
    assert_eq!(m.snapshot().status, "Turn expired");
    assert_eq!(m.snapshot().note, "No volume request sent");
    assert_level(&m, "-47.5", 1);
    rig.capture(&m.snapshot(), "denon-wake-expired");
    m.press(Key::ScreenOff, 7500);
    m.turn(1, 7510);
    m.tool(Tool::Link, 7600);
    m.tool(Tool::Link, 7700);
    m.update(7800);
    assert_level(&m, "-47.5", 1);
    m.press(Key::ScreenOff, 7900);
    m.turn(-1, 7910);
    m.tool(Tool::Input, 8000);
    m.update(8500);
    assert_level(&m, "-47.5", 2);
    assert_eq!(m.snapshot().rows[0].1, "CBL/SAT");
}
fn requests(m: &Model) -> u32 {
    m.snapshot().dial_demo.unwrap().requests
}
#[track_caller]
fn assert_level(m: &Model, volume: &str, count: u32) {
    assert_eq!(m.snapshot().face.volume, volume);
    assert_eq!(requests(m), count);
}
fn demo(rig: &mut Rig<'_>) {
    let mut m = Model::default();
    rig.render(&m.snapshot());
    use Tool::*;
    for (x, y, tool) in [
        (710, 480, Compression),
        (805, 480, DynamicVolume),
        (690, 520, Remote),
        (830, 520, Loss),
        (710, 580, Link),
        (830, 580, Standby),
    ] {
        assert_eq!(rig.tap(x, y), Tap::Tool(tool));
    }
    for (dx, dy, key) in [
        (-178, 0, Key::Quieter),
        (178, 0, Key::Louder),
        (0, 0, Key::None),
        (0, 177, Key::ScreenOff),
    ] {
        assert_eq!(rig.key(CX + dx, CY + dy), key);
    }
    assert!(!m.update(0));
    m.turn(1, 0);
    m.turn(-1, 0);
    let frame = m.snapshot();
    assert!(frame.status == "No change" && frame.face.volume_only && frame.face.volume == "-45.0");
    m.turn(4, 1);
    m.update(75);
    assert!(m.last_path.is_empty());
    m.update(76);
    assert_eq!(m.last_path, "/goform/formiPhoneAppVolume.xml?1+-43.0");
    let f = m.snapshot().face;
    assert!(f.volume == "-45.0" && f.detail == "Target  -43.0 dB");
    m.update(376);
    assert!(m.snapshot().face.volume == "-43.0" && m.snapshot().face.audio == "Auto");
    m.press(Key::Mute, 400);
    m.update(400);
    assert_eq!(m.last_path, "/goform/formiPhoneAppMute.xml?1+MuteOn");
    assert!(!m.snapshot().face.muted);
    m.update(700);
    assert!(m.snapshot().face.muted);
    m.press(Key::Mute, 710);
    m.update(710);
    m.update(1010);
    assert!(!m.snapshot().face.muted && requests(&m) == 3);
    m.tool(Loss, 1011);
    m.turn(2, 1100);
    m.update(1175);
    assert_eq!(m.snapshot().status, "Reply lost");
    m.turn(5, 1300);
    m.update(2375);
    assert_eq!(m.snapshot().face.volume, "--");
    assert_eq!(m.snapshot().status, "Timed out");
    assert_eq!(m.snapshot().note, "Refreshing without retry");
    m.update(2400);
    assert_eq!(m.snapshot().status, "Recovered");
    assert_eq!(m.snapshot().note, "Reply lost, refreshed without retry");
    assert_level(&m, "-42.0", 4);
    m.turn(3, 2500);
    m.update(2575);
    m.turn(4, 2600);
    m.tool(Remote, 2650);
    m.update(2800);
    assert_level(&m, "-42.5", 5);
    m.turn(3, 2900);
    m.tool(Link, 2920);
    m.turn(99, 3000);
    m.update(3300);
    let d = m.snapshot();
    assert!(!d.connected && d.face.volume == "--" && !d.face.controls.volume);
    rig.render(&d);
    assert_eq!(rig.key(CX - 178, CY), Key::None);
    m.tool(Link, 3400);
    assert_eq!(m.snapshot().status, "Reading state");
    m.update(3425);
    assert_eq!(m.snapshot().status, "Reconnected");
    assert_level(&m, "-42.5", 5);
    m.tool(Standby, 3500);
    m.turn(-1, 3550);
    m.update(3600);
    assert!(m.snapshot().status == "Standby" && requests(&m) == 6);
    m.tool(Standby, 3700);
    m.update(3725);
    m.turn(1, 3730);
    m.tool(Input, 3740);
    assert_eq!(m.last_path, "/goform/formiPhoneAppDirect.xml?SISAT/CBL");
    m.update(4040);
    assert_eq!(m.snapshot().rows[0].1, "CBL/SAT");
    for (at, tool, i, old, new) in [
        (4050, Compression, 2, "Off", "Low"),
        (4360, DynamicVolume, 3, "Off", "Light"),
        (4670, Sound, 1, "Auto", "Stereo"),
    ] {
        m.tool(tool, at);
        assert_eq!(m.snapshot().rows[i].1, old);
        m.update(at + 300);
        assert_eq!(m.snapshot().rows[i].1, new);
    }
    rig.capture(&m.snapshot(), "denon-demo");
    assert_eq!(m.snapshot().face.volume, "-42.5");
}
pub fn check(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    polling();
    replay(rig);
    demo(rig);
    wake(rig, cfg);
    trial::check(rig);
    let mut z = zone(-35.);
    z.power = Power::Standby;
    z.input = "NET".into();
    let standby = denon(&sample(&z, true), Settings::default());
    let f = &standby.face;
    assert!(standby.connected && f.read_only() && f.audio == "Standby");
    assert!(f.volume == "--" && f.detail.is_empty() && !f.playing && f.video.is_empty());
    assert_eq!(standby.rows[2], row("Last level", "-35.0 dB"));
    rig.capture(&standby, "denon-standby");
    z.power = Power::On;
    z.db = Some(-31.5);
    let awake = denon(&sample(&z, true), Settings::default());
    let f = &awake.face;
    assert!(f.volume == "-31.5" && f.audio == "Mode  Stereo");
    assert!(f.detail == "Signal  PCM  48 kHz" && f.observer == "DENON DIRECT");
    assert_eq!(awake.note, "HDMI  In 2160p  /  Out 1080p");
    assert_eq!(f.video, "In 2160p  /  Out 1080p");
    rig.capture(&awake, "denon-active");
    let expired = idle("Reading expired", Settings::default());
    assert!(!expired.connected && expired.rows[0].1 == "Unknown" && expired.face.volume == "--");
    assert!(expired.face.warning && expired.face.notice == "Reading expired");
}
