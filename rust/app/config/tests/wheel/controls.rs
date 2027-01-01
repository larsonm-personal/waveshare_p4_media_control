use super::*;
use avr_control::Compression;
use puck_config::{Button, Equipment};
use puck_dial::model::{HOME_SLOTS, TILE_SLOTS};
use puck_policy::shortcuts::{Modifiers, Trigger};

#[test]
fn omitted_pages_match_the_factory_files() {
    let stock = defaults();
    let fallback = puck_config::Pages::default().write();
    let pages = stock.as_object().unwrap();
    assert_eq!(fallback.as_object().unwrap().len(), pages.len());
    for (name, page) in pages {
        assert_eq!(fallback.get(name), Some(page), "default page {name}");
    }
}

#[test]
fn empty_override_inherits_and_hidden_controls_survive_export() {
    let mut wheel = (*factory().wheel).clone();
    wheel["pages"]["home"]["by_scene"] = json!({
        "shield": {},
        "roku": { "top": "none", "center": "none" }
    });
    let saved = Installed::read(&render(&wheel, false).unwrap()).unwrap();
    let pages = &saved.model.pages;
    let exported = pages.write();
    assert_eq!(
        exported["home"]["by_scene"],
        wheel["pages"]["home"]["by_scene"]
    );
    assert_eq!(pages.button(0, "shield"), &pages.buttons[0]);
    assert_ne!(pages.button(0, "shield"), &Button::Key(Key::None));
    assert_eq!(pages.button(0, "roku"), &Button::Key(Key::None));
    assert_eq!(pages.by_scene["roku"].center, Some(Key::None));
    assert_eq!(pages.by_scene["shield"].center, None);
}

#[test]
fn by_scene_overrides_resolve_named_links_at_installation() {
    let mut wheel = (*factory().wheel).clone();
    wheel["pages"]["home"]["by_scene"] = json!({
        "shield":{"full_remote":{"action":"handset.open","role":"shield"},"center":"pause"},
        "roku":{"top":{"action":"scene.select","scene":"shield"},"right":"none"}
    });
    for expected in [Key::Scene2, Key::Scene3] {
        let saved = Installed::read(&render(&wheel, false).unwrap()).unwrap();
        assert_eq!(*saved.wheel, wheel);
        let model = &saved.model.pages;
        let shield = &model.by_scene["shield"];
        assert_eq!(shield.center, Some(Key::PauseOnly));
        assert_eq!(shield.full_remote, Some(Key::ShieldHandset));
        assert!(shield.ring.is_empty());
        assert_eq!(model.bindings.full_remote, Key::FullRemote);
        assert_eq!(model.button(0, "roku").key(0), expected);
        assert_eq!(model.button(1, "roku"), &Button::Key(Key::None));
        assert_eq!(model.button(2, "roku"), &Button::Key(Key::Scenes));
        wheel["scenes"].as_array_mut().unwrap().reverse();
    }
    let mut scenes = wheel["scenes"].clone();
    scenes.as_array_mut().unwrap().remove(2);
    invalid(
        &render(&wheel, false).unwrap(),
        "scenes.jsonc",
        &scenes.to_string(),
        "pages.home.by_scene.roku",
    );
    let mut pages = wheel["pages"].clone();
    for overrides in json!([
        null, {"gone":{}}, {"shield":[]}, {"shield":{"bottom":"none"}},
        {"shield":{"regions":{}}}, {"shield":{"center":"mute"}},
        {"shield":{"full_remote":"pause"}}, {"shield":{"right":{"action":"scene.select","scene":"gone"}}},
        {"shield":{"left":{"device":"home_assistant","action":"switch","target":"sub_a","value":"off"}}}
    ]).as_array().unwrap() {
        pages["home"]["by_scene"]=overrides.clone();
        reject(factory(),&pages,"pages.home.by_scene");
    }
    pages["home"]["by_scene"] = json!({"shield":{"top":{"label":"Private","ir":{"carrier_hz":38000,"timings_us":[1,-2,3]}}}});
    reject(factory(), &pages, "private IR");
    pages["home"]["right"] = json!("none");
    pages["home"]["regions"]["right"] = pages["home"]["regions"]["top"].clone();
    pages["home"]["by_scene"] = json!({"shield":{"right":"next"}});
    reject(
        factory(),
        &pages,
        "pages.home.by_scene.shield.regions.right",
    );
}

#[test]
fn scene_ids_follow_reordering_but_numbered_tiles_keep_their_positions() {
    let mut wheel = (*factory().wheel).clone();
    let mut pages = defaults();
    let shield = json!({"action":"scene.select","scene":"shield"});
    pages["home"]["top"] = shield.clone();
    pages["scenes"]["top_right"] = shield.clone();
    pages["scenes"]["bottom_left"] = json!({"action":"scene.select","scene":"roku"});
    pages["settings"]["bottom"] = json!({"action":"page.back"});
    pages["keypad"]["done"] = json!({"action":"page.back"});
    pages["shortcuts"] = json!([{"mods":["ctrl"],"key":"1","bind":shield}]);
    wheel["pages"] = pages.clone();
    for expected in [Key::Scene2, Key::Scene3] {
        let saved = Installed::read(&render(&wheel, false).unwrap()).unwrap();
        assert_eq!(saved.wheel["pages"], pages);
        let model = &saved.model.pages;
        let b = &model.bindings;
        assert_eq!(b.home.ring[0], expected);
        assert_eq!(b.scenes.tiles[1], expected);
        assert_eq!(b.scenes.tiles[0], Key::Scene1);
        assert_eq!(model.shortcuts[0].bind.key(0), expected);
        assert_eq!(b.keypad.done, Key::PageBack);
        assert_eq!(b.settings.bottom, Key::PageBack);
        wheel["scenes"].as_array_mut().unwrap().reverse();
    }
    let choices = pages::choices(&["disc", "shield", "roku", "phone"], &[]);
    for name in TILE_SLOTS {
        let options = choices["scenes"][name].as_array().unwrap();
        assert_eq!(options.iter().filter(|o| **o == shield).count(), 1);
    }
    for (path, value, problem) in [
        (
            "/scenes/top_right/scene",
            json!("gone"),
            "pages.scenes.top_right.scene",
        ),
        (
            "/scenes/top_right",
            json!({"action":"page.open","page":"settings"}),
            "pages.scenes.top_right.action",
        ),
        (
            "/scenes/top_right",
            json!({"action":"scene.select","scene":"shield","extra":1}),
            "pages.scenes.top_right.scene",
        ),
        (
            "/scenes/bottom_left",
            shield,
            "pages.scenes.bottom_left and pages.scenes.top_right",
        ),
        (
            "/scenes/bottom_left",
            json!("select scene 2"),
            "pages.scenes.bottom_left and pages.scenes.top_right",
        ),
        ("/home/top/scene", json!("gone"), "pages.home.top.scene"),
        (
            "/home/top",
            json!({"action":"page.open","page":"unknown"}),
            "pages.home.top.page",
        ),
        (
            "/shortcuts/0/bind/scene",
            json!("gone"),
            "pages.shortcuts[0].bind.scene",
        ),
        (
            "/keypad/done",
            json!({"action":"player.home"}),
            "pages.keypad.done",
        ),
        (
            "/keypad/done",
            json!({"action":"page.back","page":"home"}),
            "pages.keypad.done",
        ),
    ] {
        let mut doc = pages.clone();
        *doc.pointer_mut(path).unwrap() = value;
        reject(factory(), &doc, problem);
    }
}

#[test]
fn shortcut_conflicts_use_physical_keys_and_normalized_modifiers() {
    let mut pages = defaults();
    pages.as_object_mut().unwrap().remove("shortcuts");
    assert!(
        factory()
            .model
            .read_pages(&pages)
            .unwrap()
            .shortcuts
            .is_empty()
    );
    pages["shortcuts"] = json!([
        {"mods":["ctrl"],"key":"1","bind":{"device":"denon","action":"compression","value":"medium"}},
        {"mods":["ctrl"],"key":"pad_1","bind":"play/pause"},
        {"mods":["alt","shift"],"key":"comma","bind":{"action":"page.open","page":"scenes"}}
    ]);
    let saved = verify(&pages);
    let model = &saved.model.pages;
    assert_eq!(model.shortcuts.len(), 3);
    let pad = &model.shortcuts[1];
    assert_eq!(pad.trigger, Trigger::new(0x59, Modifiers::Ctrl).unwrap());
    assert_eq!(pad.bind, Button::Key(model.bindings.home.center));
    for (field, value, problem) in [
        ("mods", json!([]), "mods"),
        ("mods", json!(["shift"]), "mods"),
        ("mods", json!(["ctrl", "alt"]), "mods"),
        ("mods", json!(["ctrl", "CTRL"]), "mods"),
        ("mods", json!(["meta"]), "mods"),
        ("key", json!("ctrl"), "key"),
        ("key", json!("ctrl+1"), "key"),
        ("bind", json!("none"), "bind"),
        (
            "bind",
            json!({"device":"denon","action":"compression","value":"max"}),
            "bind.value",
        ),
        (
            "bind",
            json!({"device":"home_assistant","action":"switch","target":"sub_a","value":"off"}),
            "bind.target",
        ),
    ] {
        let mut doc = pages.clone();
        doc["shortcuts"][0][field] = value;
        reject(factory(), &doc, &format!("pages.shortcuts[0].{problem}"));
    }
    pages["shortcuts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"mods":["SHIFT","Alt"],"key":"Comma","bind":"mute"}));
    reject(
        factory(),
        &pages,
        "pages.shortcuts[2] and pages.shortcuts[3]",
    );
}

#[test]
fn a_startup_delay_also_protects_the_switch_on_home() {
    let mut wheel = (*factory().wheel).clone();
    wheel["switches"]["lamp"] = json!({"label":"Reading lamp","via":"home_assistant"});
    wheel["pages"]["home"]["right"] =
        json!({"device":"home_assistant","action":"switch","target":"lamp","value":"on"});
    let files = render(&wheel, false).unwrap();
    let saved = Installed::read(&files).unwrap();
    let button = &saved.model.pages.buttons[1];
    assert!(matches!(
        button,
        Button::Device {
            command: Equipment::Accessory { target, on: true },
            ..
        } if target == "lamp"
    ));
    assert_eq!(saved.model.pages.bindings.home.labels[1], "lamp On");
    for (field, value) in [("value", "toggle"), ("entity_id", "light.private")] {
        let mut draft = wheel["pages"].clone();
        draft["home"]["right"][field] = json!(value);
        reject(&saved, &draft, &format!("pages.home.right.{field}"));
    }
    wheel["subscenes"]["audio_on"]["set"]["lamp"] = json!("on");
    invalid(
        &files,
        "room.jsonc",
        &render(&wheel, false).unwrap()[file("room.jsonc")],
        "pages.home.right.target",
    );
}

#[test]
fn light_scenes_are_named_actions_without_switch_values() {
    let mut wheel = (*factory().wheel).clone();
    wheel["lighting_scenes"]["movie_lights"] = json!({"label":"Movie lights"});
    wheel["pages"]["home"]["right"] =
        json!({"device":"home_assistant","action":"activate_scene","target":"movie_lights"});
    let files = render(&wheel, false).unwrap();
    let saved = Installed::read(&files).unwrap();
    let button = &saved.model.pages.buttons[1];
    assert!(matches!(
        button,
        Button::Device { command: Equipment::Lighting(target), .. } if target == "movie_lights"
    ));
    for (field, value) in [
        ("value", "on"),
        ("value", "off"),
        ("target", "missing"),
        ("target", "sub_a"),
        ("target", "scene.private"),
    ] {
        let mut draft = wheel["pages"].clone();
        draft["home"]["right"][field] = json!(value);
        reject(&saved, &draft, &format!("pages.home.right.{field}"));
    }
    wheel["lighting_scenes"]["sub_a"] = json!({"label":"Alias"});
    invalid(
        &files,
        "room.jsonc",
        &render(&wheel, false).unwrap()[file("room.jsonc")],
        "lighting_scenes.sub_a",
    );
}

#[test]
fn receiver_buttons_are_typed_and_do_not_require_a_paired_receiver() {
    let mut pages = defaults();
    let medium = json!({"device":"denon","action":"compression","value":"medium"});
    pages["home"]["top"] = json!({"device":"denon","action":"compression","choose":true});
    pages["home"]["right"] = medium.clone();
    pages["home"]["left"] =
        json!({"device":"denon","action":"compression","value":"off","label":"Normal"});
    let choices = pages::choices(&[], &[]);
    for position in HOME_SLOTS {
        let mut count = 0;
        for option in choices["home"][position].as_array().unwrap() {
            if option.get("device").is_none() {
                continue;
            }
            let mut layout = pages.clone();
            layout["home"]["top"] = json!({"action":"page.open","page":"scenes"});
            layout["home"][position] = option.clone();
            assert_eq!(factory().model.read_pages(&layout).unwrap().write(), layout);
            count += 1;
        }
        assert_eq!(count, 6);
    }

    let saved = verify(&pages);
    let model = &saved.model.pages;
    for (index, command, label) in [
        (0, Equipment::Choose, "DRC"),
        (1, Equipment::Compression(Compression::Medium), "Medium"),
        (3, Equipment::Compression(Compression::Off), "Normal"),
    ] {
        assert!(matches!(
            &model.buttons[index],
            Button::Device { command: actual, .. } if *actual == command
        ));
        assert_eq!(model.bindings.home.labels[index], label);
    }
    for (field, value) in [
        ("device", json!("receiver.example")),
        ("action", json!("compresson")),
        ("value", json!("light")),
        ("value", json!(true)),
        ("label", json!("  ")),
        ("target", json!("other")),
        ("choose", json!(true)),
    ] {
        let mut doc = pages.clone();
        doc["home"]["right"][field] = value;
        reject(factory(), &doc, &format!("pages.home.right.{field}"));
    }
    for value in [json!(false), json!("true"), json!(1)] {
        let mut doc = pages.clone();
        doc["home"]["top"]["choose"] = value;
        reject(factory(), &doc, "pages.home.top.choose");
    }
    for position in ["bottom", "center"] {
        let mut doc = pages.clone();
        doc["home"][position] = medium.clone();
        reject(factory(), &doc, "pages.home");
    }
    pages["home"]["right"]["ir"] = json!({});
    reject(factory(), &pages, "pages.home.right");
}
