use avr_control::*;

#[test]
fn every_half_decibel_round_trips_as_decimal() {
    for i in -160..=36 {
        let mut bytes = [0; 48];
        let value = f64::from(i) * 0.5;
        let path = Command::SetVolume(value).path(&mut bytes).unwrap();
        let number = path
            .strip_prefix("/goform/formiPhoneAppVolume.xml?1+")
            .unwrap();
        assert_eq!(decibels(number), Some(value));
        assert_eq!(number, format!("{value:.1}"));
    }
    for value in [-80.5, 18.5, 0.01, 0.25, -0.25, f64::INFINITY, f64::NAN] {
        assert_eq!(Command::SetVolume(value).path(&mut [0; 48]), None);
    }
    let mut short = [0xff; 12];
    assert!(Command::SetVolume(-40.5).path(&mut short).is_none());
    assert_eq!(short, [0xff; 12]);
    for invalid in [
        "", ".", "1.25", "1.50", "1e0", "-.5", "5.", " 1", "18.5", "-80.5", "1\0",
    ] {
        assert_eq!(decibels(invalid), None);
    }
    assert_eq!(decibels("+00.5"), Some(0.5));
}

#[test]
fn names_and_aliases_do_not_accept_raw_paths() {
    for &input in Input::ALL {
        assert_eq!(Input::from_source(input.code()), Some(input));
        assert_eq!(Input::from_source(input.label()), Some(input));
    }
    assert_eq!(Input::from_source("game1"), Some(Input::Game));
    assert_eq!(Input::from_source("SAT&CBL"), Some(Input::CableSat));
    assert_eq!(
        Command::setting("input", "sat/cbl"),
        Some(Command::Input(Input::CableSat))
    );
    assert_eq!(
        Command::setting("mode", "PURE DIRECT"),
        Some(Command::SoundMode(SoundMode::PureDirect))
    );
    assert_eq!(Command::setting("mode", "PURE%20DIRECT"), None);
    assert_eq!(Command::setting("menu", "up"), None);
    assert_eq!(MenuKey::named("MNENT"), None);
    assert_eq!(MenuKey::named("select&PowerOn"), None);
    for &key in MenuKey::ALL {
        let cmd = Command::MenuKey(key);
        assert!(cmd.path(&mut [0; 48]).unwrap().ends_with(key.code()));
    }
}

#[test]
fn standby_partial_and_stale_signals_cannot_confirm_changes() {
    assert!(Zone::parse("on", "BD", "1", "OFF", "auto").is_none());
    let zone = Zone::parse("ON", "BD", "-31.5", "ON", "Auto").unwrap();
    let incomplete = Zone::parse("ON", "BD", "-31.5", "unknown", "Auto").unwrap();
    assert!(zone.same_signal_source(incomplete));
    assert!(!zone.same_control_state(incomplete));
    let mut r = Reading { zone, signal: None };
    let command = Command::Compression(Compression::Automatic);
    assert_eq!(r.matches(command), None);
    r.signal = Some(Signal {
        codec: "DTS-HD",
        compression: Some(Compression::Automatic),
        ..Signal::default()
    });
    assert_eq!(
        r.compression_block(Some(Compression::Automatic)),
        Some("No Auto")
    );
    assert_eq!(r.matches(command), None);
    assert_eq!(
        r.matches(Command::Compression(Compression::Low)),
        Some(false)
    );
    for (codec, reason) in [
        ("Dolby D+", "No LM"),
        ("2ch pcm", "PCM"),
        ("AAC", "Format"),
        ("---", "No data"),
    ] {
        r.signal.as_mut().unwrap().codec = codec;
        assert_eq!(r.compression_block(None), Some(reason));
    }
    r.signal.as_mut().unwrap().codec = "Dolby TrueHD";
    r.signal.as_mut().unwrap().loudness = Some(true);
    assert_eq!(r.matches(command), Some(true));
    r.zone.power = Power::Standby;
    assert_eq!(r.matches(command), None);
    assert_eq!(r.matches(Command::Power(Power::On)), Some(false));
}

#[test]
fn video_labels_are_explicit_and_port_numbers_are_distinct() {
    assert_eq!(split_range("2160p / HDR10+"), ("2160p", "HDR10+"));
    assert_eq!(split_range("Dolby Vision"), ("", "Dolby Vision"));
    assert_eq!(split_range("2160pHDR"), ("2160pHDR", ""));
    assert_eq!(hdmi_port("-"), Some(0));
    assert_eq!(hdmi_port("09"), Some(9));
    for invalid in ["0", "+1", "1a", "100", "HDMI1"] {
        assert_eq!(hdmi_port(invalid), None);
    }
    assert_eq!(parameter("4", 4), Some(4));
    assert_eq!(parameter("04", 4), None);
}
