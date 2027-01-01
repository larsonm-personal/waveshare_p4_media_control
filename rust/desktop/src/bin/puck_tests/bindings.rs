//! Exercise saved settings using the same readers and actions as the desktop app.
use super::pages::press;
use super::*;
use puck_config::{self as config, files::factory, wheel};
use puck_desktop::{App, Launch, Pipe, infrared::Catalog};
use puck_sim::Options;
use puck_tools::settings::{self, OutletCatalog};
use std::{cell::Cell, rc::Rc};

fn exercise(rig: &mut Rig<'_>, mut doc: Json) {
    doc["pages"] = json!({
        "home":{"top":{"action":"scene.select","scene":"disc"},"left":"pause","right":"play","center":"none"},
        "scenes":{"top":"settings","bottom":"home","top_left":{"action":"scene.select","scene":"shield"},"top_right":"select scene 1"},
        "settings":{"rows":["video format","deep sleep"],"bottom":"home"}
    });
    doc["scenes"].as_array_mut().unwrap().remove(3);
    let cfg = Config::parse(&doc).unwrap();
    let exported = cfg.pages.write();
    assert_eq!(exported["home"]["bottom"]["page"], "scenes");
    assert_eq!(cfg.read_pages(&exported).unwrap().write(), exported);

    let saves = Rc::new(Cell::new(0));
    let count = saves.clone();
    let mut room = Dial::create(
        Arc::new(cfg),
        0,
        Options {
            display: Some(Box::new(move |_| {
                count.set(count.get() + 1);
                true
            })),
            ..Default::default()
        },
        None,
    );
    let mut now = 1;
    press(rig, &mut room, &mut now, 0, 0, Key::None);
    press(rig, &mut room, &mut now, -178, 0, Key::PauseOnly);
    press(rig, &mut room, &mut now, -178, 0, Key::PauseOnly);
    assert!(!room.snapshot(now).face.playing);
    press(rig, &mut room, &mut now, 178, 0, Key::PlayOnly);
    press(rig, &mut room, &mut now, 178, 0, Key::PlayOnly);
    assert!(room.snapshot(now).face.playing);

    press(rig, &mut room, &mut now, 0, 178, Key::Scenes);
    press(rig, &mut room, &mut now, 103, 103, Key::None); // The fourth scene was removed.
    press(rig, &mut room, &mut now, 0, -178, Key::Settings);
    assert!(room.snapshot(now).face.list.count == 4); // Two configured rows, Switches and Save.
    press(rig, &mut room, &mut now, 0, -90, Key::VideoInfo);
    assert!(!room.snapshot(now).face.settings.show_video);
    press(rig, &mut room, &mut now, 0, -30, Key::SleepTimeout);
    press(rig, &mut room, &mut now, 0, 30, Key::Switches);
    assert!(room.snapshot(now).face.menu.title == "Switches");
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    press(rig, &mut room, &mut now, 0, 90, Key::SaveDisplay);
    assert!(saves.get() == 1);
    press(rig, &mut room, &mut now, 0, 178, Key::Home);
    press(rig, &mut room, &mut now, 0, -178, Key::Scene1); // Home shortcut still refers to the first array item.
    press(rig, &mut room, &mut now, -178, 0, Key::None); // No transport while the route changes.
    for _ in 0..4 {
        now += 125;
        room.tick(now);
    }
    assert!(scenes::player(&room, now) == Scene::Disc);
    press(rig, &mut room, &mut now, 0, 178, Key::Scenes);
    press(rig, &mut room, &mut now, -103, -103, Key::Scene2);
    for _ in 0..4 {
        now += 125;
        room.tick(now);
    }
    assert!(scenes::player(&room, now) == Scene::Shield);
}

fn pixel(rig: &mut Rig<'_>, room: &Dial, time: u64, x: i32, y: i32) -> u32 {
    let frame = rig.display.render(room.snapshot(time), 0);
    let offset = (((CY + y) * WIDTH + CX + x) * 4) as usize;
    u32::from_le_bytes(frame[offset..offset + 4].try_into().unwrap()) & 0xffffff
}
fn theme(rig: &mut Rig<'_>, mut doc: Json) {
    doc["display"]["theme"] = json!({
        "colors":{"accent":"#ffbb65","background":"#160F12","button":"#2D2225","highlight":"#482B22","track":"#59464B","border":"#000000"},
        "fonts":{"label":20,"scene":24,"readout":36},"button_radius":0,"progress_height":10
    });
    let mut room = dial(&doc);
    let theme = room.cfg.policy.theme;
    let normalized = config::settings::theme(theme);
    assert_eq!(
        normalized,
        Config::normalize(&doc).unwrap().0["display"]["theme"]
    );
    assert_eq!(normalized["colors"]["accent"], "#FFBB65");
    assert_eq!(normalized["colors"]["text"], "#F0F5F9");
    assert_eq!(
        (theme.label_size, theme.scene_size, theme.readout_size),
        (20, 24, 36)
    );
    assert_eq!(pixel(rig, &room, 0, -62, -18), 0x482b22);
    assert_eq!(pixel(rig, &room, 0, -60, 82), 0xffbb65);
    assert_eq!(pixel(rig, &room, 0, 60, 82), 0x59464b);
    assert_eq!(rig.key(CX, CY), Key::Play);
    room.press(Key::Scenes, 1);
    assert_eq!(pixel(rig, &room, 1, -160, -100), 0x2d2225);
    assert_eq!(pixel(rig, &room, 1, 160, -100), 0x2d2225);
    room.press(rig.key(CX + 103, CY - 103), 2);
    room.press(Key::Scenes, 3);
    assert_eq!(pixel(rig, &room, 3, -160, -100), 0x2d2225);
    assert_eq!(pixel(rig, &room, 3, 160, -100), 0x482b22);
    assert_eq!(rig.key(CX, CY + 178), Key::Settings);
    room.press(Key::Settings, 4);
    assert_eq!(pixel(rig, &room, 4, 0, -133), 0x160f12);
    assert_eq!(pixel(rig, &room, 4, 0, -60), 0);
    room.face.screen = Screen::Dark;
    assert_eq!(pixel(rig, &room, 5, 0, 0), 0);
}

fn ir_buttons(rig: &mut Rig<'_>, folder: &Path, mut doc: Json) {
    let local = folder.join(settings::LOCAL);
    let previous = folder.join(settings::PREVIOUS);
    doc["pages"]["home"]["left"] =
        json!({"label":"Custom","ir":{"carrier_hz":38000,"timings_us":[560,-560,560,-5000]}});
    settings::write(folder, &doc, None).unwrap();
    let mut room = dial(&doc);
    let revision = "a".repeat(40);
    let candidate = json!({"title":"Info","button":"INFO / OSD","profile":"DVD/Test/One","items":[{"title":"Unverified"}]});
    let mut menu=Catalog::read(&json!({"version":1,"source":"OpenInfrared","revision":revision,"title":"Remotes","items":[candidate]})).unwrap();
    menu.save_to(&room.cfg.pages, local.clone());
    room.browse(Box::new(menu));
    let mut now = 0;
    press(rig, &mut room, &mut now, 0, -90, Key::Row1);
    press(rig, &mut room, &mut now, 0, -30, Key::Row2); // Link to Home
    assert!(room.snapshot(now).face.menu.title == "Save to Home");
    press(rig, &mut room, &mut now, 0, 30, Key::None); // Scenes
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    assert!(!previous.exists() && settings::read(&local).unwrap() == doc);
    press(rig, &mut room, &mut now, 0, -30, Key::Row2);
    press(rig, &mut room, &mut now, 0, -30, Key::Row2); // Save to right
    let saved = settings::read(&local).unwrap();
    let home = &saved["pages"]["home"];
    assert_eq!(home["right"]["label"], "Info");
    let reference = json!({"database":"OpenInfrared","revision":revision,"profile":"DVD/Test/One","button":"INFO / OSD"});
    assert_eq!(home["right"]["ir"], reference);
    assert_eq!(home["left"], doc["pages"]["home"]["left"]);
    assert_eq!(
        settings::read(&previous).unwrap(),
        Config::normalize(&doc).unwrap().0
    );
    assert_eq!(saved["denon"], doc["denon"]);
    assert_eq!(
        Config::normalize(&saved).unwrap().0["pages"]["home"]["right"],
        home["right"]
    );
    assert_eq!(room.face.view, View::Home);
    press(rig, &mut room, &mut now, 178, 0, Key::IrRight);
    assert_eq!(room.snapshot(now).note, "INFO / OSD");
    assert!(room.snapshot(now).hint.contains("DVD/Test/One"));
    assert_eq!(room.face.notice, "IR preview  /  Info");
    assert_eq!(room.run.host.log.lines.len(), 1);
    let last = &room.run.host.log.lines.back().unwrap().1;
    assert!(last.contains("IR preview (right)  OpenInfrared aaaaaaaa"));
    assert!(last.contains("DVD/Test/One  /  INFO / OSD  /  No signal sent"));
    room.describe(now + 3499);
    assert!(!room.face.notice.is_empty());
    room.describe(now + 3500);
    assert!(room.face.notice.is_empty());
    now += 4000;
    room.tick(now);
    assert!(room.face.notice.is_empty());
    press(rig, &mut room, &mut now, -178, 0, Key::IrLeft);
    assert_eq!(room.snapshot(now).note, "38000 Hz  /  3 timings");
    assert_eq!(room.run.host.log.lines.len(), 2);
    assert_eq!(
        room.run.host.log.lines.back(),
        Some(&(
            now,
            "IR preview (left)  Private frame  /  No signal sent".into()
        ))
    );
    assert!(room.face.playing && scenes::player(&room, now) == Scene::Shield);
    now += 1;
    room.turn(-1, now);
    assert!(room.face.notice.starts_with("Target"));
    for _ in 0..2 {
        now += 125;
        room.tick(now);
    }
    assert!(room.face.notice.is_empty());

    let learned = json!({"carrier_hz":40000,"timings_us":[510,-620,510,-8200]});
    let mut imported = learned.clone();
    imported["origin"] = reference;
    let mut library = Catalog::read(
        &json!({"version":1,"commands":{"disc.local":learned,"disc.catalog":imported}}),
    )
    .unwrap();
    library.save_to(&room.cfg.pages, local.clone());
    room.browse(Box::new(library));
    assert_eq!(room.face.list.count, 1);
    press(rig, &mut room, &mut now, 0, -90, Key::Row1);
    press(rig, &mut room, &mut now, 0, 30, Key::Row3); // Link to Home
    press(rig, &mut room, &mut now, 0, -90, Key::Row1);
    let current = settings::read(&local).unwrap();
    let top = &current["pages"]["home"]["top"];
    assert!(top["label"] == "local" && top["ir"]["carrier_hz"] == 40000);
    assert_eq!(top["ir"]["timings_us"], json!([510, -620, 510]));
    press(rig, &mut room, &mut now, 0, -178, Key::IrTop);
    assert!(room.snapshot(now).note == "40000 Hz  /  3 timings");
    press(rig, &mut room, &mut now, 0, 178, Key::Scenes);
    press(rig, &mut room, &mut now, 0, -178, Key::Home);
    assert!(room.snapshot(now).face.notice.is_empty());
    let mut edited = current;
    let custom = json!({"colors":{"text":"#abcdee"}});
    edited["display"]["theme"] = custom.clone();
    settings::write(folder, &edited, None).unwrap();
    let mut options = room.cfg.policy;
    options.elapsed = !options.elapsed;
    settings::save_display(&local, &options).unwrap();
    assert_eq!(settings::read(&local).unwrap()["display"]["theme"], custom);
    assert_eq!(
        settings::read(&previous).unwrap()["display"]["theme"]["colors"]["text"],
        "#ABCDEE"
    );
}

fn reset(rig: &mut Rig<'_>, folder: &Path, mut doc: Json) {
    let local = folder.join(settings::LOCAL);
    doc["display"]["theme"]["colors"]["accent"] = json!("#123456");
    doc["pages"]["home"]["center"] = json!("none");
    doc["demo"]["initial_scene"] = json!("disc");
    doc["home_assistant"]["switches"]["sub_b"]["entity_id"] = json!("switch.private_outlet");
    settings::write(folder, &doc, None).unwrap();
    let attempts = Rc::new(Cell::new(0));
    let count = attempts.clone();
    let path = local.clone();
    let restore = move || {
        count.set(count.get() + 1);
        if count.get() == 1 {
            return None;
        }
        let doc = settings::restore(&path).ok()?;
        Some(Arc::new(settings::parse(&doc).ok()?).into())
    };
    let mut room = Dial::create(
        Arc::new(settings::parse(&doc).unwrap()),
        0,
        Options {
            display: Some(Box::new(|_| true)),
            restore: Some(Box::new(restore)),
            ..Default::default()
        },
        None,
    );
    let mut now = 4 * 3600000;
    room.press(Key::Settings, now);
    now += 1;
    room.turn(-20, now);
    press(rig, &mut room, &mut now, 0, 90, Key::RestoreDefaults);
    press(rig, &mut room, &mut now, 0, 90, Key::None); // A double-tap on the last row cannot confirm.
    press(rig, &mut room, &mut now, 0, 178, Key::CancelDefaults);
    assert!(attempts.get() == 0 && settings::read(&local).unwrap() == doc);
    press(rig, &mut room, &mut now, 0, 90, Key::RestoreDefaults);
    press(rig, &mut room, &mut now, 0, 30, Key::ConfirmDefaults);
    assert!(
        room.snapshot(now).face.restore == Restore::Failed
            && settings::read(&local).unwrap() == doc
    );
    press(rig, &mut room, &mut now, 0, 90, Key::RestoreDefaults);
    press(rig, &mut room, &mut now, 0, 30, Key::ConfirmDefaults);
    let fresh = room.snapshot(now).face;
    let stock = demo(&factory().model).face;
    assert!(
        fresh.view == stock.view && fresh.screen == Screen::Awake && fresh.active == Scene::Disc
    );
    assert!(fresh.percentage() == Some(100) && !fresh.playing && !fresh.scene_tiles[0].selected);
    assert!(
        fresh.settings.theme.accent == stock.settings.theme.accent
            && fresh.pages.home.center == stock.pages.home.center
    );
    assert_eq!(
        Config::normalize(&settings::read(&local).unwrap())
            .unwrap()
            .0,
        *factory().wheel
    );
    assert!(settings::read(&local).unwrap()["denon"] == doc["denon"]);
    assert!(settings::read(&local).unwrap()["home_assistant"] == doc["home_assistant"]);
    now += 1;
    room.press(Key::Settings, now);
    now += 1;
    room.press(Key::Switches, now);
    assert!(room.snapshot(now).face.menu.rows[1].note == "sub_b  /  Link saved");
    assert_eq!(
        settings::read(folder.join(settings::PREVIOUS)).unwrap(),
        Config::normalize(&doc).unwrap().0
    );

    // Reset and Confirm must not overlap even when there is only one display option.
    doc["pages"]["settings"]["rows"] = json!(["audio format"]);
    let count = attempts.clone();
    let restore = move || {
        count.set(count.get() + 1);
        Some(factory().model.clone().into())
    };
    let mut room = Dial::create(
        Arc::new(settings::parse(&doc).unwrap()),
        0,
        Options {
            restore: Some(Box::new(restore)),
            ..Default::default()
        },
        None,
    );
    now = 0;
    room.press(Key::Settings, now);
    press(rig, &mut room, &mut now, 0, 30, Key::RestoreDefaults);
    press(rig, &mut room, &mut now, 0, 30, Key::None);
    assert!(attempts.get() == 2);
    press(rig, &mut room, &mut now, 0, 90, Key::ConfirmDefaults);
    assert!(attempts.get() == 3);
}

struct Offline;
impl Pipe for Offline {
    fn read(&mut self, _: &mut [u8]) -> Option<usize> {
        panic!("unexpected device read")
    }
    fn write(&mut self, _: &str) -> bool {
        panic!("unexpected device write")
    }
}

fn wheel_at_limit(rig: &mut Rig<'_>, folder: &Path) {
    settings::write(folder, &json!({}), Some((*factory().wheel).clone())).unwrap();
    let path = folder.join(settings::LOCAL);
    let mut app = App::new(&Launch::parse(&[]).unwrap(), &path, Offline, 0).unwrap();
    app.tap(Tap::Key(Key::Settings), 1);
    rig.render(&app.snapshot(1));
    // Two half-steps make one detent. A whole revolution also counts even
    // though both the ring angle and the visible list position stay put.
    for (time, delta, expected) in [
        (2, 60, Key::ScreenTimeout),
        (3, 60, Key::None),
        (4, 7200, Key::None),
    ] {
        assert_eq!(rig.display.touch(CX, CY - 90, true).dial_key(), Key::None);
        if app.wheel(delta, time) {
            rig.display.list_turned();
        }
        rig.render(&app.snapshot(time));
        assert_eq!(rig.display.touch(CX, CY - 90, false).dial_key(), expected);
    }
    assert_eq!(rig.key(CX, CY - 90), Key::ScreenTimeout);
}

fn outlet_links(rig: &mut Rig<'_>, folder: &Path) {
    let local = folder.join(settings::LOCAL);
    let backup = folder.join(settings::PREVIOUS);
    let mut doc = json!({"home_assistant":{
        "subwoofers":["switch.observer"],
        "switches":{"old":{"entity_id":"switch.retired"}},
        "switch_options":[{"label":"Rack","entity_id":"switch.private_left"},{"label":"Rack","entity_id":"switch.private_right"}]
    }});
    settings::write(folder, &doc, Some((*factory().wheel).clone())).unwrap();
    let load = || {
        let doc = settings::wheel(&local).unwrap();
        let cfg = settings::parse(&doc).unwrap();
        OutletCatalog::read(&doc, &cfg, &local)
    };
    let mut app = App::new(&Launch::parse(&[]).unwrap(), &local, Offline, 0).unwrap();
    let mut now = 0;
    let send = |app: &mut App<Offline>, now: &mut u64, key| {
        *now += 1;
        app.tap(Tap::Key(key), *now);
    };
    let mut tap = |app: &mut App<Offline>, now: &mut u64, y, expected| {
        rig.render(&app.snapshot(*now));
        let key = rig.key(CX, CY + y);
        assert_eq!(key, expected, "outlet row at {y}, time {now}");
        send(app, now, key);
    };
    send(&mut app, &mut now, Key::Settings);
    send(&mut app, &mut now, Key::Switches);
    tap(&mut app, &mut now, -90, Key::Row1);
    tap(&mut app, &mut now, -90, Key::Row1);
    let rows = &app.snapshot(now).face.menu.rows;
    assert!(rows[0].title == "#1  Rack" && rows[1].title == "#2  Rack");
    tap(&mut app, &mut now, -30, Key::Row2);
    assert_eq!(settings::read(&local).unwrap(), doc);
    tap(&mut app, &mut now, 30, Key::Row3);
    doc["home_assistant"]["switches"]["sub_a"]["entity_id"] = json!("switch.private_right");
    assert_eq!(settings::read(&local).unwrap(), doc);
    assert_eq!(
        app.snapshot(now).face.menu.rows[0].note,
        "Switch state  /  Link saved"
    );
    assert_eq!(load().unwrap().assigned[0], Some(1));
    assert!(
        !wheel::shareable(&settings::wheel(&local).unwrap())
            .unwrap()
            .contains("home_assistant")
    );
    tap(&mut app, &mut now, -90, Key::Row1);
    tap(&mut app, &mut now, -30, Key::Row2);
    let mut edited = doc.clone();
    edited["home_assistant"]["switches"]["sub_b"]["entity_id"] = json!("switch.private_left");
    settings::write(folder, &edited, None).unwrap();
    tap(&mut app, &mut now, 30, Key::Row3);
    assert_eq!(
        app.snapshot(now).face.menu.rows[2].title,
        "Save failed. Retry"
    );
    assert_eq!(settings::read(&local).unwrap(), edited);
    doc["home_assistant"]["player"] = json!("media_player.keep_this_edit");
    settings::write(folder, &doc, None).unwrap();
    tap(&mut app, &mut now, 30, Key::Row3);
    doc["home_assistant"]["switches"]["sub_a"]["entity_id"] = json!("switch.private_left");
    assert_eq!(settings::read(&local).unwrap(), doc);
    assert_eq!(app.snapshot(now).face.menu.rows[0].title, "#1  Rack");

    // Reset in the still-open window. A valid link remains editable.
    tap(&mut app, &mut now, 178, Key::Back);
    tap(&mut app, &mut now, 178, Key::Back);
    now += 1;
    app.turn(-20, now);
    tap(&mut app, &mut now, 90, Key::RestoreDefaults);
    tap(&mut app, &mut now, 30, Key::ConfirmDefaults);
    assert_eq!(app.snapshot(now).face.view, View::Home);
    send(&mut app, &mut now, Key::Settings);
    send(&mut app, &mut now, Key::Switches);
    tap(&mut app, &mut now, -90, Key::Row1);
    assert_eq!(app.snapshot(now).face.menu.rows[0].title, "#1  Rack");
    tap(&mut app, &mut now, -90, Key::Row1);
    tap(&mut app, &mut now, -90, Key::Row1);
    tap(&mut app, &mut now, 30, Key::Row3);
    wheel::remove(&mut doc["home_assistant"]["switches"], "sub_a");
    assert_eq!(settings::read(&local).unwrap(), doc);
    assert_eq!(settings::read(&backup).unwrap(), *factory().wheel);
    assert_eq!(app.snapshot(now).face.menu.rows[0].title, "Link outlet");

    let mut catalog = load().unwrap();
    let choices = doc["home_assistant"]["switch_options"]
        .as_array_mut()
        .unwrap();
    choices.swap(0, 1);
    settings::write(folder, &doc, None).unwrap();
    assert!(catalog.save(0, Some(0)).is_err());
    assert_eq!(settings::read(&local).unwrap(), doc);
    doc["home_assistant"]["switch_options"][0] = doc["home_assistant"]["switch_options"][1].clone();
    settings::write(folder, &doc, None).unwrap();
    assert!(load().is_err());
    let app = App::new(&Launch::parse(&[]).unwrap(), &local, Offline, 0).unwrap();
    assert_eq!(app.snapshot(0).face.view, View::Home);
    let mut app = app;
    send(&mut app, &mut now, Key::Settings);
    send(&mut app, &mut now, Key::Switches);
    assert_eq!(
        app.snapshot(now).face.menu.rows[0].note,
        "sub_a  /  Check links"
    );
}

fn keypad(rig: &mut Rig<'_>) {
    let doc = Json::parse(include_bytes!(
        "../../../../../docs/examples/shield-keypad.json"
    ))
    .unwrap();
    let mut room = dial(&doc);
    assert_eq!(room.cfg.pages.write()["keypad"], doc["pages"]["keypad"]);
    let mut now = 0;
    press(rig, &mut room, &mut now, 0, -178, Key::PlayerKeypad);
    assert!(room.face.view == View::Keypad);
    press(rig, &mut room, &mut now, 112, -94, Key::Next);
    press(rig, &mut room, &mut now, -112, -94, Key::Previous);
    press(rig, &mut room, &mut now, 0, 178, Key::Play);
    assert!(!room.run.host.playing(now));
    press(rig, &mut room, &mut now, -112, 94, Key::NavBack);
    press(rig, &mut room, &mut now, 112, 94, Key::NavHome);
    assert!(room.face.view == View::Keypad);
    press(rig, &mut room, &mut now, 0, -178, Key::Home);
    assert!(room.face.view != View::Keypad && !room.run.host.playing(now));

    press(rig, &mut room, &mut now, 0, -178, Key::PlayerKeypad);
    now += 1;
    room.room_event("i", now);
    room.tick(now);
    assert!(room.face.view != View::Keypad);
    press(rig, &mut room, &mut now, 0, -178, Key::None);
    for _ in 0..4 {
        now += 125;
        room.tick(now);
    }
    assert!(scenes::player(&room, now) == Scene::Disc);
    press(rig, &mut room, &mut now, 0, -178, Key::None); // Valid Blu-ray playback cannot enable a Shield control.
    now += 1;
    room.press(Key::PlayerKeypad, now);
    assert!(room.face.view != View::Keypad);

    let mut frame = room.snapshot(now);
    frame.face.view = View::Keypad;
    frame.face.controls.navigation = true;
    frame.face.controls.playback = false;
    rig.render(&frame);
    assert!(rig.key(CX + 112, CY - 94) == Key::None);
    assert!(rig.key(CX - 112, CY + 94) == Key::NavBack);

    // This layout moved both chapter keys to the top row. Availability
    // follows the assigned action even when the player has no toggle.
    frame.face.controls.playback = true;
    frame.face.player_filter.block(Key::Next);
    frame.face.player_filter.block(Key::Play);
    rig.render(&frame);
    assert!(rig.key(CX + 112, CY - 94) == Key::None);
    assert!(rig.key(CX - 112, CY - 94) == Key::Previous);
    assert!(rig.key(CX, CY + 178) == Key::None);
    Arc::make_mut(&mut frame.face.pages).keypad.transport = Key::PauseOnly;
    rig.render(&frame);
    assert!(rig.key(CX, CY + 178) == Key::PauseOnly);
}

fn equipment(rig: &mut Rig<'_>, mut doc: Json) {
    wheel::remove(&mut doc, "denon");
    let home = &mut doc["pages"]["home"];
    home["right"] = json!({"device":"denon","action":"compression","value":"medium"});
    home["left"] = json!({"device":"denon","action":"compression","value":"off","label":"Movie"});
    let mut room = dial(&doc);
    let frame = room.snapshot(0);
    assert!(frame.face.pages.home.labels[1] == "Medium");
    assert!(frame.face.pages.home.labels[3] == "Movie");
    rig.render(&frame);
    assert!(rig.key(CX + 178, CY) == Key::EquipmentRight);
    assert!(rig.key(CX - 178, CY) == Key::EquipmentLeft);
    assert!(rig.key(CX, CY + 178) == Key::Scenes);
    room.room_event("n", 1);
    room.tick(1);
    rig.render(&room.snapshot(1));
    assert!(rig.key(CX + 178, CY) == Key::None);
    assert!(rig.key(CX - 178, CY) == Key::None);
}
fn center(rig: &mut Rig<'_>, mut doc: Json) {
    doc["pages"] = json!({"home":{"center":"pause"},"scenes":{"center":"none"}});
    let mut room = dial(&doc);
    rig.render(&room.snapshot(0));
    for now in [1, 2] {
        let key = rig.key(CX, CY);
        assert!(key == Key::PauseOnly);
        room.press(key, now);
    }
    assert!(!room.snapshot(2).face.playing);
    room.press(Key::Scenes, 3);
    rig.render(&room.snapshot(3));
    assert!(rig.key(CX, CY) == Key::None);
}
pub fn check(rig: &mut Rig<'_>, doc: &Json) {
    exercise(rig, doc.clone());
    theme(rig, doc.clone());
    reset(rig, &scratch("reset").0, doc.clone());
    wheel_at_limit(rig, &scratch("wheel").0);
    outlet_links(rig, &scratch("outlets").0);
    center(rig, doc.clone());
    equipment(rig, doc.clone());
    keypad(rig);
    ir_buttons(rig, &scratch("buttons").0, doc.clone());
}
