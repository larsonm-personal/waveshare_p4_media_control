use super::*;
use puck_config::roles::Phase::{AfterRoute, Before};
use puck_sim::switches::{Draft, Saved, monitor_line};
use std::fs;

fn export(d: &Draft, c: &Config) -> Json {
    let scene = d.json(c).unwrap();
    let line = monitor_line(&scene);
    assert!(line.is_ascii());
    assert_eq!(Json::parse(&line).unwrap(), scene);
    scene
}

#[test]
fn draft_serialization_preserves_escaped_text_and_non_bmp_characters() {
    let item = json!({"label":"\u{1f3b5} \"Caf\u{e9}\"", "input":"\\u2139\nUSB", "after_route":[]});
    let line = monitor_line(&item);
    assert!(line.is_ascii() && !line.contains('\n'));
    assert!(line.contains("\\ud83c\\udfb5"));
    assert_eq!(Json::parse(&line).unwrap(), item);
}

#[test]
fn overlapping_groups() {
    let mut doc = (*factory().wheel).clone();
    doc["subscenes"]["extra"] =
        json!({"label":"Extra delay","set":{"sub_b":"on"},"required":false,"receiver_on_ms":5000});
    doc["subscenes"]["shortcut"] = json!({"label":"Shortcut","set":{"sub_b":"on"}});
    doc["new_scene_defaults"]["after_route"] = json!(["extra", "audio_on", "extra"]);
    doc["scenes"][1]["label"] = "OUTPUT \"Caf\u{e9}\"".into();
    doc["scenes"][1]["input"] = "Denon \\ \"Aux\"".into();
    doc["scenes"][2] =
        json!({"id":"draft","label":"No receiver","receiver":"leave","tv":"on","playback":"none"});
    let c = Config::parse(&doc).unwrap();
    assert!(Draft::new(&c, 0).is_none());
    assert!(Draft::new(&c, 3).is_none());
    let mut draft = Draft::new(&c, 2).unwrap();
    assert_eq!(draft.id, "draft_2");
    assert_eq!(draft.groups(AfterRoute).len(), 2);
    assert_eq!(c.plan.groups[draft.groups(AfterRoute)[0]].id, "extra");
    assert!(c.draft_source(0).is_none() && c.draft_source(3).is_none());
    let s = export(&draft, &c);
    assert_eq!(s["id"], "draft_2");
    assert_eq!(s["label"], draft.label);
    assert_eq!(s["input"], doc["scenes"][1]["input"]);
    assert_eq!(s["after_route"], json!(["extra", "audio_on"]));
    let tasks = draft.target(&c).unwrap().switches.after_route;
    assert!(
        tasks.len() == 2
            && tasks[0].slot == 1
            && tasks[0].required
            && tasks[0].receiver_on_ms == 5000
    );
    assert!(!draft.toggle(&c, AfterRoute, 0) && !draft.toggle(&c, Before, 3));
    assert!(draft.toggle(&c, AfterRoute, draft.groups(AfterRoute)[0]));
    let tasks = draft.target(&c).unwrap().switches.after_route;
    assert!(tasks.len() == 2 && tasks[1].receiver_on_ms == 3000);
    assert!(draft.toggle(&c, AfterRoute, draft.groups(AfterRoute)[0]));
    assert!(draft.choose(&c, 1) && draft.target(&c).unwrap().switches.after_route.is_empty());
    assert_eq!(c.targets[1].switches.after_route.len(), 2);
    let changed = export(&draft, &c);
    assert_eq!(changed["label"], draft.label);
    assert_eq!(changed["input"], "Blu-ray");
    assert_eq!(changed["before"], json!([]));
    assert_eq!(changed["after_route"], json!([]));
}
#[test]
fn draft_to_disk() {
    use Key::*;
    let folder = std::env::temp_dir().join(format!(
        "puck-draft-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&folder).unwrap();
    let local = folder.join(settings::LOCAL);
    let previous = folder.join(settings::PREVIOUS);
    let file = folder.join("scene-draft.local.json");
    let temp = folder.join("scene-draft.local.json.tmp");
    let mut doc = (*factory().wheel).clone();
    doc["home_assistant"]["switches"]["sub_a"]["entity_id"] = "switch.private_outlet".into();
    settings::write(&folder, &doc, Some((*factory().wheel).clone())).unwrap();
    let dir = folder.clone();
    let mut trace = Trace {
        now: 0,
        dial: Dial::create(
            Arc::new(settings::parse(&doc).unwrap()),
            0,
            Options {
                save_draft: Some(Box::new(move |scene| {
                    if settings::save_draft(&dir, scene).is_ok() {
                        Saved::Saved
                    } else {
                        Saved::Failed
                    }
                })),
                ..Default::default()
            },
            Option::None,
        ),
    };
    for k in [Settings, Switches, Row3, Row2, Row4] {
        trace.press(k);
    }
    assert_eq!(trace.dial.face.menu.rows[2].title, "Plug A  /  Link saved");
    assert_eq!(trace.dial.face.menu.rows[3].title, "Plug B  /  Unlinked");
    assert!(!file.exists());
    trace.press(Row2);
    let saved = settings::read(&file).unwrap();
    assert_eq!(saved["id"], "draft");
    assert_eq!(saved["after_route"], json!(["audio_on"]));
    assert_eq!(saved["audio"], doc["scenes"][1]["audio"]);
    assert!(!saved.to_string().contains("private_outlet"));
    for k in [Back, Row3, Row2, Back, Row2, Row1, Back, Row4] {
        trace.press(k);
    }
    fs::create_dir(&temp).unwrap();
    trace.press(Row2);
    assert_eq!(trace.dial.face.menu.rows[1].title, "Save failed. Retry");
    assert_eq!(settings::read(&file).unwrap(), saved);
    fs::remove_dir(&temp).unwrap();
    trace.press(Row2);
    let quiet = settings::read(&file).unwrap();
    assert_eq!(trace.dial.face.menu.rows[1].title, "Draft saved");
    assert_eq!(quiet["before"], json!(["audio_off"]));
    assert_eq!(quiet["after_route"], json!([]));
    assert_eq!(settings::read(&local).unwrap(), doc);
    assert_eq!(
        &settings::read(&previous).unwrap(),
        factory().wheel.as_ref()
    );
    let c = cfg();
    let mut draft = Draft::new(&c, 2).unwrap();
    assert_eq!(export(&draft, &c), saved);
    assert!(draft.toggle(&c, AfterRoute, 1) && draft.toggle(&c, Before, 0));
    assert_eq!(export(&draft, &c), quiet);
    trace.turn(-1);
    trace.press(Row4);
    trace.press(Back);
    assert_eq!(trace.dial.face.menu.title, "Review draft");
    assert_eq!(trace.dial.face.list.first, 1);
    trace.press(Row4);
    trace.press(Row2);
    assert_eq!(trace.dial.face.menu.rows[2].title, "New scene");
    assert_eq!(settings::read(&file).unwrap(), quiet);
    trace.press(Row3);
    trace.press(Row2);
    assert_eq!(trace.dial.face.menu.rows[2].note, "Audio on");
    doc["scenes"][3] = quiet;
    doc["new_scene_defaults"]["after_route"] = json!([]);
    let c = Config::parse(&doc).unwrap();
    assert_eq!(c.targets[4].switches.before.len(), 2);
    assert!(c.targets[4].switches.after_route.is_empty());
    doc["scenes"][3] = saved;
    doc["subscenes"]["audio_on"]["receiver_on_ms"] = 4500.into();
    let c = Config::parse(&doc).unwrap();
    for t in &c.targets[1..] {
        assert_eq!(t.switches.after_route[0].receiver_on_ms, 4500);
    }
    for p in [local, previous, file] {
        fs::remove_file(p).unwrap();
    }
    fs::remove_dir(&folder).unwrap();
}
