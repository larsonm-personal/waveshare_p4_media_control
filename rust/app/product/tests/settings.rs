//! Exercise the same settings projections used by Webmin, FAT and the device.
use puck_product::{
    admin::Style,
    config::{
        Config, local, settings,
        setup::{self, Id, Layout},
    },
};
use serde_json::{Value, json};

#[test]
fn css_and_dial_use_the_same_theme_including_explicit_zeroes() {
    let example = include_str!("../../../../display.example.json");
    let display = &local(example, false).unwrap()["display"];
    let theme = settings::display(display, false).unwrap().theme;
    let css = Style::from(theme).css();
    let doc = settings::theme(theme);
    assert_eq!(doc, display["theme"]);
    for (name, value) in doc["colors"].as_object().unwrap() {
        let key = match name.as_str() {
            "text" => "fg",
            "secondary" => "dim",
            "border" => "line",
            "on_accent" => "on-accent",
            other => other,
        };
        let rgb = value.as_str().unwrap();
        assert!(css.contains(&format!("--{key}:{rgb};")));
    }
    for (name, value) in doc["fonts"].as_object().unwrap() {
        assert!(css.contains(&format!("--{name}:{value}px;")));
    }
    assert!(css.contains(&format!("--radius:{}px;", theme.button_radius)));
    assert!(css.contains(&format!("--meter:{}px;", theme.progress_height)));

    let custom = json!({"theme":{"colors":{"button":"#000000"},"button_radius":0}});
    let sparse = Style::from(settings::display(&custom, false).unwrap().theme);
    let defaults = Style::from(puck_policy::model::Theme::default());
    assert_eq!(sparse.button, 0);
    assert!(sparse.css().contains("--radius:0px;"));
    assert_eq!(sparse.background, defaults.background);
    assert_eq!(sparse.dial.accent, defaults.dial.accent);
}

#[test]
fn setup_geometry_cannot_reassign_or_hide_an_action() {
    let mut pages = setup::factory().clone();
    pages.validate().unwrap();
    for page in &mut pages.0 {
        let before = page.clone();
        for locked in [false, true] {
            let text = page.render(locked);
            page.read(&text).unwrap();
            let mut rows = local(&text, true).unwrap();
            rows.as_array_mut().unwrap().reverse();
            page.read(&rows.to_string()).unwrap();
            assert_eq!(*page, before);

            let mut reject = |input: &str| {
                assert_eq!(page.read(input).unwrap_err(), before.live);
                assert_eq!(*page, before);
            };
            for field in ["action", "label", "size", "center", "other"] {
                let mut bad = rows.clone();
                bad[0][field] = json!("wrong");
                reject(&bad.to_string());
            }
            let mut duplicate = rows.clone();
            duplicate.as_array_mut().unwrap().push(rows[0].clone());
            reject(&duplicate.to_string());
            for center in [
                json!([i32::MIN, 0]),
                json!([0.0, 100]),
                json!([true, 0]),
                json!([0, -15.5]),
            ] {
                let mut bad = rows.clone();
                bad[0]["center"] = center;
                reject(&bad.to_string());
            }
            reject(&format!("{text}{:8192}", ""));
        }
    }
    let mut rows = pages[Id::Details].document();
    rows[0]["center"] = json!([0, 168]);
    pages[Id::Details].read(&rows.to_string()).unwrap();
    assert_eq!(pages.validate().unwrap_err(), pages[Id::Details].live);
    rows[0]["center"] = json!([1, 118]);
    pages[Id::Details].read(&rows.to_string()).unwrap();
    let mut wheel = json!({});
    pages.store(&mut wheel).unwrap();
    assert_eq!(wheel["setup"].as_object().unwrap().len(), 1);
    assert_eq!(Layout::restore(&wheel).unwrap(), pages);
    wheel["setup"]["unknown"] = json!([]);
    assert!(Layout::restore(&wheel).is_err());
}

#[test]
fn switch_defaults_preserve_order_guards_and_phase_timing() {
    let example = include_str!("../../../../docs/examples/switch-scenes.proposal.json");
    let cfg = Config::parse(&local(example, false).unwrap()).unwrap();
    let plan = &cfg.plan;
    assert_eq!(
        (
            plan.roles.switches.len(),
            cfg.targets.len(),
            plan.groups.len()
        ),
        (3, 5, 3)
    );
    assert_eq!(plan.off_lead_ms, 3000);
    assert_eq!(plan.before_power_change.len(), 2);
    let off = &cfg.targets[0];
    assert_eq!(off.id, "off");
    assert!(off.switches.after_route.is_empty());
    assert_eq!(off.switches.before.len(), 2);
    let disc = &cfg.targets[1];
    assert_eq!(disc.id, "disc");
    assert_eq!(disc.switches.before.len(), 1);
    let lamp = disc.switches.before[0];
    assert_eq!(plan.roles.switches[lamp.slot].id, "lamp");
    assert!(!lamp.on && !lamp.required && lamp.receiver_on_ms == 0);
    assert_eq!(plan.new_scene_defaults.after_route.len(), 2);
    assert!(plan.new_scene_groups.before.is_empty());
    assert_eq!(plan.new_scene_groups.after_route.len(), 1);
    let suggestion = &plan.groups[plan.new_scene_groups.after_route[0]];
    assert_eq!(suggestion.id, "audio_on");
    assert_eq!(suggestion.targets.len(), 2);
    for (i, guard) in plan.before_power_change.iter().enumerate() {
        assert_eq!(plan.roles.switches[guard.slot].id, ["sub_a", "sub_b"][i]);
        assert!(!guard.on && guard.required);
        assert_eq!(plan.groups[guard.group].id, "audio_off");
        assert_eq!(off.switches.before[i].slot, guard.slot);
        assert!(!off.switches.before[i].on);
        for scene in &cfg.targets[1..] {
            assert!(scene.id == "disc" || scene.switches.before.is_empty());
            assert_eq!(scene.switches.after_route.len(), 2);
            let task = scene.switches.after_route[i];
            assert_eq!(task.slot, guard.slot);
            assert!(task.on && task.required && task.receiver_on_ms == 3000);
            assert_eq!(plan.groups[task.group].label, "Audio on");
        }
    }
}

#[test]
fn local_json_is_bounded_before_it_becomes_an_owned_value() {
    for (raw, expected) in [
        ("\u{feff}{\"version\":4}", json!({"version":4})),
        (r#"/* hello */ {"a":true}//ok"#, json!({"a":true})),
        (r#"{"a":"a//b/*c*/"}"#, json!({"a":"a//b/*c*/"})),
        (r#"[1,"x",false,null]"#, json!([1, "x", false, null])),
        (r#"{"a":{"a":1},"aa":2}"#, json!({"a":{"a":1},"aa":2})),
        (r#"[{"a":1},{"a":2}]"#, json!([{"a":1},{"a":2}])),
        ("1.0e+2", json!(100.0)),
        ("-0", json!(0)),
        ("-0.0", json!(-0.0)),
        ("-40.5", json!(-40.5)),
        ("-9223372036854775808", json!(i64::MIN)),
        ("18446744073709551615", json!(u64::MAX)),
        ("1e-1000", json!(0.0)),
        ("[[[]],0,[],{},1]", json!([[[]], 0, [], {}, 1])),
        (r#""x\u0000y""#, json!("x\0y")),
        (r#""\uD834\uDD1E""#, json!("\u{1d11e}")),
    ] {
        assert_eq!(local(raw, true).unwrap(), expected, "{raw}");
    }
    for raw in [
        r#"{"a":0,"a":2}"#,
        r#"{"a":0,"\u0061":2}"#,
        "+1",
        "01",
        ".5",
        "1.",
        "0e+",
        "1.0e+500",
        "NaN",
        "true false",
        "{}\0more",
        "\"x\0y\"",
        r#""\uD800""#,
        r#""\uDFFF""#,
        "{}/*",
        "[true,]",
    ] {
        assert!(local(raw, true).is_err(), "{raw}");
    }
    for raw in [b"\"\xc0\x80\"".as_slice(), b"\"\xc3\""] {
        assert!(local(raw, true).is_err());
    }
    assert!(local("//comment\nnull", false).is_err());
    assert_eq!(local("//comment\nnull", true), Ok(Value::Null));
    for (depth, value, valid) in [(16, "1", true), (17, "", true), (17, "1", false)] {
        let doc = format!("{}{value}{}", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(local(doc, false).is_ok(), valid);
    }
}
