use super::*;
use puck_policy::model::{Face, HOME_SLOTS, ListWindow, MenuSource, Row, View};
use puck_product::{config::Button, display::PageProbe};

#[test]
fn ring_boundaries_and_keypad_buttons_follow_the_saved_geometry() {
    let mut pages = defaults();
    let mut partial = pages.clone();
    partial["home"]["regions"] = json!({"top":{"angle":[320,30]}});
    let projected = factory().model.read_pages(&partial).unwrap().write();
    let mut expected = pages.clone();
    expected["home"]["regions"]["top"]["angle"] = json!([320, 30]);
    assert_eq!(projected, expected);
    let regions = &mut pages["home"]["regions"];
    regions["center"]["radius"] = json!(145);
    for slot in HOME_SLOTS {
        regions[slot]["radius"] = json!([145, 218]);
    }
    let pad = &mut pages["keypad"];
    swap(pad, "up", "left");
    pad["regions"]["top_right"] = json!({"radius":35,"center":[159,-94]});
    pad["regions"]["done"]["size"] = json!([160, 50]);
    pad["transport"] = json!("pause");
    let saved = verify(&pages);
    let b = &saved.model.pages.bindings;
    assert_eq!(b.home.regions.center, 145);
    assert_eq!(b.keypad.regions.done.2, 160);
    assert_eq!(b.keypad.regions.circles[2].0, 159);
    assert_eq!(b.keypad.keys[1], Key::NavLeft);
    assert_eq!(b.keypad.transport, Key::PauseOnly);

    for (page, invalid) in [
        (
            "home",
            json!([
                null, {"side":{}}, {"center":{"radius":120}}, {"center":{"radius":145}},
                {"top":{"angle":[315,46]}}, {"right":{"angle":[0,100]}}, {"left":{"angle":[225,316]}},
                {"top":{"angle":[0,0]}}, {"top":{"angle":[-10,30]}}, {"top":{"angle":[315,360]}},
                {"top":{"angle":[350,10]}}, {"top":{"angle":[330,20.5]}}, {"top":{"angles":[320,30]}},
                {"top":{"radius":[137]}}, {"top":{"radius":[137,234]}}, {"top":{"radius":[200,220]}}
            ]),
        ),
        (
            "keypad",
            json!([
                {"up":{"center":[0,0]}}, {"up":{"center":[0,-130]}}, {"top_right":{"center":[205,-120]}},
                {"top_left":{"radius":20}}, {"up":{"size":[32,50]}}, {"done":{"center":[0,178]}},
                {"done":{"size":[155,50]}}, {"transport":{"center":[0,210]}},{"typo":{}}
            ]),
        ),
    ] {
        for bad in invalid.as_array().unwrap() {
            let mut draft = pages.clone();
            draft[page]["regions"] = bad.clone();
            reject(factory(), &draft, &format!("pages.{page}.regions"));
        }
    }
}

#[test]
fn timeout_choices_do_not_change_active_timeouts() {
    let mut pages = defaults();
    pages["settings"]["screen_seconds"] = json!([1, 90, 3600]);
    pages["settings"]["sleep_minutes"] = json!([1, 4, 1440]);
    let saved = verify(&pages);
    let layout = &saved.model.pages.bindings.layout.settings;
    assert_eq!(layout.screen_seconds[1], 90);
    assert_eq!(layout.sleep_minutes[1], 4);
    assert_eq!(saved.model.policy.dark_after, 60_000);
    assert_eq!(saved.model.policy.sleep_after, 14_400_000);
    for (field, over) in [("screen_seconds", 3601), ("sleep_minutes", 1441)] {
        let mut invalid = json!([[], 90, null, [0], [1.5], ["1"], [-1], [30, 30], [2, 1]]);
        invalid.as_array_mut().unwrap().push(json!([over]));
        for value in invalid.as_array().unwrap() {
            pages["settings"][field] = value.clone();
            reject(factory(), &pages, &format!("pages.settings.{field}"));
        }
        pages["settings"].as_object_mut().unwrap().remove(field);
    }
    assert_eq!(
        factory().model.read_pages(&pages).unwrap().write(),
        defaults()
    );
}

#[test]
fn menu_sources_resolve_by_name_and_only_allow_local_actions() {
    let mut trimmed = defaults();
    trimmed.as_object_mut().unwrap().remove("menus");
    trimmed["settings"]
        .as_object_mut()
        .unwrap()
        .remove("sections");
    assert_eq!(
        factory().model.read_pages(&trimmed).unwrap().write(),
        defaults()
    );

    let mut pages = defaults();
    pages["settings"]["sections"] = json!([
        "pairing.open",
        "display.rows",
        "network.open",
        "defaults.review"
    ]);
    pages["settings"]["captions"]["network"] = json!("Wi-Fi info");
    pages["menus"][1]["back"] = json!("menu.close");
    pages["menus"][1]["row"] = json!("none");
    let expected = pages.clone();
    pages["menus"].as_array_mut().unwrap().swap(1, 4);
    assert_eq!(
        factory().model.read_pages(&pages).unwrap().write(),
        expected
    );
    let saved = verify(&expected);
    let b = &saved.model.pages.bindings;
    let ir = &b.menus[MenuSource::Ir as usize];
    assert!(!ir.select);
    assert_eq!(ir.back, Key::CloseMenu);
    assert_eq!(b.settings.sections[0], Key::PairEquipment);
    assert_eq!(b.settings.sections[2], Key::NetworkInfo);
    assert_eq!(b.settings.sections[4], Key::None);

    for name in ["pairing.open", "volume ring", "unknown"] {
        let mut draft = pages.clone();
        draft["settings"]["sections"][1] = json!(name);
        reject(factory(), &draft, "pages.settings.sections[1]");
    }
    for (field, action) in [
        ("source", "switches"),
        ("source", "unknown"),
        ("row", "display.save"),
        ("row", "approve"),
        ("back", "none"),
    ] {
        let mut draft = pages.clone();
        draft["menus"][2][field] = json!(action);
        reject(factory(), &draft, &format!("pages.menus[2].{field}"));
    }
    reject(
        factory(),
        &json!({"maintenance":{"review":[]}}),
        "Unknown page",
    );
    reject(
        factory(),
        &json!({"shortcuts":[{"mods":["ctrl"],"key":"a","bind":"approve"}]}),
        "",
    );
}

#[test]
fn restricted_keys_and_geometry_survive_a_large_webmin_draft() {
    let mut pages = defaults();
    let tiles = &mut pages["scenes"]["regions"];
    tiles["top_left"] = json!({"radius":[88,220],"angle":[255,313]});
    tiles["bottom_left"]["angle"] = json!([196, 250]);
    tiles["bottom"]["size"] = json!([160, 54]);
    pages["scenes"]["retry"] = json!("none");
    pages["scenes"]["cancel"] = json!("none");
    swap(&mut pages["receiver"], "left", "bottom");
    pages["receiver"]["regions"]["right"]["angle"] = json!([50, 120]);
    swap(&mut pages["remote"], "left", "right");
    pages["remote"]["active"] = json!("none");
    pages["step"]["arm"] = json!("none");
    pages["observer"]["regions"]["bottom"]["center"] = json!([0, 172]);
    pages["observer"]["bottom"] = json!("none");
    let saved = verify(&pages);
    let b = &saved.model.pages.bindings;
    assert_eq!((b.scenes.retry, b.scenes.cancel), (Key::None, Key::None));
    assert_eq!(b.scenes.regions.sectors[0].2, 255);
    assert_eq!(b.scenes.bottom_bar.2, 160);
    assert_eq!(b.receiver.ring[3], Key::ScreenOff);
    assert_eq!(b.receiver.regions.sectors[1].3, 120);
    assert_eq!(
        (b.remote.left, b.remote.active, b.step.arm),
        (Key::Next, Key::None, Key::None)
    );
    assert_eq!((b.observer.bar.1, b.observer.bottom), (172, Key::None));

    invalid_options(
        &pages,
        "scenes",
        json!([
            {"retry":"all off"},{"cancel":"all off"},{"regions":{"center":{"radius":75}}},
            {"regions":{"top":{"center":[0,-90]}}},{"regions":{"top_right":{"angle":[312,90]}}},
            {"regions":{"top_right":{"angle":[315,45]}}}
        ]),
    );
    invalid_options(
        &pages,
        "receiver",
        json!([{"left":"none"},{"top":"louder"}]),
    );
    invalid_options(
        &pages,
        "remote",
        json!([{"left":"previous"},{"exit":"none"},{"active":"use remote"}]),
    );
    invalid_options(
        &pages,
        "step",
        json!([{"bottom":"louder"},{"cancel":"arm step"},{"regions":{"right":{}}}]),
    );
    invalid_options(
        &pages,
        "observer",
        json!([{"bottom":"mute"},{"regions":{"bottom":{"center":[0,0]}}}]),
    );
    invalid_options(&pages, "playback", json!([{"buttons":["mute"]}]));

    for c in 'a'..='z' {
        pages["shortcuts"].as_array_mut().unwrap().push(
            json!({"mods":["ctrl"],"key":c,"bind":{"action":"scene.select","scene":"shield"}}),
        );
    }
    verify(&pages);
    let mut input = pages.to_string();
    assert!(input.len() > MAX_FILE && input.len() <= MAX_RECORD);
    input.push_str(&" ".repeat(MAX_RECORD - input.len()));
    assert_eq!(
        factory().with_section("pages", &input, 5, 5).unwrap().wheel["pages"],
        pages
    );
    input.push(' ');
    assert!(
        factory()
            .with_section("pages", &input, 5, 5)
            .unwrap_err()
            .contains("large")
    );
}

#[test]
fn hidden_slots_do_not_intercept_visible_controls() {
    let mut pages = defaults();
    pages["scenes"]["top_left"] = json!("none");
    pages["scenes"]["bottom_right"] = json!("none");
    pages["scenes"]["regions"]["bottom_left"]["angle"] = json!([180, 0]);
    pages["scenes"]["regions"]["top_right"]["angle"] = json!([0, 180]);
    pages["home"]["top"] = json!("none");
    pages["home"]["regions"]["right"]["angle"] = json!([315, 135]);
    pages["keypad"]["top_left"] = json!("none");
    pages["keypad"]["regions"]["up"]["center"] = json!([-112, -94]);
    let saved = verify(&pages);
    let mut face = Face::default();
    saved.model.pages.install(&mut face, "");
    face.view = View::Scenes;
    for (tile, target) in face.scene_tiles.iter_mut().zip(&saved.model.targets[1..]) {
        tile.label = target.label.clone();
    }
    face.can_turn_off = true;
    let taps = PageProbe::new(&face).unwrap();
    for (x, y, key) in [
        (130, 130, Key::Scene3),
        (130, 336, Key::Scene3),
        (336, 130, Key::Scene2),
        (336, 336, Key::Scene2),
        (233, 55, Key::Home),
        (233, 411, Key::Settings),
        (233, 233, Key::Off),
    ] {
        assert_eq!(taps.at(x, y), key, "({x},{y})");
    }
    face.view = View::Home;
    face.controls.playback = true;
    assert_eq!(PageProbe::new(&face).unwrap().at(233, 55), Key::Next);
    face.view = View::Keypad;
    face.controls.navigation = false;
    assert_eq!(PageProbe::new(&face).unwrap().at(121, 139), Key::None);
    face.controls.navigation = true;
    let pad = PageProbe::new(&face).unwrap();
    assert_eq!(pad.at(121, 139), Key::NavUp);
    assert_eq!(pad.at(233, 139), Key::None);

    for (page, slot, action) in [
        ("scenes", "top_left", json!("select scene 1")),
        ("scenes", "bottom_right", json!("select scene 4")),
        ("home", "top", json!("mute")),
        ("keypad", "top_left", json!({"action":"player.back"})),
    ] {
        let mut draft = pages.clone();
        draft[page][slot] = action;
        reject(factory(), &draft, &format!("pages.{page}.regions"));
    }
}

#[test]
fn observer_and_receiver_share_layout_fields_but_keep_independent_values() {
    let mut pages = defaults();
    pages["observer"]["readouts"]["volume"] = json!([12, -49, 170]);
    pages["observer"]["readouts"]["audio"] = json!(false);
    pages["observer"]["readouts"]["header"] = json!([1, -160, 211]);
    pages["observer"]["captions"]["muted"] = json!("Quiet");
    pages["receiver"]["captions"]["status"] = json!("Local");
    let saved = verify(&pages);
    let mut face = Face::default();
    saved.model.pages.install(&mut face, "");
    let layout = &face.pages.layout;
    let observer = &layout.observer;
    assert_eq!(observer.header.1, -160);
    assert_eq!(observer.readout.volume.0, 12);
    assert_eq!(observer.readout.audio.2, 0);
    assert_eq!(observer.readout.muted, "Quiet");
    assert_ne!(observer.readout.status, "Local");
    assert_eq!(layout.receiver.status, "Local");
    assert_ne!(layout.receiver.audio.2, 0);
    assert_ne!(layout.receiver.muted, "Quiet");
}

#[test]
fn list_taps_track_the_scroll_and_leave_network_information_read_only() {
    let mut pages = defaults();
    pages["playback"]["readouts"]["source"] = json!([-25, -86, 272]);
    pages["playback"]["readouts"]["video"] = json!(false);
    pages["playback"]["captions"]["status"] = json!("Listening");
    let list = &mut pages["settings"]["list"];
    list["height"] = json!(54);
    list["width"] = json!(320);
    list["y"] = json!(-8);
    list["exit"] = json!({"center":[-48,148],"size":[144,44]});
    let list = list.clone();
    let pairing = &mut pages["menus"][MenuSource::Pairing as usize];
    pairing["list"] = list;
    pairing["list"]["exit_label"] = json!("Leave");
    let saved = verify(&pages);
    let mut face = Face::default();
    saved.model.pages.install(&mut face, "");
    let play = &face.pages.layout.playback;
    assert_eq!(
        (play.source.0, play.video.2, play.status.as_str()),
        (-25, 0, "Listening")
    );
    face.view = View::Pairing;
    face.choices.rows = vec![Row::new("Device", "", true); 6];
    face.list = ListWindow {
        first: 0,
        count: 6,
        offset: 30,
    };
    assert_eq!(face.list_layout().exit_label, "Leave");
    assert_eq!(face.pages.layout.menus[0].geometry.height, 60);
    let taps = PageProbe::new(&face).unwrap();
    for (x, y, key) in [
        (233, 411, Key::None),
        (185, 381, Key::Back),
        (233, 116, Key::None),
        (233, 117, Key::Row1),
        (233, 143, Key::Row1),
        (233, 144, Key::Row2),
        (233, 332, Key::Row5),
        (233, 333, Key::None),
        (393, 190, Key::None),
        (392, 190, Key::Row2),
    ] {
        assert_eq!(taps.at(x, y), key, "({x},{y})");
    }

    let mut pages = defaults();
    let net = &mut pages["network"];
    net["regions"]["back"] = json!({"center":[48,148],"size":[144,44]});
    net["readouts"]["signal"] = json!([65, -125, 26]);
    net["readouts"]["ip"] = json!(false);
    net["captions"]["title"] = json!("Connection");
    let saved = verify(&pages);
    let b = &saved.model.pages.bindings;
    assert_eq!(b.network.back, Key::PageBack);
    assert_eq!(b.network.bar, puck_policy::model::Rect(48, 148, 144, 44));
    let net = &b.layout.network;
    assert_eq!(
        (net.signal.0, net.ip.2, net.title.as_str()),
        (65, 0, "Connection")
    );
    assert_eq!(b.layout.settings.list.geometry.exit.0, 0);
    for (doc, path) in [
        (
            json!({"home":{"readouts":{"bad":[0,0,100]}}}),
            "pages.home.readouts",
        ),
        (
            json!({"playback":{"readouts":{"source":[0,244,120]}}}),
            "pages.playback.readouts",
        ),
        (
            json!({"home":{"readouts":{"audio":[0,0.1,120]}}}),
            "pages.home.readouts",
        ),
        (
            json!({"home":{"readouts":{"volume":true}}}),
            "pages.home.readouts",
        ),
        (
            json!({"settings":{"captions":{"screen":""}}}),
            "pages.settings.captions",
        ),
        (json!({"settings":{"list":{"height":53}}}), "pages.settings"),
        (
            json!({"settings":{"list":{"exit":{"center":[0,122]}}}}),
            "pages.settings",
        ),
        (
            json!({"settings":{"list":{"exit":{"center":[100,180]}}}}),
            "pages.settings",
        ),
        (json!({"settings":{"list":{"typo":0}}}), "pages.settings"),
        (
            json!({"home":{"right":{"action":"page.open","page":"missing"}}}),
            "pages.home",
        ),
        (json!({"network":{"back":"none"}}), "pages.network"),
        (
            json!({"network":{"back":{"action":"network.open"}}}),
            "pages.network",
        ),
        (
            json!({"network":{"regions":{"back":{"center":[130,178]}}}}),
            "pages.network",
        ),
        (
            json!({"network":{"readouts":{"signal":[0,0,6]}}}),
            "pages.network",
        ),
        (
            json!({"network":{"captions":{"ssid":"Fake"}}}),
            "pages.network",
        ),
        (
            json!({"network":{"webmin":"https://example.com"}}),
            "pages.network",
        ),
    ] {
        reject(factory(), &doc, path);
    }
}

#[test]
fn favorites_can_mix_scene_equipment_and_handset_actions() {
    let mut pages = defaults();
    let open = json!({"action":"page.open","page":"favorites"});
    pages["home"]["right"] = open.clone();
    pages["shortcuts"] = json!([{"mods":["ctrl"],"key":"f","bind":open}]);
    let panel = &mut pages["favorites"];
    panel["captions"]["title"] = json!("Movie controls");
    panel["top"] = json!({"device":"denon","action":"compression","choose":true});
    panel["right"] = json!({"action":"handset.press","role":"tv","button":"home"});
    panel["bottom"] = json!("none");
    panel["left"] = json!({"action":"scene.select","scene":"shield"});
    panel["regions"]["left"]["angle"] = json!([160, 315]);
    let saved = verify(&pages);
    let model = &saved.model.pages;
    let b = &model.bindings;
    assert_eq!(b.home.ring[1], Key::Favorites);
    assert_eq!(model.shortcuts[0].bind, Button::Key(Key::Favorites));
    assert_eq!(b.layout.favorites.title, "Movie controls");
    assert_eq!(
        b.favorites.ring,
        [
            Key::EquipmentTop,
            Key::EquipmentRight,
            Key::None,
            Key::Scene2
        ]
    );
    assert_eq!(b.favorites.center, Key::PageBack);
    assert_eq!(b.favorites.regions.sectors[3].2, 160);
    assert!(matches!(
        &model.favorites[&1],
        Button::Handset { role: "tv", .. }
    ));
    invalid_options(
        &pages,
        "favorites",
        json!([
            {"center":null}, {"center":"none"}, {"center":{"action":"player.back"}},
            {"top":{"action":"page.open","page":"favorites"}}, {"right":{"action":"page.open","page":"missing"}},
            {"top":{"device":"home_assistant","action":"activate_scene","target":"unknown"}},
            {"left":{"device":"home_assistant","action":"switch","target":"sub_a","value":"on"}},
            {"left":{"label":"Raw","ir":{"carrier_hz":38000,"timings_us":[500,-500,500]}}},
            {"regions":{"top":{"angle":[315,90]}}}, {"regions":{"center":{"radius":60}}}
        ]),
    );
}
