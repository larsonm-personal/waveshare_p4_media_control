//! Use the same public aliases in the editor, plan preview and installed targets.
use avr_control::Compression;
use puck_product::config::wheel::{expand, scene_fields};
use serde_json::{Value, json};

fn document() -> Value {
    json!({
        "switches": {"plug": {}, "lamp": {}},
        "properties": {
            "sub": {
                "set": {"device":"home_assistant", "action":"switch", "target":"plug"},
                "read": {"device":"home_assistant", "field":"state", "target":"plug"}
            },
            "source": {
                "set":{"device":"denon", "action":"input"},
                "read":{"device":"denon", "field":"main_zone.input"}
            },
            "drc": {
                "set":{"device":"denon", "action":"compression"},
                "read":{"device":"denon", "field":"signal.compression"}
            }
        },
        "subscenes": {
            "movie":{"set":{"sub":"on", "lamp":"off"}},
            "quiet":{"set":{"sub":"off"}}
        },
        "scenes": [
            {"receiver":"on", "ensure":{"source":"BD", "drc":"medium", "tv.input":"HDMI1"}},
            {"receiver":"on", "rules":[{
                "when":"after_route",
                "if":{"device":"denon","field":"signal.codec","equals":"DD+"},
                "then":[{"ensure":"drc","value":"Low"}],
                "else":[{"ensure":"receiver.compression","value":"Off"}],
                "unknown":"fail"
            }]}
        ]
    })
}

#[test]
fn one_resolution_keeps_original_names_and_both_codec_branches() {
    let mut plan = document();
    assert_eq!(
        scene_fields(&plan).unwrap(),
        json!({
            "receiver.input":"input", "source":"input",
            "receiver.compression":"compression", "drc":"compression", "tv.input":"tvInput"
        })
    );
    let checks = expand(&mut plan).unwrap();
    assert!(plan.get("properties").is_none());
    assert_eq!(
        plan["subscenes"]["movie"]["set"],
        json!({"plug":"on","lamp":"off"})
    );
    assert_eq!(plan["subscenes"]["quiet"]["set"], json!({"plug":"off"}));
    assert_eq!(
        plan["scenes"],
        json!([
            {"receiver":"on","input":"Blu-ray","audio":{"compression":"medium"}},
            {"receiver":"on"}
        ])
    );
    assert_eq!(checks.len(), 2);
    assert_eq!(checks[0].tv_input, "HDMI1");
    assert!(checks[0].rule.is_none());
    let rule = checks[1].rule.as_ref().unwrap();
    assert_eq!(rule.equals, "DD+");
    assert_eq!(rule.then_level, Some(Compression::Low));
    assert_eq!(rule.else_level, Some(Compression::Off));
    assert!(!rule.skip);
}

#[test]
fn conflicting_aliases_are_rejected_before_moving_any_goal() {
    for (at, key, message) in [
        (
            "/subscenes/movie/set",
            "plug",
            "Duplicate switch goal for plug",
        ),
        ("/scenes/0/ensure", "receiver.input", "Duplicate input goal"),
        (
            "/scenes/0/ensure",
            "receiver.compression",
            "Duplicate compression goal",
        ),
    ] {
        let mut plan = document();
        plan.pointer_mut(at).unwrap()[key] = json!("off");
        let original = plan.clone();
        assert!(expand(&mut plan).unwrap_err().contains(message));
        assert_eq!(plan, original);
    }
}

#[test]
fn invalid_protocol_values_report_the_authored_path() {
    for (at, message) in [
        ("/scenes/0/ensure/source", "scenes[0].ensure.source"),
        ("/scenes/1/rules/0/then/0/value", "scenes[1].rules[0].then"),
        ("/scenes/1/rules/0/else/0/value", "scenes[1].rules[0].else"),
    ] {
        let mut plan = document();
        *plan.pointer_mut(at).unwrap() = json!("not-supported");
        let original = plan.clone();
        assert!(expand(&mut plan).unwrap_err().contains(message));
        assert_eq!(plan, original);
    }
}
