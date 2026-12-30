#![cfg(feature = "graphics")]
use puck_policy::{
    assistant::Observation,
    dial::browser::Action,
    model::{NetworkInfo, Settings, View},
};
use puck_product::{
    config::{files::factory, settings},
    desktop::replay::{Turn, sample},
    live::*,
    lvgl::{Metrics, Runtime, Screen, Widget},
    prelude::*,
    room::{Power, State},
};

#[test]
fn switch_evidence() {
    let mut c = (*factory().model).clone();
    let mut s = State::default();
    let mut feed = SwitchFeedback::default();
    for start in [100, 3100] {
        feed.accept(
            &c,
            &[Observation {
                source: 2,
                started: start,
                received: start + 10,
                slot: 0,
                power: Power::On,
            }],
            2,
            start + 10,
        );
        feed.bind(&mut s, &c);
    }
    assert_eq!(s.outlet(0).at(5100), Power::On);
    c.plan.roles.switches.swap(0, 1);
    feed.bind(&mut s, &c);
    assert_eq!(s.outlet(0).at(5100), Power::Unknown);
    assert_eq!(s.outlet(1).at(5100), Power::On);
    assert_eq!(s.outlet(1).at(8100), Power::Unknown);
    feed.accept(&c, &[], 0, 5200);
    feed.bind(&mut s, &c);
    assert_eq!(s.outlet(1).at(5200), Power::Unknown);
}
struct Panel<'a> {
    widget: Widget,
    d: Dial,
    screen: Screen<'a>,
    pixels: Vec<u8>,
    commands: Json,
}
impl Panel<'_> {
    #[track_caller]
    fn check(&mut self, name: &str, data: Json, draw: bool, cue: bool) -> Json {
        self.screen.reset(false);
        let reply = Turn::new(&data).run(&mut self.d, &mut self.widget, None);
        self.screen.refresh();
        let stats = self.screen.stats();
        let pixels = self.screen.pixels();
        let changed = *pixels != self.pixels[..];
        let web = reply["commands"] != self.commands;
        let n = u32::from(draw);
        assert_eq!(
            (stats.requests, stats.bands, changed, web),
            (n, n, draw, draw && !cue),
            "{name} {}",
            reply["page"]
        );
        self.pixels.copy_from_slice(&pixels);
        self.commands = reply["commands"].clone();
        reply
    }
    #[track_caller]
    fn transition(&mut self, name: &str, x: i32, y: i32, page: &str) {
        for down in [true, false] {
            self.screen.send(x, y, down);
            self.screen.refresh();
            assert!(
                *self.screen.pixels() == self.pixels[..],
                "{name} painted an intermediate page before the room tick"
            );
        }
        let reply = self.check(name, json!({"readings":{}}), true, false);
        assert_eq!(reply["page"], page);
        assert!(!reply.contains("action"));
    }
}
#[test]
fn redraw_and_rebind() {
    let runtime = Runtime::init();
    let screen = Screen::panel(&runtime, 466);
    let d = Dial::new(Some(Box::new(|role| sample(role, "ok", "select"))), None);
    let widget = d.widget(None);
    let mut p = Panel {
        widget,
        d,
        screen,
        pixels: vec![0; 466 * 466 * 2],
        commands: Json::Null,
    };
    let poll = json!({"readings":{}});
    let wheel = factory().wheel.as_ref();
    p.check("Home", json!({"wheel":wheel,"readings":{}}), true, false);
    let empty = p.check("same Home", poll.clone(), false, false)["commands"].clone();
    let ready = json!({"readings":{"denon":{"on":true,"input":"BD","db":-40,"muted":true}}});
    p.check("receiver available", ready.clone(), true, false);
    let proof = p.d.players.receiver.clone().unwrap();
    p.check("receiver reused", ready, false, false);
    p.check(
        "partial reading",
        json!({"readings":{"denon":{"on":true,"input":"BD"}}}),
        true,
        false,
    );
    assert!(p.d.players.receiver.is_none());
    let removed = p.check("receiver removed", poll.clone(), true, false);
    assert!(
        proof.zone.db == Some(-40.) && proof.zone.input == "BD" && p.d.players.receiver.is_none()
    );
    assert_eq!(removed["commands"], empty);
    let picker = json!({"gesture":"touch 307 75 307 75"});
    p.check("remote picker", picker.clone(), true, false);
    p.check("unchanged picker", poll.clone(), false, false);
    p.check("Settings", json!({"page":"settings"}), true, false);
    p.check("unchanged poll", poll.clone(), false, false);
    p.check("at top", json!({"gesture":"turn 1"}), false, false);
    p.check(
        "swipe",
        json!({"gesture":"touch 233 270 233 190"}),
        true,
        false,
    );
    p.check("same rows", poll.clone(), false, false);
    p.check("turn back", json!({"gesture":"turn 4"}), true, false);
    let tap = json!({"gesture":"touch 233 143 233 143"});
    p.check("timer tap", tap.clone(), true, false);
    p.check("after save", poll.clone(), false, false);
    p.check("pairing", json!({"page":"pairing"}), true, false);
    p.check("find", tap.clone(), true, false);
    let results =
        |id: &str| json!({"pairing":{"matches":[{"label":"Receiver","note":"Main zone","id":id}]}});
    p.check("first match", results("old"), true, false);
    let unpressed = p.pixels.clone();
    p.screen.send(233, 143, true);
    p.check("show local contact", poll.clone(), true, true);
    p.check("stationary hold", poll.clone(), false, false);
    p.check("remove on rebinding", results("replacement"), true, true);
    assert!(p.pixels == unpressed);
    p.screen.send(233, 143, false);
    p.check("no action on replaced release", poll.clone(), false, false);
    p.screen.send(233, 143, true);
    p.check("same label, new target", results("new"), false, false);
    p.screen.send(233, 143, false);
    p.check("release on replacement", poll.clone(), false, false);
    p.check("fresh tap", tap, true, false);
    assert_eq!(
        p.check(
            "confirm",
            json!({"gesture":"touch 233 203 233 203"}),
            true,
            false
        )["pair"]["id"],
        "new"
    );
    p.check("return Home", json!({"page":"home"}), true, false);
    p.check("picker", picker.clone(), true, false);
    p.transition("choose TV", 340, 133, "handset");
    p.transition("Back from TV", 137, 77, "home");
    let mut direct = wheel.clone();
    direct["pages"]["home"]["full_remote"] = json!({"action":"handset.open","role":"tv"});
    direct["pages"]["shortcuts"] =
        json!([{"mods":["ctrl"],"key":"b","bind":{"action":"page.back"}}]);
    p.check(
        "direct Home link",
        json!({"wheel":direct,"readings":{}}),
        true,
        false,
    );
    p.transition("direct TV", 307, 75, "handset");
    assert_eq!(
        p.check(
            "Back shortcut",
            json!({"usage":5,"modifier":"ctrl","shift":false}),
            true,
            false
        )["page"],
        "home"
    );
    let (mut home, mut stable, mut panel) = (
        Publication::default(),
        Publication::default(),
        Publication::default(),
    );
    let idle = Turn::new(&poll).run(&mut p.d, &mut p.widget, Some(&mut home));
    Turn::new(&poll).run(&mut p.d, &mut p.widget, Some(&mut stable));
    stable.notice = 1200;
    assert!(idle.is_null() && home.same_controls(&stable));
    let opened = Turn::new(&picker).run(&mut p.d, &mut p.widget, Some(&mut panel));
    let (mut first, mut second) = (Json::Null, Json::Null);
    home.write(&mut first, true);
    panel.write(&mut second, true);
    assert!(!home.same_controls(&panel) && !opened.contains("page") && !opened.contains("action"));
    assert!(
        first["page"] == "home" && !first.contains("panel_role") && first["shortcuts"].enabled()
    );
    assert!(
        second["page"] == "handset"
            && second["panel_role"] == "tv"
            && !second.contains("notice_ms")
            && second["navigationKeys"].is_array()
    );
    let a = Settings {
        dark_after: 3000,
        ..Default::default()
    };
    let mut b = Settings {
        dark_after: 3999,
        ..Default::default()
    };
    assert!(settings::same(&a, &b) && settings::write(&a) == settings::write(&b));
    b.sleep_after += 60000;
    assert!(!settings::same(&a, &b) && settings::write(&a) != settings::write(&b));
    let station = NetworkInfo {
        ssid: "lab".into(),
        ip: "192.0.2.3".into(),
        webmin: "https://puck.local".into(),
        bars: 3,
        ..Default::default()
    };
    p.d.update(
        &Facts {
            network: Some(&station),
            input: Some(Action::Page(View::Network)),
            ..Default::default()
        },
        false,
        None,
        Some(&Metrics),
    )
    .unwrap();
    let serial = p.d.presenter.borrow().serial();
    assert!(p.d.login_slot().is_some());
    p.d.update(&Facts::default(), false, None, Some(&Metrics))
        .unwrap();
    assert!(p.d.login_slot().is_some() && p.d.presenter.borrow().serial() == serial);
    let lost = NetworkInfo {
        hint: "Waiting for Wi-Fi".into(),
        ..Default::default()
    };
    p.d.update(
        &Facts {
            network: Some(&lost),
            ..Default::default()
        },
        false,
        None,
        Some(&Metrics),
    )
    .unwrap();
    assert!(p.d.login_slot().is_none() && p.d.presenter.borrow().serial() != serial);
}
