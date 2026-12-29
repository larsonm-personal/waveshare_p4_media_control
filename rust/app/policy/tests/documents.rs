use puck_policy::documents::{Failure, Section, Writer, read};

fn exercise(part: Section, text: &str, space: usize) -> (Result<(), Failure>, Vec<u8>) {
    let mut bytes = vec![0; text.len()];
    let mut slots = vec![[0; 4]; text.len()];
    let value = read(text.as_bytes(), true, &mut bytes, &mut slots).unwrap();
    let mut out = vec![0; space];
    let mut job = Writer::new(&mut out);
    let result = job.check(part, value);
    (result, job.written().into())
}
#[test]
fn aliases_and_editor_share_the_same_check() {
    let good = r#"{"properties":{"source":{"set":{"device":"denon","action":"input"},"read":{"device":"denon","field":"main_zone.input"}}},"scenes":[{"ensure":{"source":"BD","tv.input":"HDMI1"}}]}"#;
    for part in [Section::Fields, Section::Properties] {
        let (ok, out) = exercise(part, good, 256);
        assert_eq!(ok, Ok(()));
        let result = String::from_utf8(out).unwrap();
        assert!(result.contains(if part == Section::Fields {
            r#""source":"input""#
        } else {
            r#""input":"source""#
        }));
        assert_eq!(exercise(part, good, 4).0, Err(Failure::Capacity));
        let bad = good.replace("main_zone.input", "signal.compression");
        let (err, why) = exercise(part, &bad, 256);
        assert_eq!(err, Err(Failure::Shape));
        assert!(String::from_utf8(why).unwrap().contains("readback"));
    }
}
#[test]
fn clauses_do_not_grant_authority() {
    let mut doc=r#"{"scenes":[{"receiver":"on","rules":[{"when":"after_route","if":{"device":"denon","field":"signal.codec","equals":"PCM"},"then":[{"ensure":"receiver.compression","value":"Off"}],"else":[],"unknown":"skip"}]}]}"#.to_string();
    assert_eq!(exercise(Section::Properties, &doc, 256).0, Ok(()));
    for (needle, change) in [
        ("signal.codec", "signal.sample_rate"),
        ("after_route", "now"),
        ("receiver.compression", "receiver.input"),
        ("skip", "guess"),
        ("PCM", " PCM"),
    ] {
        assert!(
            exercise(Section::Properties, &doc.replace(needle, change), 256)
                .0
                .is_err()
        );
    }
    doc = doc.replace("\"skip\"", "\"fail\"");
    let (ok, edits) = exercise(Section::Properties, &doc, 256);
    assert_eq!(ok, Ok(()));
    assert!(String::from_utf8(edits).unwrap().contains("\"skip\":false"));
}
#[test]
fn resolve_with_guards_and_tiny_output() {
    let doc = r#"{"version":4,"switches":{"plug":{"via":"home_assistant","label":"Plug"}},"subscenes":{"start":{"label":"Start","set":{"plug":"on"},"receiver_on_ms":5000},"mute":{"label":"Mute","set":{"plug":"off"}}},"receiver_guard":{"before_power_change":"mute","off_lead_ms":1500},"all_off":{"before":["mute"]},"scenes":[{"id":"music","label":"Music","receiver":"on","after_route":["start","start"]}]}"#;
    let (success, out) = exercise(Section::Switches, doc, 1024);
    assert_eq!(success, Ok(()));
    let (small, left) = exercise(Section::Switches, doc, out.len() - 1);
    assert_eq!(small, Err(Failure::Capacity));
    assert!(left.is_empty());
    let single = doc.replace("\"start\",\"start\"", "\"start\"");
    assert_eq!(exercise(Section::Switches, &single, out.len()).1, out);
    for (field, change, needle) in [
        ("5000", "60001", "60000 ms"),
        ("after_route", "before", "requires after_route"),
        ("[\"mute\"]", "[]", "Missing required off"),
        (
            "\"start\",\"start\"",
            "\"start\",\"mute\"",
            "Conflicting states",
        ),
        ("\"id\":\"music\"", "\"id\":\"off\"", "reserved"),
    ] {
        let (error, why) = exercise(Section::Switches, &doc.replace(field, change), 1024);
        assert_eq!(error, Err(Failure::Shape));
        assert!(String::from_utf8(why).unwrap().contains(needle));
    }
}
#[test]
fn keys_are_positions_not_labels() {
    let doc = r#"[{"key":"space","mods":["ctrl","shift"],"bind":"play"},{"key":"SPACE","mods":["Shift","Ctrl"],"bind":"pause"}]"#;
    let (err, why) = exercise(Section::Shortcuts, doc, 256);
    assert!(err.is_err());
    assert_eq!(
        String::from_utf8(why).unwrap(),
        "Duplicate shortcut at pages.shortcuts[0] and pages.shortcuts[1]"
    );
    assert_eq!(
        exercise(Section::Shortcuts, &doc.replace("Ctrl", "alt"), 256).0,
        Ok(())
    );
}

#[test]
fn dial_text_and_timer_boundaries() {
    let doc = r#"{"settings":{"screen_seconds":[1,3600],"sleep_minutes":[1,1440],"list":{"title":"","exit_label":"Back"}},"home":{"captions":{"pause":"0123456789012345678901234567"},"readouts":{"volume":[225,0,16],"time":false}},"handsets":{"roles":{"shield":{"label":"Player","icon":"play"}}}}"#;
    assert_eq!(exercise(Section::Content, doc, 128).0, Ok(()));
    for (needle, change, at) in [
        ("[1,3600]", "[1,3601]", "screen_seconds[1]"),
        ("[1,3600]", "[1,1]", "screen_seconds[1]"),
        ("[1,1440]", "[0]", "sleep_minutes[0]"),
        ("[1,1440]", "[]", "sleep_minutes"),
        ("[1,1440]", "[1.0]", "sleep_minutes[0]"),
        ("225,0,16", "226,0,16", "readouts.volume"),
        ("225,0,16", "0,-233,16", "readouts.volume"),
        ("false", "true", "readouts.time"),
        ("4567\"", "45678\"", "captions.pause"),
        ("Back", "   ", "list.exit_label"),
        ("Back", r"Bad\n", "list.exit_label"),
        ("shield", "other", "handsets.roles.other"),
        ("play", "skip", "shield.icon"),
        ("pause", "volume", "home.captions"),
    ] {
        let (status, error) = exercise(Section::Content, &doc.replace(needle, change), 128);
        assert_eq!(status, Err(Failure::Shape), "{change}");
        let error = String::from_utf8(error).unwrap();
        assert!(error.contains(at), "{at} missing in {error}");
    }
}

#[test]
fn handset_overlay_checks_the_original_order_before_hiding() {
    use puck_policy::{
        bindings::{TAGS, tag_bit},
        documents::profile::{Catalog, HIDDEN, OVERRIDDEN},
    };
    struct Source;
    impl Catalog for Source {
        fn role(&self) -> &str {
            "tv"
        }
        fn family(&self) -> &str {
            "tv"
        }
        fn id(&self) -> &str {
            "test"
        }
        fn revision(&self) -> u32 {
            3
        }
        fn count(&self) -> usize {
            2
        }
        fn button(&self, i: usize) -> Option<(&str, u32)> {
            [
                ("voice", tag_bit("voice") | tag_bit("app_shortcut")),
                ("blue", tag_bit("color_key")),
            ]
            .get(i)
            .copied()
        }
    }
    let run = |input: &str, space: usize| {
        let mut bytes = vec![0; input.len()];
        let mut index = vec![[0; 4]; input.len()];
        let doc = read(input.as_bytes(), false, &mut bytes, &mut index).unwrap();
        let mut out = vec![0; space];
        let mut w = Writer::new(&mut out);
        (w.profile(doc, Some(&Source)), w.written().to_vec())
    };
    let base = r#"{"tv":{"profile":"test","revision":3,"overrides":{"voice":{"action":{"action":"remote.key","key":"up"}}}}}"#;
    assert_eq!(run(base, 128), (Ok(()), vec![HIDDEN | OVERRIDDEN, 0]));
    assert_eq!(run(base, 1), (Err(Failure::Capacity), vec![]));
    let add = |s: &str| base.replace("\"revision\"", &format!("{s},\"revision\""));
    assert_eq!(
        run(&add(r#""hide_tags":[]"#), 2),
        (Ok(()), vec![OVERRIDDEN, 0])
    );
    for tag in TAGS {
        let mut flags = vec![OVERRIDDEN, 0];
        if matches!(*tag, "voice" | "app_shortcut") {
            flags[0] |= HIDDEN
        }
        if *tag == "color_key" {
            flags[1] |= HIDDEN
        }
        assert_eq!(
            run(&add(&format!(r#""hide_tags":["{tag}"]"#)), 2),
            (Ok(()), flags)
        );
    }
    for bad in [
        add(r#""ir":{"commands":{}}"#),
        add(r#""mode":"ir_only""#),
        add(r#""hide_tags":["voice","color_key"]"#),
        add(r#""hide_tags":["preset","preset"]"#),
        add(r#""hide_tags":["unknown"]"#),
        add(r#""show_apps":true"#),
        base.replace('3', "4"),
        base.replace("voice", "unknown"),
        base.replace("up", "setup"),
        base.replace("remote.key", "unchecked"),
        base.replace("test", "../test"),
    ] {
        assert_eq!(run(&bad, 256).0, Err(Failure::Shape), "{bad}");
    }
}

#[test]
fn goals_in_dial_order_require_an_unprotected_reference() {
    let doc = r#"{"initial":"tv","scenes":[{"id":"cd","receiver":"on","tv":"leave","playback":"none","audio":{"compression":"Low","mode":"Stereo"}},{"id":"tv","receiver":"off","tv":"on","playback":"shield"}],"outlets":[["plug",false]],"buttons":[["pages.home.right","switch","plug"]]}"#;
    let (ok, bytes) = exercise(Section::Scenes, doc, 40);
    assert_eq!(ok, Ok(()));
    let words: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&t| u32::from_ne_bytes(t))
        .collect();
    assert_eq!(words, [2, 0, 0, 5, 0, 1, 2, 2, 0, 1]);
    assert_eq!(exercise(Section::Scenes, doc, 39).0, Err(Failure::Capacity));
    for (before, after, why) in [
        ("false", "true", "protected switch"),
        ("switch", "light", "lighting scene"),
        (
            "\"initial\":\"tv\"",
            "\"initial\":\"unknown\"",
            "Unknown scene ID",
        ),
        (
            "\"receiver\":\"on\"",
            "\"receiver\":\"leave\"",
            "must be on",
        ),
        ("\"mode\"", "\"unknown\"", "Unknown setting"),
        ("\"none\"", "\"invalid\"", "playback"),
    ] {
        let (status, error) = exercise(Section::Scenes, &doc.replace(before, after), 256);
        assert_eq!(status, Err(Failure::Shape));
        assert!(String::from_utf8(error).unwrap().contains(why));
    }
}
