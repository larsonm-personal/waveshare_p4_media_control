use super::*;
fn read(player: &mut PlayerView, now: u64) -> Dashboard {
    let mut line = String::new();
    assert_ne!(std::io::stdin().read_line(&mut line).unwrap(), 0);
    if !line.ends_with('\n') {
        line.push('\n');
    }
    player.feed(line.as_bytes(), now);
    player.snapshot(now, Settings::default())
}
fn receiver(r: &Reading, codec: &str, video: &str) -> Poll {
    let mut avr = Poll::default();
    avr.record(r.clone(), 0, 0, true);
    let mut next = r.clone();
    next.signal = Some(Signal {
        codec: codec.into(),
        sample_rate: "48 kHz".into(),
        hdmi_in: video.into(),
        hdmi_out: video.into(),
        ..Default::default()
    });
    avr.record(next, 10, 20, true);
    avr
}
pub fn heos(rig: &mut Rig<'_>) {
    let mut player = PlayerView::new(PlayerKind::Heos, 0);
    let mut z = reading("HEOS", "Stereo", -42.5);
    let mut avr = receiver(&z, "PCM", "");
    let room = |a: &Poll, p: &PlayerView, t| room_dashboard(a, p, "HEOS", t, Settings::default());
    let playing = read(&mut player, 100);
    assert!(playing.face.observer == "HEOS DEMO" && playing.face.read_only());
    assert!(playing.face.detail == "Evening Walk" && playing.face.audio == "Sample Artist");
    assert!(playing.face.percentage() == Some(40) && playing.face.time() == "-2:21");
    assert!(playing.extra_rows[1].1 == "1024" && playing.rows[1].1 == "1:34");
    rig.capture(&playing, "heos-playing");
    assert!(rig.key(CX, CY) == Key::None);
    let combined = room(&avr, &player, 100);
    assert!(combined.status == "HEOS  /  Playing" && combined.face.volume == "-42.5");
    assert!(combined.face.detail == "Signal  PCM  48 kHz" && combined.face.media_format.is_empty());
    assert!(combined.face.percentage() == Some(40) && combined.note == "Evening Walk");
    rig.capture(&combined, "heos-room");

    let paused = read(&mut player, 4100);
    assert!(!paused.face.playing && paused.face.time() == "-2:19");
    let elapsed = Settings {
        elapsed: true,
        ..Default::default()
    };
    assert!(player.snapshot(4800, elapsed).face.time() == "1:36");
    z.zone.input = "BD".into();
    avr.record(z.clone(), 4900, 5000, true);
    assert!(
        room(&avr, &player, 5010).status == "Receiver only"
            && room(&avr, &player, 5010).face.progress.is_none()
    );
    z.zone.input = "HEOS".into();
    avr.record(z.clone(), 5500, 5600, true);
    assert!(room(&avr, &player, 5700).status == "Waiting for HEOS");
    let station = read(&mut player, 8100);
    assert!(station.face.detail == "Community Radio" && station.face.time().is_empty());
    assert!(station.face.progress.is_none() && station.rows[2].1 == "--");
    assert!(room(&avr, &player, 8110).note == "Community Radio");
    rig.capture(&station, "heos-station");
    assert!(
        read(&mut player, 12100).status == "Stopped"
            && player
                .snapshot(12100, Settings::default())
                .face
                .detail
                .is_empty()
    );
    assert!(read(&mut player, 16100).status == "HEOS unavailable");
    player.feed(
        b"{\"playback\":{\"state\":\"PLAYING\",\"position_ms\":62000},\"read_ms\":500}\n",
        17000,
    );
    assert!(player.snapshot(17001, Settings::default()).face.notice == "1:02");
    assert!(player.snapshot(22500, Settings::default()).status == "Reading expired");
    player.finish();
    assert!(player.snapshot(22600, Settings::default()).status == "Reader stopped");
}
pub fn disc(rig: &mut Rig<'_>) {
    let mut player = PlayerView::new(PlayerKind::Disc, 0);
    let mut z = reading("BD", "Direct", -45.);
    let mut avr = receiver(&z, "DTS-HD MA", "2160p");
    let room = |a: &Poll, p: &PlayerView, t| room_dashboard(a, p, "BD", t, Settings::default());
    let playing = read(&mut player, 100);
    assert!(
        playing.face.read_only() && playing.face.observer == "DISC DEMO" && playing.face.playing
    );
    assert!(playing.face.percentage() == Some(40) && playing.face.time() == "-66:00");
    assert!(playing.rows[1].1 == "44:00" && playing.rows[2].1 == "110:00");
    assert!(player.snapshot(3100, Settings::default()).face.time() == "-66:00"); // No reported speed.
    let elapsed = Settings {
        elapsed: true,
        ..Default::default()
    };
    assert!(player.snapshot(3100, elapsed).face.time() == "44:00");
    rig.capture(&playing, "disc-playing");
    assert!(rig.key(CX, CY) == Key::None);
    let combined = room(&avr, &player, 100);
    assert!(combined.status == "Disc  /  Playing" && combined.face.volume == "-45.0");
    assert!(
        combined.face.detail == "Signal  DTS-HD MA  48 kHz"
            && combined.face.media_format.is_empty()
    );
    assert!(combined.extra_rows[1].1 == "44:00" && combined.face.time() == "-66:00");
    let paused = read(&mut player, 4100);
    assert!(!paused.face.playing && paused.face.time() == "-65:56");
    z.zone.input = "MPLAY".into();
    avr.record(z.clone(), 4200, 4250, true);
    assert!(
        room(&avr, &player, 4300).face.progress.is_none()
            && room(&avr, &player, 4300).status == "Receiver only"
    );
    z.zone.input = "BD".into();
    avr.record(z.clone(), 7200, 7250, true);
    assert!(room(&avr, &player, 7300).status == "Waiting for Disc");
    let limited = read(&mut player, 8100);
    assert!(
        limited.face.notice == "45:50"
            && limited.face.progress.is_none()
            && limited.face.time().is_empty()
    );
    assert!(limited.rows[2].1 == "--" && limited.rows[3].1 == "--");
    assert!(
        room(&avr, &player, 8100).face.audio == "Playing  /  45:50"
            && room(&avr, &player, 8100).face.time().is_empty()
    );
    rig.capture(&limited, "disc-elapsed");
    let stopped = read(&mut player, 12100);
    assert!(
        stopped.status == "Stopped" && stopped.face.notice.is_empty() && stopped.rows[1].1 == "--"
    );
    assert!(read(&mut player, 16100).status == "Standby");
    assert!(!read(&mut player, 20100).connected);

    // A reply covering a route change must wait for the next observation.
    avr.record(z.clone(), 23000, 23500, true);
    let first = read(&mut player, 24100);
    assert!(first.face.observer == "DISC DIRECT" && first.face.percentage() == Some(0));
    assert!(room(&avr, &player, 24100).status == "Waiting for Disc");
    assert!(
        read(&mut player, 26100).face.percentage() == Some(1)
            && room(&avr, &player, 26100).status == "Disc  /  Paused"
    );
    let lost = read(&mut player, 28100);
    assert!(lost.face.warning && lost.status == "Disc unavailable" && lost.rows[1].1 == "--");
    assert!(
        room(&avr, &player, 28100).face.volume == "-45.0"
            && room(&avr, &player, 28100).face.progress.is_none()
    );
    player.feed(
        b"{\"read_ms\":6001,\"playback\":{\"state\":\"PLAYING\"}}\n",
        30000,
    );
    assert!(player.snapshot(30000, Settings::default()).status == "Reading expired");
}
pub fn cast(rig: &mut Rig<'_>) {
    let mut player = PlayerView::default();
    assert!(!player.snapshot(0, Settings::default()).connected);
    let film = read(&mut player, 0);
    assert!(film.face.read_only() && film.face.observer == "CAST DEMO" && film.status == "Playing");
    assert!(film.face.percentage() == Some(42) && film.face.time() == "-1:32");
    assert!(film.face.audio == "video/mp4" && film.face.video == "avc1, mp4a");
    assert!(film.rows[3].1 == "40%" && film.face.volume == "--");
    assert!(player.snapshot(2000, Settings::default()).face.time() == "-1:30");
    let minimal = Settings {
        elapsed: true,
        show_video: false,
        ..Default::default()
    };
    let lean = player.snapshot(2000, minimal);
    assert!(lean.face.time() == "1:10" && lean.face.detail == film.face.detail);
    assert!(
        lean.face.audio.is_empty()
            && lean.face.video.is_empty()
            && lean.extra_rows[2].1 == "avc1, mp4a"
    );
    rig.capture(&film, "cast-playing");
    assert!(rig.key(CX, CY) == Key::None && rig.key(CX, CY + 177) == Key::None);
    let paused = read(&mut player, 4000);
    assert!(
        paused.status == "Paused"
            && paused.face.time() == player.snapshot(7100, Settings::default()).face.time()
    );
    rig.capture(&paused, "cast-paused");
    let seek = read(&mut player, 8000);
    assert!(
        seek.face.percentage() == Some(64)
            && player.snapshot(10000, Settings::default()).face.time() == "-0:54"
    );
    let live = read(&mut player, 12000);
    assert!(
        live.face.notice == "Live" && live.face.progress.is_none() && live.face.time().is_empty()
    );
    assert!(live.face.detail == "Harbor camera" && live.face.video.is_empty());
    rig.capture(&live, "cast-live");
    let idle = read(&mut player, 16000);
    assert!(idle.connected && idle.status == "No media report" && idle.face.detail.is_empty());
    assert!(idle.rows[1].1 == "No" && idle.rows[2].1 == "No");
    let lost = read(&mut player, 20000);
    assert!(!lost.connected && lost.face.warning && lost.rows[3].1 == "--");
    rig.capture(&lost, "cast-lost");
    for t in [24000, 26000, 28000] {
        assert!(!read(&mut player, t).connected);
    }

    // The split line becomes visible on completion but ages from its first byte.
    player.feed(b"{\"playback\":{\"state\":\"BUFFERING\",", 30000);
    assert!(!player.snapshot(31000, Settings::default()).connected);
    player.feed(
        b"\"position_ms\":6000,\"duration_ms\":12000,\"rate\":1}}\n",
        32000,
    );
    assert!(
        player
            .snapshot(35999, Settings::default())
            .face
            .percentage()
            == Some(50)
    );
    let stale = player.snapshot(36000, Settings::default());
    assert!(!stale.connected && stale.face.progress.is_none() && stale.status == "Reading expired");
    player.feed(
        b"{\"unavailable\":true}\n{\"cast_app_id\":\"new\",\"muted\":true,\"volume_level\":0.2}\n",
        39000,
    );
    assert!(
        player.snapshot(39000, Settings::default()).rows[3].1 == "20%"
            && player.snapshot(39000, Settings::default()).extra_rows[3].1 == "Yes"
    );
    assert!(
        player.snapshot(39000, Settings::default()).connected
            && player.snapshot(39000, Settings::default()).rows[0].1 == "new"
    );
    player.feed(b"{\"playback\":{\"state\":\"PLAYING\",\"content_type\":\"audio/aac\",\"codecs\":\"mp4a\"}}\n",
              39001);
    assert!(player.snapshot(39001, minimal).face.audio == "audio/aac");
    let quiet = Settings {
        show_audio: false,
        ..Default::default()
    };
    assert!(
        player.snapshot(39001, quiet).face.video.is_empty()
            && player.snapshot(39001, quiet).face.audio.is_empty()
    );
    player.finish();
    assert!(
        !player.snapshot(39001, Settings::default()).connected
            && player.snapshot(39001, Settings::default()).status == "Reader stopped"
    );
}

pub fn split() {
    let mut disc = PlayerView::new(PlayerKind::Disc, 0);
    let mut avr = Poll::default();
    let bd = reading("BD", "Direct", -45.);
    let start = "{\"read_ms\":10,";
    let end = "\"playback\":{\"state\":\"PAUSED\",\"position_ms\":7500,\"duration_ms\":10000}}\n";
    let room = |a: &Poll, p: &PlayerView, t| room_dashboard(a, p, "BD", t, Settings::default());
    disc.feed(start.as_bytes(), 100);
    avr.record(bd.clone(), 190, 200, false);
    disc.feed(end.as_bytes(), 300);
    let sample = room(&avr, &disc, 300);
    assert!(sample.status == "Waiting for Disc" && sample.face.progress.is_none());
    avr.record(bd.clone(), 6990, 7000, false);
    let mut delayed = PlayerView::new(PlayerKind::Disc, 0);
    delayed.feed(start.as_bytes(), 100);
    delayed.feed(end.as_bytes(), 7100);
    let sample = room(&avr, &delayed, 7100);
    assert!(sample.status == "Reading expired" && sample.face.progress.is_none());
    delayed.feed(format!("{{\"read_ms\":null,{end}").as_bytes(), 7200);
    let sample = room(&avr, &delayed, 7200);
    assert!(sample.status == "Disc unavailable" && sample.face.progress.is_none());
    delayed.feed(start.as_bytes(), 7300);
    avr.record(bd, 13190, 13200, false);
    delayed.feed(format!("{end}{start}{end}").as_bytes(), 13300);
    assert_eq!(room(&avr, &delayed, 13300).face.percentage(), Some(75));
}
