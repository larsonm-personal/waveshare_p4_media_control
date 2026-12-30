use super::*;
use denon_client::{Power, Reading, Signal, Zone};
use puck_monitor::{Match, Monitor, Poll};
pub mod samples;
mod shield;
fn reading(input: &str, mode: &str, db: f64) -> Reading {
    Reading {
        zone: Zone {
            power: Power::On,
            db: Some(db),
            input: input.into(),
            muted: Some(false),
            mode: mode.into(),
        },
        signal: None,
    }
}

fn television(rig: &mut Rig<'_>) {
    let mut demo = TvDemo::default();
    let s = Settings::default();
    let hdmi = demo.snapshot(0, s);
    assert!(
        hdmi.face.read_only()
            && hdmi.face.source == "MPLAY"
            && hdmi.face.media_format == "LG   HDMI3"
    );
    assert!(hdmi.face.detail == "Signal  PCM  48 kHz" && hdmi.note == "Receiver");
    rig.capture(&hdmi, "tv-hdmi");
    assert!(rig.key(CX, CY) == Key::None && rig.key(CX, CY + 177) == Key::None);
    let disc = demo.snapshot(4000, s);
    assert!(disc.face.source == "BD" && disc.face.media_format == hdmi.face.media_format);
    assert!(disc.face.detail == "Signal  DTS-HD MA  48 kHz" && disc.face.video == hdmi.face.video);
    let app = demo.snapshot(8000, s);
    assert!(app.face.source == "TV Audio" && app.face.media_format == "LG   Movies");
    assert!(
        app.extra_rows[1].1 == "--"
            && app.extra_rows[2].1 == "app.movies"
            && app.face.video.is_empty()
    );
    rig.capture(&app, "tv-app");
    let standby = demo.snapshot(12000, s);
    assert!(standby.extra_rows[0].1 == "Active Standby" && standby.extra_rows[2].1 == "--");
    let lost = demo.snapshot(16000, s);
    assert!(!lost.connected && lost.face.warning);
    assert!(
        lost.status == "LG unavailable"
            && lost.extra_rows[0].1 == "--"
            && lost.face.volume == "-42.5"
    );
    rig.capture(&lost, "tv-lost");
    let no_avr = demo.snapshot(20000, s);
    assert!(no_avr.face.audio == "AVR unavailable" && !no_avr.face.warning);
    assert!(
        no_avr.face.volume == "--"
            && no_avr.rows[0].1 == "Unknown"
            && no_avr.extra_rows[1].1 == "HDMI3"
    );
    rig.capture(&no_avr, "tv-no-avr");
    assert!(demo.snapshot(24000, s).face.source == "MPLAY");

    let mut avr = Poll::default();
    let mut tv = TvView::default();
    tv.feed(b"{\"input_id\":\"HD", 10);
    assert!(tv.snapshot(&avr, 10, s).status == "Waiting for LG");
    tv.feed(b"MI1\"}\n{\"app_id\":\"hdmi.app\",\"input_id\":null}\n", 20);
    assert!(tv.snapshot(&avr, 20, s).extra_rows[1].1 == "--"); // Never guess a port from an app ID.
    tv.feed(b"{\"power\":\"Active\",\"input_id\":\"HDMI2\"}\n", 1000);
    avr.record(reading("BD", "Direct", -45.), 4000, 4000, true);
    assert!(tv.snapshot(&avr, 4999, s).extra_rows[1].1 == "HDMI2");
    let expired = tv.snapshot(&avr, 5000, s);
    assert!(expired.status == "LG reading expired" && expired.extra_rows[0].1 == "--");
    assert!(expired.face.source == "BD" && expired.face.volume == "-45.0");
    tv.feed(b"{\"app_title\":\"Movies\"}\n", 5200);
    assert!(tv.snapshot(&avr, 5200, s).face.media_format == "LG   Movies");
    tv.finish();
    assert!(
        tv.snapshot(&avr, 5201, s).status == "LG reader stopped"
            && tv.snapshot(&avr, 5201, s).note == "TV power unknown"
    );
}
fn room(rig: &mut Rig<'_>) {
    let mut demo = RoomDemo::default();
    let s = Settings::default();
    assert!(demo.snapshot(0, s).face.progress.is_none());
    let playing = demo.snapshot(1000, s);
    assert!(
        playing.face.read_only()
            && playing.face.volume == "-42.5"
            && playing.face.percentage() == Some(43)
    );
    assert!(
        playing.face.detail == "Signal  PCM  48 kHz" && playing.extra_rows[2].1 == "avc1, mp4a"
    );
    assert!(playing.face.video == "In 2160p  /  Out 2160p" && playing.note == "Mountain crossing");
    assert!(playing.face.media_format == "Cast  avc1, mp4a");
    rig.capture(&playing, "room-playing");
    assert!(rig.key(CX, CY) == Key::None && rig.key(CX, CY + 177) == Key::None);
    let paused = demo.snapshot(4000, s);
    assert!(paused.face.time() == demo.snapshot(6500, s).face.time() && !paused.face.playing);
    let disc = demo.snapshot(8000, s);
    assert!(
        disc.face.source == "BD" && disc.face.progress.is_none() && disc.face.time().is_empty()
    );
    assert!(disc.face.detail == "Signal  DTS-HD MA  48 kHz" && disc.note != playing.note);
    assert!(disc.face.media_format.is_empty());
    rig.capture(&disc, "room-disc");
    let movie = demo.snapshot(9000, s);
    assert!(
        movie.status == "Disc  /  Playing"
            && movie.face.percentage() == Some(40)
            && movie.face.time() == "-65:59"
    );
    assert!(movie.face.media_format.is_empty() && movie.extra_rows[1].1 == "44:01");
    rig.capture(&movie, "disc-room");
    assert!(demo.snapshot(12000, s).status == "Waiting for Cast");
    assert!(
        demo.snapshot(13000, s)
            .face
            .percentage()
            .is_some_and(|p| p > 0)
    );
    let live = demo.snapshot(16000, s);
    assert!(live.face.progress.is_none() && live.face.audio == "Playing  /  Live");
    assert!(live.face.media_format == "Cast  video/webm");
    rig.capture(&live, "room-live");
    let lost = demo.snapshot(20000, s);
    assert!(lost.connected && lost.face.volume == "-42.5" && lost.status == "Cast unavailable");
    assert!(lost.face.warning && lost.face.media_format.is_empty());
    rig.capture(&lost, "room-lost");

    let mut avr = Poll::default();
    let mut cast = PlayerView::default();
    let mut z = reading("Media Player", "Stereo", -47.);
    let mut sample = json!({"playback":{"title":"Private title","state":"PLAYING","position_ms":2000,"duration_ms":10000,"rate":1},
        "volume_level":0.99,"muted":true});
    let report =
        |cast: &mut PlayerView, sample: &Json, at| cast.feed(format!("{sample}\n").as_bytes(), at);
    let view = |avr: &Poll, cast: &PlayerView, t| room_dashboard(avr, cast, "Media Player", t, s);
    report(&mut cast, &sample, 10);
    avr.record(z.clone(), 20, 30, true);
    assert_eq!(view(&avr, &cast, 30).face.progress, None);
    report(&mut cast, &sample, 40);
    assert!(
        view(&avr, &cast, 40).face.percentage() == Some(20)
            && view(&avr, &cast, 40).face.volume == "-47.0"
            && !view(&avr, &cast, 40).face.muted
    );
    assert!(
        room_dashboard(&avr, &cast, "MPLAY", 40, s)
            .face
            .progress
            .is_none()
    );
    z.zone.db = Some(-48.);
    z.zone.mode = "Direct".into();
    avr.record(z.clone(), 50, 60, true);
    assert!(
        view(&avr, &cast, 60).face.percentage() == Some(20)
            && view(&avr, &cast, 60).face.volume == "-48.0"
    );
    z.zone.input = "BD".into();
    avr.record(z.clone(), 70, 80, true);
    report(&mut cast, &sample, 90);
    assert!(
        view(&avr, &cast, 90).face.progress.is_none()
            && view(&avr, &cast, 90).note != "Private title"
    );
    z.zone.input = "Media Player".into();
    avr.record(z.clone(), 100, 110, true);
    assert!(view(&avr, &cast, 110).face.progress.is_none());
    sample.set("read_ms", 30);
    report(&mut cast, &sample, 115);
    assert!(view(&avr, &cast, 115).status == "Waiting for Cast");
    sample.set("read_ms", 2);
    sample.set("active_input", false);
    report(&mut cast, &sample, 120);
    assert!(
        view(&avr, &cast, 120).status == "Cast HDMI inactive"
            && view(&avr, &cast, 120).face.progress.is_none()
    );
    sample.set("active_input", true);
    sample.set("hdmi_standby", true);
    report(&mut cast, &sample, 130);
    assert!(view(&avr, &cast, 130).face.progress.is_none());
    sample.set("hdmi_standby", false);
    report(&mut cast, &sample, 140);
    assert!(view(&avr, &cast, 140).face.percentage() == Some(20));
    avr.record(z.clone(), 4000, 4020, true);
    assert!(
        view(&avr, &cast, 6140).status == "Reading expired"
            && view(&avr, &cast, 6140).face.volume == "-48.0"
    );
    report(&mut cast, &sample, 9900);
    assert!(
        !view(&avr, &cast, 10000).connected && view(&avr, &cast, 10000).face.progress.is_none()
    );
    avr.record(z.clone(), 10010, 10020, true);
    assert!(view(&avr, &cast, 10020).status == "Waiting for Cast");
    report(&mut cast, &sample, 10030);
    assert!(view(&avr, &cast, 10030).face.percentage() == Some(20));
    z.zone.power = Power::Standby;
    avr.record(z.clone(), 10040, 10045, true);
    assert!(
        view(&avr, &cast, 10045).face.audio == "Standby"
            && view(&avr, &cast, 10045).face.progress.is_none()
    );
    avr.failed("Offline", 10050);
    assert!(
        view(&avr, &cast, 10050).face.volume == "--"
            && view(&avr, &cast, 10050).note != "Private title"
    );
}
fn preferences(rig: &mut Rig<'_>) {
    use puck_config::settings::display;
    let defaults = Settings::default();
    assert!(
        defaults.volume_ring && defaults.show_audio && defaults.show_video && !defaults.elapsed
    );
    let preview = Json::parse(include_bytes!("../../../../../display.example.json")).unwrap();
    let settings = display(&preview["display"], false).unwrap();
    assert!(
        settings.show_audio && !settings.show_video && settings.elapsed && !settings.volume_ring
    );
    assert!(display(&json!({"elapsed_time":1}), false).is_err());
    let mut demo = RoomDemo::default();
    demo.snapshot(0, settings);
    let mut film = demo.snapshot(1000, settings);
    assert!(
        film.face.percentage() == Some(43)
            && film.face.time() == "1:09"
            && film.face.audio == "Playing"
    );
    assert!(film.face.detail == "Signal  PCM  48 kHz" && !film.face.settings.volume_ring);
    assert!(film.face.media_format.is_empty() && film.extra_rows[2].1 == "avc1, mp4a");
    assert!(film.face.video == "In 2160p  /  Out 2160p" && film.note == "Mountain crossing");
    rig.capture(&film, "room-elapsed");

    // Hiding HDMI should have exactly the same visual effect as omitting its line.
    let pixels = |rig: &mut Rig<'_>, d: &Dashboard| rig.display.render(d.clone(), 0).to_vec();
    let hidden = pixels(rig, &film);
    film.face.settings.show_video = true;
    assert!(pixels(rig, &film) != hidden);
    film.face.video.clear();
    assert!(pixels(rig, &film) == hidden);

    let other = Settings {
        show_audio: false,
        ..Default::default()
    };
    let paused = demo.snapshot(4000, other);
    assert!(
        paused.face.time() == "-1:28"
            && paused.face.audio == "Paused"
            && paused.face.detail.is_empty()
    );
    assert!(paused.face.media_format == "Cast  avc1, mp4a" && paused.face.settings.volume_ring);
    assert!(demo.snapshot(8000, settings).face.time().is_empty());
    let movie = demo.snapshot(9000, settings);
    assert!(movie.face.time() == "44:01" && movie.extra_rows[3].1 == "65:59");
    assert!(demo.snapshot(16000, settings).face.time().is_empty());
    let live = demo.snapshot(17000, settings);
    assert!(live.face.time().is_empty() && live.face.audio == "Playing  /  Live");
    let lost = demo.snapshot(20000, other);
    assert!(lost.face.warning && lost.status == "Cast unavailable" && lost.face.detail.is_empty());
    assert!(idle("Reading expired", settings).face.warning);
}

fn watch() {
    assert!(RoomWatch::new("BD", "BD").is_err());
    let mut watch = RoomWatch::new("Media Player", "BD").unwrap();
    let mut avr = Poll::default();
    let mut z = reading("TV Audio", "Direct", -45.);
    let view = |watch: &RoomWatch, avr: &Poll, t| watch.snapshot(avr, t, Settings::default());
    let select = |watch: &mut RoomWatch, avr: &mut Poll, z: &Reading, input: &str, now| {
        let mut r = z.clone();
        r.zone.input = input.into();
        avr.record(r, now, now, true);
        watch.update(avr, now).unwrap_or_default()
    };
    let cast = "{\"session\":1,\"playback\":{\"state\":\"PLAYING\",\"title\":\"First\"}}\n";
    let disc =
        "{\"session\":2,\"playback\":{\"state\":\"PAUSED\",\"position_ms\":1,\"duration_ms\":4}}\n";
    assert!(watch.update(&avr, 0).unwrap_or_default().is_empty());
    assert!(
        select(&mut watch, &mut avr, &z, "MPLAY", 10).is_empty()
            && view(&watch, &avr, 10).status == "Receiver only"
    );
    assert!(select(&mut watch, &mut avr, &z, "Media Player", 20) == "cast 1\n");

    watch.player.feed(cast.as_bytes(), 30);
    assert!(view(&watch, &avr, 30).note == "First" && view(&watch, &avr, 30).face.read_only());
    z.zone.db = Some(-46.);
    assert!(
        select(&mut watch, &mut avr, &z, "Media Player", 40).is_empty()
            && view(&watch, &avr, 40).face.volume == "-46.0"
    );

    assert!(select(&mut watch, &mut avr, &z, "BD", 50) == "disc 2\n");
    assert!(
        view(&watch, &avr, 50).note != "First" && view(&watch, &avr, 50).face.progress.is_none()
    );

    watch.player.feed(format!("{disc}{cast}").as_bytes(), 60);
    assert!(
        view(&watch, &avr, 60).status == "Disc  /  Paused"
            && view(&watch, &avr, 60).face.percentage() == Some(25)
    );
    assert!(select(&mut watch, &mut avr, &z, "Media Player", 70) == "cast 3\n");
    watch.player.feed(format!("{cast}{disc}").as_bytes(), 80);
    assert!(
        view(&watch, &avr, 80).status == "Connecting"
            && view(&watch, &avr, 80).face.progress.is_none()
    );
    watch.player.feed(b"{\"session\":3,", 90);
    watch.player.feed(
        b"\"playback\":{\"state\":\"PAUSED\",\"title\":\"Back\"}}\n",
        95,
    );
    assert!(view(&watch, &avr, 95).note == "Back");
    watch
        .player
        .feed(b"{\"session\":3,\"stopped\":true}\n", 100);
    assert!(
        view(&watch, &avr, 100).status == "Reader stopped"
            && view(&watch, &avr, 100).face.volume == "-46.0"
    );
    assert!(select(&mut watch, &mut avr, &z, "Media Player", 110).is_empty()); // No restart loop after three failures.

    assert!(select(&mut watch, &mut avr, &z, "TV Audio", 120) == "none 4\n");
    assert!(
        view(&watch, &avr, 120).status == "Receiver only"
            && view(&watch, &avr, 120).face.volume == "-46.0"
    );
    assert!(select(&mut watch, &mut avr, &z, "BD", 130) == "disc 5\n");
    z.zone.power = Power::Standby;
    assert!(
        select(&mut watch, &mut avr, &z, "BD", 140) == "none 6\n"
            && view(&watch, &avr, 140).face.audio == "Standby"
    );
    z.zone.power = Power::On;
    assert!(select(&mut watch, &mut avr, &z, "BD", 150) == "disc 7\n");
    avr.failed("Offline", 160);
    assert!(
        watch.update(&avr, 160).unwrap_or_default() == "none 8\n"
            && !view(&watch, &avr, 160).connected
    );
    assert!(select(&mut watch, &mut avr, &z, "BD", 170) == "disc 9\n");
    assert!(
        watch.update(&avr, 6170).unwrap_or_default() == "none 10\n"
            && view(&watch, &avr, 6170).status == "Reading expired"
    );
    assert!(select(&mut watch, &mut avr, &z, "BD", 6180) == "disc 11\n");
    assert!(select(&mut watch, &mut avr, &z, "BD", 13000) == "disc 12\n"); // A full expiry between UI frames.
}

fn shared() {
    let mut avr = Poll::default();
    let mut d = Monitor::new(0, puck_config::files::factory_face());
    let mut player = PlayerView::default();
    let source = |avr: &mut Poll, d: &mut Monitor, input: &str, t: u64| {
        let mut r = reading(input, "Stereo", -42.5);
        r.signal = Some(Signal {
            codec: "PCM".into(),
            sample_rate: "48 kHz".into(),
            hdmi_in: "2160p".into(),
            hdmi_out: "1080p".into(),
            ..Default::default()
        });
        avr.record(r.clone(), t, t, false);
        d.begin(t);
        d.finish(Some(r), t, false);
    };
    let compare = |avr: &Poll, d: &mut Monitor, player: &PlayerView, t: u64| {
        d.tick(t);
        let expected = room_dashboard(avr, player, "MPLAY", t, Settings::default()).face;
        let f = &d.face;
        assert!(
            f.source == expected.source && f.volume == expected.volume && f.muted == expected.muted
        );
        assert!(
            f.audio == expected.audio && f.video == expected.video && f.detail == expected.detail
        );
        assert!(
            f.progress == expected.progress
                && f.time() == expected.time()
                && f.playing == expected.playing
        );
        assert!(f.media_format == expected.media_format && f.read_only() && !f.controls.playback);
    };
    let movie = br#"{"read_ms":20,"playback":{"state":"PLAYING","rate":1,"position_ms":3000,"duration_ms":10000,"codecs":"avc1"}}
"#;
    source(&mut avr, &mut d, "MPLAY", 100);
    player.feed(movie, 200);
    assert!(d.observe("MPLAY", player.playback.clone(), 200) == Match::Attached);
    compare(&avr, &mut d, &player, 1200);
    assert!(d.face.time() == "-0:06" && d.face.media_format == "Cast  avc1");
    assert!(d.face.detail == "Signal  PCM  48 kHz" && !d.face.video.is_empty());
    source(&mut avr, &mut d, "BD", 1300);
    compare(&avr, &mut d, &player, 1300);
    source(&mut avr, &mut d, "MPLAY", 1400);
    player.feed(movie, 1410); // This read started on BD.
    assert!(d.observe("MPLAY", player.playback.clone(), 1410) == Match::Waiting);
    compare(&avr, &mut d, &player, 1410);
    assert!(d.face.progress.is_none() && d.face.media_format.is_empty());
    player.feed(movie, 1500);
    assert!(d.observe("MPLAY", player.playback.clone(), 1500) == Match::Attached);
    source(&mut avr, &mut d, "MPLAY", 5000);
    compare(&avr, &mut d, &player, 7479);
    assert!(d.face.progress.is_some());
    compare(&avr, &mut d, &player, 7480); // Six seconds from the start of the player read.
    assert!(d.face.progress.is_none() && !d.face.detail.is_empty());
}
pub fn check(rig: &mut Rig<'_>) {
    watch();
    samples::split();
    shared();
    shield::check(rig);
    television(rig);
    room(rig);
    preferences(rig);
}
