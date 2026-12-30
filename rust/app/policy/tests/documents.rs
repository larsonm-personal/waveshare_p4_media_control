use puck_dial::model::Scene;
use puck_policy::{
    documents::{Failure, Goal, Section, Writer, read},
    scene::Power,
    switches::Resolved,
};

fn resolved(text: &str) -> Resolved {
    let mut bytes = vec![0; text.len()];
    let mut slots = vec![[0; 4]; text.len()];
    let value = read(text.as_bytes(), true, &mut bytes, &mut slots).unwrap();
    Writer::new(&mut []).switch_plan(value).unwrap()
}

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
    let good = r#"{
        "properties":{"source":{
            "set":{"device":"denon","action":"input"},
            "read":{"device":"denon","field":"main_zone.input"}
        }},
        "scenes":[{"ensure":{"source":"BD","tv.input":"HDMI1"}}]
    }"#;
    let mut bytes = vec![0; good.len()];
    let mut slots = vec![[0; 4]; good.len()];
    let value = read(good.as_bytes(), true, &mut bytes, &mut slots).unwrap();
    let mut writer = Writer::new(&mut []);
    let fields = writer.scene_fields(value).unwrap();
    assert!(fields.contains(&("source", "input")));
    assert!(fields.contains(&("tv.input", "tvInput")));
    let edits = writer.scene_properties(value).unwrap();
    assert_eq!(edits.scenes[0].input_key.as_deref(), Some("source"));
    assert_eq!(edits.scenes[0].tv_input, "HDMI1");
    assert!(writer.written().is_empty());

    for part in [Section::Fields, Section::Properties] {
        assert_eq!(exercise(part, good, 0), (Ok(()), Vec::new()));
        let bad = good.replace("main_zone.input", "signal.compression");
        let (err, why) = exercise(part, &bad, 256);
        assert_eq!(err, Err(Failure::Shape));
        assert!(String::from_utf8(why).unwrap().contains("readback"));
        assert_eq!(
            exercise(part, &bad, 4),
            (Err(Failure::Capacity), Vec::new())
        );
    }
}

#[test]
fn clauses_do_not_grant_authority() {
    let doc = r#"{"scenes":[{"receiver":"on","rules":[{
        "when":"after_route",
        "if":{"device":"denon","field":"signal.codec","equals":"PCM"},
        "then":[{"ensure":"receiver.compression","value":"Off"}],
        "else":[],
        "unknown":"skip"
    }]}]}"#;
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
    for (mode, skip) in [("fail", false), ("skip", true)] {
        let input = doc.replace("skip", mode);
        let mut bytes = vec![0; input.len()];
        let mut slots = vec![[0; 4]; input.len()];
        let value = read(input.as_bytes(), true, &mut bytes, &mut slots).unwrap();
        let edits = Writer::new(&mut []).scene_properties(value).unwrap();
        let rule = edits.scenes[0].rule.as_ref().unwrap();
        assert_eq!(rule.equals, "PCM");
        assert_eq!(rule.then_level.as_deref(), Some("Off"));
        assert!(rule.else_level.is_none());
        assert_eq!(rule.skip_unknown, skip);
    }
}

#[test]
fn an_oversized_property_list_fails_before_allocating_a_change_per_row() {
    let raw = r#"{"scenes":[{},{},{},{},{}]}"#;
    assert_eq!(
        exercise(Section::Properties, raw, 256),
        (
            Err(Failure::Shape),
            b"Expected one to four scenes.".to_vec()
        ),
    );
}

#[test]
fn resolve_with_guards_and_repeated_subscene() {
    let doc = r#"{"version":4,"switches":{"plug":{"via":"home_assistant","label":"Plug"}},"subscenes":{"start":{"label":"Start","set":{"plug":"on"},"receiver_on_ms":5000},"mute":{"label":"Mute","set":{"plug":"off"}}},"receiver_guard":{"before_power_change":"mute","off_lead_ms":1500},"all_off":{"before":["mute"]},"scenes":[{"id":"music","label":"Music","receiver":"on","after_route":["start","start"]}]}"#;
    let result = resolved(doc);
    assert!(result.plan.roles.switches[0].guarded);
    let [guard] = result.plan.before_power_change.as_slice() else {
        panic!("missing guard")
    };
    assert!(!guard.on && guard.required);
    assert_eq!(result.plan.off_lead_ms, 1500);
    let [start] = result.scenes[1].phases.after_route.as_slice() else {
        panic!("expected one target")
    };
    assert_eq!(start.slot, guard.slot);
    assert!(start.on);
    assert_eq!(start.receiver_on_ms, 5000);
    let single = doc.replace("\"start\",\"start\"", "\"start\"");
    assert_eq!(resolved(&single), result);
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
        bindings::TAGS,
        documents::profile::{
            ButtonEdit,
            packed::{Format, unpack},
        },
    };
    let source = format!(
        r#"{{
        "version":1,"device":"tv","id":"test","revision":3,"name":"Test",
        "image":{{"file":"face.svg","sha256":"{}","source":"sample","width":16,"height":8}},
        "buttons":[
            {{"id":"voice","label":"Voice","tags":["voice","app_shortcut"],
              "unavailable":"Test","polygon":[[0,0],[4,0],[3,4]]}},
            {{"id":"blue","label":"Blue","tags":["color_key"],
              "unavailable":"Test","polygon":[[8,0],[12,0],[11,4]]}}
        ]
    }}"#,
        "0".repeat(64)
    );
    let map = unpack(
        Format::Source,
        &mut Writer::new(&mut [0; 512]),
        source.as_bytes(),
    )
    .unwrap();
    let run = |input: &str, space: usize| {
        let mut bytes = vec![0; input.len()];
        let mut index = vec![[0; 4]; input.len()];
        let doc = read(input.as_bytes(), false, &mut bytes, &mut index).unwrap();
        let mut out = vec![0; space];
        let mut w = Writer::new(&mut out);
        w.profile(doc, Some(&map))
    };
    let base = r#"{"tv":{"profile":"test","revision":3,"overrides":{"voice":{"action":{"action":"remote.key","key":"up"}}}}}"#;
    let edits = |voice, blue| {
        vec![
            ButtonEdit {
                hidden: voice,
                overridden: true,
            },
            ButtonEdit {
                hidden: blue,
                overridden: false,
            },
        ]
    };
    assert_eq!(run(base, 0), Ok(edits(true, false)));
    let add = |s: &str| base.replace("\"revision\"", &format!("{s},\"revision\""));
    assert_eq!(run(&add(r#""hide_tags":[]"#), 0), Ok(edits(false, false)));
    for tag in TAGS {
        let voice = matches!(*tag, "voice" | "app_shortcut");
        let blue = *tag == "color_key";
        assert_eq!(
            run(&add(&format!(r#""hide_tags":["{tag}"]"#)), 0),
            Ok(edits(voice, blue))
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
        assert_eq!(run(&bad, 256), Err(Failure::Shape), "{bad}");
    }
}

#[test]
fn ordered_scene_targets_keep_their_own_initial_selection() {
    let doc = r#"{"initial":"tv","scenes":[{"id":"cd","receiver":"on","tv":"leave","playback":"none","audio":{"compression":"Low","mode":"Stereo"}},{"id":"tv","receiver":"off","tv":"on","playback":"shield"}]}"#;
    let mut bytes = vec![0; doc.len()];
    let mut slots = vec![[0; 4]; doc.len()];
    let value = read(doc.as_bytes(), false, &mut bytes, &mut slots).unwrap();
    let mut writer = Writer::new(&mut []);
    let goals = writer.scene_targets(value).unwrap();
    assert_eq!(
        goals,
        [
            Goal {
                receiver: Power::On,
                tv: Power::Unknown,
                playback: Scene::Off,
                initial: false
            },
            Goal {
                receiver: Power::Off,
                tv: Power::On,
                playback: Scene::Shield,
                initial: true
            },
        ]
    );
    for (before, after, why) in [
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

#[test]
fn protected_and_missing_roles_are_rejected_at_the_actual_binding() {
    use puck_policy::{
        documents::{Binding, Catalog, Role},
        shortcuts::{Modifiers, Shortcut, Trigger},
    };
    let resolve = |text: &str, role: Option<Role>, space: usize| {
        let mut bytes = vec![0; text.len()];
        let mut index = vec![[0; 4]; text.len()];
        let doc = read(text.as_bytes(), false, &mut bytes, &mut index).unwrap();
        let mut out = vec![0; space];
        let mut w = Writer::new(&mut out);
        let get = |id: &str| if id == "plug" { role } else { None };
        let accepted = w.shortcuts(
            doc,
            Catalog {
                scenes: &["tv"],
                role: Some(&get),
            },
        );
        let message = w.written().to_vec();
        (accepted, message)
    };
    // Check the public action itself. No second list of path, kind and target.
    let links = r#"[{"key":"space","mods":["Ctrl"],"bind":{"action":"scene.select","scene":"tv"}},{"key":"a","mods":["Alt","Shift"],"bind":{"device":"home_assistant","action":"switch","target":"plug","value":"on"}}]"#;
    let (accepted, message) = resolve(links, Some(Role::Switch), 0);
    let items = accepted.unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&message)));
    assert_eq!(
        items,
        [
            Shortcut {
                trigger: Trigger::new(44, Modifiers::Ctrl).unwrap(),
                bind: Binding::Scene(0)
            },
            Shortcut {
                trigger: Trigger::new(4, Modifiers::AltShift).unwrap(),
                bind: Binding::Switch(true)
            },
        ]
    );
    assert_eq!(
        resolve(links, Some(Role::Protected), 1).0,
        Err(Failure::Capacity)
    );
    let light = links
        .replace("\"switch\"", "\"activate_scene\"")
        .replace(",\"value\":\"on\"", "");
    assert!(resolve(&light, Some(Role::Lighting), 0).0.is_ok());
    for (document, role, message) in [
        (links, None, "protected switch"),
        (links, Some(Role::Protected), "protected switch"),
        (links, Some(Role::Lighting), "protected switch"),
        (light.as_str(), Some(Role::Switch), "lighting scene"),
        (light.as_str(), None, "lighting scene"),
    ] {
        let (status, why) = resolve(document, role, 128);
        assert_eq!(status, Err(Failure::Shape));
        let reason = String::from_utf8(why).unwrap();
        assert!(
            reason.contains(message) && reason.ends_with("pages.shortcuts[1].bind.target"),
            "{reason}"
        );
    }
    let old = r#"{"scenes":[{}],"buttons":[["path","switch","plug"]]}"#;
    assert_eq!(exercise(Section::Scenes, old, 128).0, Err(Failure::Unknown));
}

#[test]
fn quoted_labels_survive_switch_resolution() {
    let doc = r#"{"version":4,"scenes":[{"id":"film","label":"A \"quoted\" \\ label","receiver":"leave"}]}"#;
    let result = resolved(doc);
    assert_eq!(result.scenes[1].id, "film");
    assert_eq!(result.scenes[1].label, r#"A "quoted" \ label"#);
}
