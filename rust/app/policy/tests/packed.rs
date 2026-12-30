use puck_dial::regions::{MAX_REGIONS, Point};
use puck_policy::{
    bindings::{Action, Device},
    documents::{
        Failure, Writer,
        profile::packed::{self, MAX_BYTES},
    },
};
fn map(last: &str) -> String {
    format!(
        r#"{{"version":1,"device":"tv","name":"Control","id":"pad","revision":65535,
    "image":{{"width":256,"height":10,"source":"fixture","file":"face.svg","sha256":"{}"}},
    "buttons":[{{"id":"back","label":"Back","polygon":[[0,0],[2,0],[2,9],[0,9]],"action":{{"action":"remote.key","key":"back"}}}},{}]}}"#,
        "a".repeat(64),
        last
    )
}
const LAST: &str = r#"{"id":"next","label":"Turn \u2192","polygon":[[2,0],[3,0],[3,9],[2,9]],"action":{"action":"remote.ir"}}"#;

#[test]
fn unpack_installed_only_and_commit_after_every_polygon() {
    let text = map(LAST);
    let unpack = |value: &str| {
        packed::unpack(
            packed::Format::Installed,
            &mut Writer::new(&mut [0; 256]),
            value.as_bytes(),
        )
    };
    let profile = unpack(&text).unwrap();
    let rows = profile
        .buttons
        .iter()
        .map(|key| {
            (
                key.id.as_str(),
                key.label.as_str(),
                key.action,
                key.value.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            ("back", "Back", Action::Key, "back"),
            ("next", "Turn \u{2192}", Action::Infrared, "")
        ]
    );
    assert_eq!(profile.device, Device::Tv);
    assert_eq!(profile.revision, 65535);
    assert_eq!(profile.bounds().smallest_span, 1);
    assert_eq!(profile.image.reference, "");
    let geometry = profile.geometry();
    assert_eq!(geometry.region_count(), 2);
    assert_eq!(profile.polygon(0).len(), 4);
    assert_eq!(profile.polygon(1).len(), 4);
    assert_eq!(profile.polygon(1)[3], Point { x: 2, y: 9 });
    assert_eq!(geometry.hit_index(2.5, 2.0), Some(1));
    assert_eq!(geometry.hit_index(2.0, 2.0), None);
    for bad in [
        text.replace("remote.ir", "toggle"),
        text.replace("next", "back"),
        text.replace("65535", "65536"),
        text.replace("face.svg", "remote.svg"),
        text.replace("remote.key", "receiver.volume"),
        text.replace("[3,9]", "[3,9.0]"),
        text.replace("[3,9]", "[3,11]"),
        text.replace("[3,0]", "[0,1]"),
        text.replace(r#""label":"Turn"#, r#""tags":[],"label":"Turn"#),
        text.replace(r#""id":"next""#, r#""id":"next","\u0069d":"next""#),
        text.replace(
            r#""action":"remote.ir""#,
            r#""action":"remote.ir","value":"hidden""#,
        ),
        text.replace(r#""id":"next""#, r#""id":"next","unavailable":"disabled""#),
        text.replace("Turn", "\\u0000"),
        text.replace(&"a".repeat(64), &"B".repeat(64)),
    ] {
        assert_eq!(unpack(&bad), Err(Failure::Shape), "{bad}");
    }
    // Errors are still reported even when diagnostics cannot fit.
    assert_eq!(
        packed::unpack(
            packed::Format::Installed,
            &mut Writer::new(&mut []),
            text.replace("next", "back").as_bytes(),
        ),
        Err(Failure::Capacity)
    );
}
#[test]
fn capacity_at_the_bank_limit_and_no_fallback_for_extra_keys() {
    let mut text = map(LAST);
    let first = text.find("[{").unwrap() + 1;
    text.truncate(first);
    for i in 0..MAX_REGIONS {
        if i > 0 {
            text.push(',');
        }
        text += &format!(
            r#"{{"id":"key_{i}","label":"Key","polygon":[[{},0],[{},0],[{},2]],"unavailable":"Unassigned"}}"#,
            2 * i,
            2 * i + 1,
            2 * i
        );
    }
    text += "]}";
    let check = |s: &str| {
        packed::unpack(
            packed::Format::Installed,
            &mut Writer::new(&mut [0; 256]),
            s.as_bytes(),
        )
        .map(|m| m.buttons.len())
    };
    let too_many = format!(r#"{},{{}}]}}"#, &text[..text.len() - 2]);
    assert_eq!(check(&too_many), Err(Failure::Shape));
    text += &" ".repeat(MAX_BYTES - text.len());
    assert_eq!(check(&text), Ok(MAX_REGIONS));
    text.push(' ');
    assert_eq!(check(&text), Err(Failure::Length));
}

#[test]
fn only_source_accepts_catalog_fields_and_ip_commands() {
    let text = map(LAST)
        .replace(
            r#""version":1"#,
            r#""version":1,"ip":{"protocol":"lg_webos"}"#,
        )
        .replace(
            r#""action":{"action":"remote.ir"}"#,
            r#""ip":{"command":"QMENU"},"tags":["voice"]"#,
        );
    let parse = |s: &str, format| {
        packed::unpack(format, &mut Writer::new(&mut [0; 256]), s.as_bytes()).map(|map| {
            map.buttons
                .into_iter()
                .map(|key| (key.action, key.value, key.tags))
                .collect::<Vec<_>>()
        })
    };
    use packed::Format::{Installed, Source};
    assert_eq!(parse(&text, Installed), Err(Failure::Shape));
    assert_eq!(
        parse(&text, Source).unwrap(),
        [
            (Action::Key, "back".to_owned(), 0),
            (
                Action::Key,
                "settings".to_owned(),
                puck_policy::bindings::tag_bit("voice")
            )
        ]
    );
    for invalid in [
        text.replace("lg_webos", "android_tv"),
        text.replace("QMENU", "DPAD_UP"),
        text.replace("QMENU", "POWER"),
        text.replace("QMENU", "QMENU "),
        text.replace("voice", "voice\",\"voice"),
        text.replace("\"tags\"", "\"ir_allowed\""),
        text.replace("\"tags\"", "\"unavailable\":\"No\",\"tags\""),
    ] {
        assert_eq!(parse(&invalid, Source), Err(Failure::Shape), "{invalid}");
    }
}
