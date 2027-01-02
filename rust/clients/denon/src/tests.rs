use super::{sample::*, *};

const OFF: &str = r#"<rx><cmd><zone1>OFF</zone1><zone2>ON</zone2></cmd><cmd><zone1><source>NET</source></zone1><zone2><source>BD</source></zone2></cmd><cmd><zone1><volume>-35.0</volume><dispvalue>45.0</dispvalue></zone1><zone2><volume>-40</volume></zone2></cmd><cmd><zone1>off</zone1><zone2>on</zone2></cmd><cmd><surround>Stereo     </surround></cmd></rx>"#;
const ACTIVE: &str = r#"<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source> SAT&amp;CBL </source></zone1></cmd><cmd><zone1><volume>-32.5</volume></zone1></cmd><cmd><zone1>on</zone1></cmd><cmd/></rx>"#;
const SETTINGS: &str = r#"<rx><cmd><name>GetSurroundParameter</name><list><param name="dyncomp" control="1">4</param><param name="loudness" control="0">0</param></list></cmd><cmd><name>GetAudyssey</name><list><param name="dynamicvol">0</param><param name="dynamiceq">1</param></list></cmd></rx>"#;
const SIG: &str = r#"<rx><cmd><name>GetVideoInfo</name><list><param name="hdmisigin">2160p</param><param name="hdmisigout">--- </param></list></cmd><cmd><name>GetAudioInfo</name><list><param name="signal"> PCM   </param><param name="fs" control="0">48 kHz</param></list></cmd></rx>"#;
const SURROUND: &str = r#"<rx>
            <cmd><name>GetInputSignal</name><list>
                <param name="inputsigb1" control="2">LFE</param>
                <param name="inputsigb2" control="2">FL</param>
                <param name="inputsigc2" control="2">C</param>
                <param name="inputsigd2" control="2">FR</param>
                <param name="inputsigb3" control="2">SL</param>
                <param name="inputsigd3" control="2">SR</param>
                <param name="inputsigb4" control="0">SBL</param>
                <param name="inputsigc4" control="1">SB</param>
            </list></cmd>
            <cmd><name>GetVideoInfo</name><list>
                <param name="hdmisigin">4K24:Dolby Vision</param>
                <param name="hdmisigout">1080p SDR</param>
            </list></cmd></rx>"#;
const UNKNOWN: &str = r#"<rx>
            <cmd><name>GetActiveSpeaker</name><list><param name="activespb2" control="2">FL</param></list></cmd>
            <cmd><name>GetInputSignal</name><list><param name="inputsigb2" control="1">FL</param></list></cmd>
            <cmd><name>GetVideoInfo</name><list>
                <param name="hdmisigin">4K60</param><param name="hdmisigout" control="0">HDR10+</param>
            </list></cmd></rx>"#;

#[test]
fn sources_and_optional_hdmi_mapping() {
    let mut list = inputs(SOURCES, LABELS).unwrap();
    assert!(correct_inputs(&list) && list[0].hdmi_port.is_none());
    assign(&mut list, NAMES, ASSIGNMENTS).unwrap();
    assert!(correct_inputs(&list));
    assert_eq!(
        list.iter().map(|v| v.hdmi_port).collect::<Vec<_>>(),
        [Some(2), Some(4), Some(0)]
    );
    let valid = std::str::from_utf8(ASSIGNMENTS).unwrap();
    for broken in [
        valid.replacen(">6</HDMI>", ">9</HDMI>", 1),
        valid.replacen("</List>", r#"<Item index="6">3</Item></List>"#, 1),
    ] {
        assign(&mut list, NAMES, broken.as_bytes()).unwrap();
        assert!(list[0].hdmi_port.is_none() && list[1].hdmi_port == Some(4));
    }
    assign(&mut list, b"<SourceRename/>", ASSIGNMENTS).unwrap();
    assert!(correct_inputs(&list) && list.iter().all(|v| v.hdmi_port.is_none()));
    assert!(inputs(MODEL, LABELS).is_none() && inputs(SOURCES, b"<rx>").is_none());
}

#[test]
fn guard_uses_complete_control_state() {
    let z = zone(DISC).unwrap();
    assert!(is_disc(&Reading {
        zone: z.clone(),
        signal: signal(INFO)
    }));
    assert!(!z.same_source(&zone(PLAYER).unwrap()));
    assert_eq!(model(MODEL).unwrap(), "AVR-X3900H");
    let standby = zone(STANDBY).unwrap();
    assert!(!standby.view().can_read_signal() && !standby.same_control_state(&standby));
    assert!(z.same_control_state(&z));
    for current in [
        Zone {
            db: Some(-47.0),
            ..z.clone()
        },
        Zone {
            muted: Some(true),
            ..z.clone()
        },
        Zone {
            input: "MPLAY".into(),
            ..z.clone()
        },
        Zone {
            mode: "Direct".into(),
            ..z.clone()
        },
    ] {
        assert!(!z.same_control_state(&current));
    }
    for bad in [
        Zone {
            db: None,
            ..z.clone()
        },
        Zone {
            muted: None,
            ..z.clone()
        },
    ] {
        assert!(!bad.same_control_state(&bad));
    }
}

#[test]
fn main_zone_only_and_entities() {
    assert_eq!(
        zone(OFF.as_bytes()).unwrap(),
        Zone {
            power: Power::Standby,
            input: "NET".into(),
            db: Some(-35.0),
            muted: Some(false),
            mode: "Stereo".into()
        }
    );
    let active = zone(ACTIVE.as_bytes()).unwrap();
    assert_eq!(
        active,
        Zone {
            power: Power::On,
            input: "SAT&CBL".into(),
            db: Some(-32.5),
            muted: Some(true),
            mode: String::new()
        }
    );
    assert!(!active.same_source(&Zone {
        mode: "Stereo".into(),
        ..active.clone()
    }));
    assert!(zone(&(OFF.to_owned() + OFF).into_bytes()).is_none());
    for bad in [
        "",
        "<html>oops</html>",
        &OFF[..OFF.len() - 6],
        "<rx><cmd><zone1>ON</zone1></cmd></rx>",
        "<rx><cmd><zone2>ON</zone2></cmd><cmd/><cmd/><cmd/><cmd/></rx>",
        "<rx><cmd><zone1>?</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>",
        "<rx><cmd><zone1>OFF</zone1><zone1>ON</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>",
    ] {
        assert!(zone(bad.as_bytes()).is_none(), "{bad}");
    }
    for bad in ["nan", "0dB", "--", "-90.5", "99", "-1.7", "1e0", ""] {
        assert!(
            zone(OFF.replace("-35.0", bad).as_bytes())
                .unwrap()
                .db
                .is_none()
        );
    }
    let bare = zone(b"<rx><cmd><zone1>ON</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>").unwrap();
    assert!(
        bare.db.is_none()
            && bare.muted.is_none()
            && bare.input.is_empty()
            && !bare.view().can_read_signal()
    );
    assert_eq!(
        model(b"<Device_Info><ModelName> AVR-X3900H </ModelName></Device_Info>").unwrap(),
        "AVR-X3900H"
    );
    for bad in [
        b"<html><ModelName>AVR-X3900H</ModelName></html>".as_slice(),
        b"<Device_Info><ModelName>AVR-X3900H<!-- -->B</ModelName></Device_Info>",
        b"<!DOCTYPE Device_Info><Device_Info/>",
        b"X\0",
        &vec![0; MAX_REPLY + 1],
    ] {
        assert!(model(bad).is_none());
    }
}

#[test]
fn compare_only_a_single_complete_interface_field() {
    let sample = |text: &str| {
        interface(format!("<Device_Info><MacAddress>{text}</MacAddress></Device_Info>").as_bytes())
    };
    let original = sample("02AABBCCDD01").unwrap();
    assert!(sample(" 02aabbccdd01 ").unwrap() == original);
    assert!(sample("02AABBCCDD02").unwrap() != original);
    assert!(interface(MODEL).is_none());
    for bad in [
        "",
        "000000000000",
        "FFFFFFFFFFFF",
        "01AABBCCDD01",
        "02AABBCCDD0G",
        "02AABBCCDD0",
        "02AABBCCDD010",
        "+2AABBCCDD01",
        "02AABBCCDD01<!-- -->F",
        "<value>02AABBCCDD01</value>",
        "02AABBCCDD01</MacAddress><MacAddress>02AABBCCDD01",
    ] {
        assert!(sample(bad).is_none());
    }
}

#[test]
fn diagnostics_only_use_active_channels() {
    let sig = signal(SIG.as_bytes()).unwrap();
    assert_eq!(
        sig,
        Signal {
            codec: "PCM".into(),
            hdmi_in: "2160p".into(),
            ..Default::default()
        }
    );
    let surround = signal(SURROUND.as_bytes()).unwrap();
    assert_eq!(surround.channels, ["LFE", "FL", "C", "FR", "SL", "SR"]);
    assert!(surround.codec.is_empty());
    assert_eq!(
        (surround.hdmi_in.as_str(), surround.hdr_in.as_str()),
        ("4K24", "Dolby Vision")
    );
    assert_eq!(
        (surround.hdmi_out.as_str(), surround.hdr_out.as_str()),
        ("1080p", "SDR")
    );
    let u = signal(UNKNOWN.as_bytes()).unwrap();
    assert!(u.channels.is_empty() && u.hdr_in.is_empty() && u.hdr_out.is_empty());
    assert!(signal(b"<rx><cmd/></rx>").is_none());
}

#[test]
fn repeated_parameters_leave_independent_diagnostics_intact() {
    let info = std::str::from_utf8(INFO).unwrap();
    let conflict = info
        .replace(">PCM<", r#">PCM</param><param name="signal">DTS<"#)
        .replace(
            ">2160p HDR10<",
            r#">2160p HDR10</param><param name="hdmisigin">720p SDR<"#,
        )
        .replace(
            r#"name="dyncomp">2"#,
            r#"name="dyncomp">2</param><param name="dyncomp">4"#,
        );
    let s = signal(conflict.as_bytes()).unwrap();
    assert!(s.codec.is_empty());
    assert_eq!(s.sample_rate, "48 kHz");
    assert!(s.hdmi_in.is_empty() && s.hdr_in.is_empty());
    assert_eq!(s.hdmi_out, "1080p");
    assert_eq!(s.compression, None);
    assert_eq!(s.dynamic_eq, Some(true));
    assert_eq!(s.channels, ["FL", "FR"]);
}

#[test]
fn repeated_command_does_not_choose_an_audio_format_by_order() {
    let pcm =
        r#"<cmd><name>GetAudioInfo</name><list><param name="signal">PCM</param></list></cmd>"#;
    let dts =
        r#"<cmd><name>GetAudioInfo</name><list><param name="signal">DTS</param></list></cmd>"#;
    for pair in [format!("{pcm}{dts}"), format!("{dts}{pcm}")] {
        let reply = SURROUND.replace("</rx>", &format!("{pair}</rx>"));
        let s = signal(reply.as_bytes()).unwrap();
        assert!(s.codec.is_empty());
        assert_eq!(s.hdr_in, "Dolby Vision");
        assert_eq!(s.channels.len(), 6);
    }
}

#[test]
fn conflicting_channel_positions_cannot_establish_a_layout() {
    for extra in [r#"control="2">C"#, r#"control="0">FL"#] {
        let reply = SURROUND.replace(
            ">FL<",
            &format!(r#">FL</param><param name="inputsigb2" {extra}<"#),
        );
        let s = signal(reply.as_bytes()).unwrap();
        assert!(s.channels.is_empty());
        assert_eq!(s.hdmi_out, "1080p");
    }
}

#[test]
fn only_confirm_supported_settings() {
    let s = signal(SETTINGS.as_bytes()).unwrap();
    assert_eq!(s.compression, Some(Compression::Automatic));
    assert_eq!(
        (s.loudness, s.dynamic_volume, s.dynamic_eq),
        (None, Some(DynamicVolume::Off), Some(true))
    );
    let mut r = Reading {
        zone: Zone {
            mode: "Dolby Atmos".into(),
            ..zone(PLAYER).unwrap()
        },
        signal: Some(Signal {
            codec: "DOLBY D+".into(),
            ..s
        }),
    };
    let auto = Command::Compression(Compression::Automatic);
    let medium = Command::Compression(Compression::Medium);
    assert!(r.compression_block(Some(Compression::Medium)).is_some());
    r.signal.as_mut().unwrap().loudness = Some(true);
    assert!(r.compression_block(Some(Compression::Automatic)).is_none());
    assert_eq!(
        (r.matches(auto), r.matches(medium)),
        (Some(true), Some(false))
    );
    r.signal.as_mut().unwrap().codec = "PCM".into();
    assert_eq!((r.matches(auto), r.matches(medium)), (None, None));
    assert_eq!(
        r.matches(Command::DynamicVolume(DynamicVolume::Light)),
        Some(false)
    );
    let s = r.signal.as_mut().unwrap();
    s.codec = "DTS:X".into();
    s.loudness = None;
    assert_eq!(r.matches(auto), None);
    assert_eq!(
        r.matches(Command::Compression(Compression::High)),
        Some(false)
    );
    r.signal.as_mut().unwrap().compression = None;
    assert!(r.compression_block(Some(Compression::Off)).is_some());
}
