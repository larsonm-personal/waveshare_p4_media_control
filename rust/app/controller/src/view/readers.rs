//! Verify snapshot lifetimes with the headless presenter. No LVGL or
//! board fixtures are required to simulate a stalled HTTPS reader.
use super::{History, Payload, Reply, Snapshots};
use crate::{live, prelude::*};
use puck_dial::model::Face;
use puck_panel::{Fonts, Presenter, ViewerFrame};
use puck_policy::room::View;
use std::{ffi::CStr, sync::Arc};

struct Mono;
impl Fonts for Mono {
    fn width(&self, _: u32, _: i32, s: &CStr) -> i32 {
        s.to_bytes().len() as i32 * 8
    }
    fn supports(&self, _: u32, _: char) -> bool {
        true
    }
    fn height(&self, font: u32) -> i32 {
        font as i32 + 2
    }
}

fn picture(title: &str) -> Arc<ViewerFrame> {
    let mut presenter = Presenter::default();
    let face = Face {
        source: title.into(),
        ..Face::default()
    };
    assert!(presenter.record(&face, None, &Mono).unwrap());
    presenter.prepare_viewer(&Mono);
    presenter.capture_viewer().unwrap()
}

fn dial(payload: Payload) -> Json {
    let Payload::Dial(body) = payload else {
        panic!("expected a published dial")
    };
    let data = Json::parse(body.bytes).unwrap();
    assert_eq!(data["dial"]["serial"], body.serial);
    data
}

fn data(reply: Reply) -> Json {
    let Payload::Data(data) = reply.finish().unwrap() else {
        panic!("expected JSON")
    };
    data
}

#[test]
fn cached_commands_never_cache_a_viewers_controls_or_pairing_permission() {
    let mut snapshots = Snapshots::default();
    let mut frame = live::Publication {
        page: "home",
        ..Default::default()
    };
    let mut positions = live::Positions::default();
    positions.revise("old".into());
    let mut view = View {
        controls: 7,
        serial: 8,
        picture: 9,
    };
    let first = snapshots
        .dial(
            &frame,
            view,
            None,
            false,
            || positions.snapshot(),
            || Some(picture("Old")),
        )
        .unwrap();
    frame.page = "pairing";
    positions.revise("new".into());
    snapshots.invalidate_controls();
    view.controls += 1;
    view.serial += 1;
    let second = snapshots
        .dial(
            &frame,
            view,
            Some(8),
            true,
            || positions.snapshot(),
            || panic!("already captured"),
        )
        .unwrap();
    let new = dial(second.finish().unwrap());
    let old = dial(first.finish_with(|_| panic!("already encoded")).unwrap());
    // The dial response is independent of boot-local recovery records.
    // Both fresh and cached readers receive only controls and pairing.
    for response in [&new, &old] {
        assert_eq!(response.fields().count(), 2);
        assert!(!response["dial"].contains("recovery"));
        assert!(!response["dial"].contains("history"));
    }
    assert_eq!(new["dial"]["commands"], old["dial"]["commands"]);
    assert_eq!(new["pairing"], true);
    assert_eq!(old["pairing"], false);
    assert_eq!(new["dial"]["page"], "pairing");
    assert_eq!(old["dial"]["page"], "home");
    assert_eq!(new["dial"]["version"], "8");
    assert_eq!(old["dial"]["version"], "7");
    assert_eq!(new["dial"]["handsets"]["revision"], "new");
    assert_eq!(old["dial"]["handsets"]["revision"], "old");
    let unchanged = snapshots
        .dial(
            &frame,
            view,
            Some(9),
            true,
            || panic!("already current"),
            || panic!("already current"),
        )
        .unwrap();
    assert!(matches!(unchanged.finish().unwrap(), Payload::Unchanged));
}

#[test]
fn a_delayed_reader_retains_its_picture_across_replacement() {
    let old = picture("Old");
    let new = picture("New");
    let retired = Arc::downgrade(&old);
    let mut snapshots = Snapshots::default();
    let view = View {
        controls: 1,
        serial: 2,
        picture: 1,
    };
    let first = snapshots
        .response(json!({"dial":{"paint":1, "serial":2}}), view, || Some(old))
        .unwrap();
    let view = View {
        serial: 3,
        picture: 2,
        ..view
    };
    let next = snapshots
        .response(json!({"dial":{"paint":2, "serial":3}}), view, || Some(new))
        .unwrap();
    let latest = dial(next.finish().unwrap());
    assert!(retired.upgrade().is_some());
    let previous = dial(first.finish().unwrap());
    assert!(retired.upgrade().is_none());
    assert_ne!(previous["dial"]["commands"], latest["dial"]["commands"]);
    assert_eq!(previous["dial"]["serial"], 2);
    assert_eq!(latest["dial"]["serial"], 3);
}

#[test]
fn a_missing_capture_stale_header_or_bad_response_cannot_poison_the_cache() {
    let mut snapshots = Snapshots::default();
    let view = View {
        controls: 1,
        serial: 2,
        picture: 1,
    };
    let ack = json!({"dial":{"serial":2,"version":"1"}});
    assert_eq!(
        data(
            snapshots
                .response(ack.clone(), view, || panic!("ack only"))
                .unwrap()
        ),
        ack
    );
    for stale in [
        json!({"dial":{"paint":1, "serial":1}}),
        json!({"dial":{"paint":2, "serial":2}}),
    ] {
        assert!(snapshots.response(stale, view, || panic!("stale")).is_err());
    }
    let valid = json!({"dial":{"paint":1, "serial":2}});
    assert!(snapshots.response(valid.clone(), view, || None).is_err());
    let bad = json!({"dial":{"paint":1, "serial":2, "commands":[]}});
    let failed = snapshots
        .response(bad, view, || Some(picture("First")))
        .unwrap();
    assert!(failed.finish().is_err());
    let changed = View {
        picture: 2,
        serial: 3,
        ..view
    };
    assert!(
        snapshots
            .response(json!({"dial":{"paint":2, "serial":3}}), changed, || None)
            .is_err()
    );
    let retry = snapshots
        .response(valid, view, || panic!("old picture still current"))
        .unwrap();
    let ok = dial(
        retry
            .finish_with(|_| panic!("old drawing is valid"))
            .unwrap(),
    );
    assert!(ok["dial"]["commands"].is_array());
}

#[test]
fn scene_history_is_bounded_and_a_reader_keeps_the_original_order() {
    let mut history = History::default();
    let update = live::Effects {
        scene_change: Some(live::SceneChange {
            subject: "tv",
            observed: "on",
            outlet: 0,
        }),
        scene_action: Some(live::Order::ReceiverPower(true)),
        ..Default::default()
    };
    assert!(history.is_empty());
    history.record(&update, 10);
    let early = history.reply();
    for i in 1..50 {
        history.record(&update, 10 + i);
    }
    assert_eq!(history.len(), 96);
    let late = data(history.reply());
    assert_eq!(late["dropped"], 4);
    assert_eq!(late["events"][0]["ms"], 12);
    assert_eq!(late["events"][95]["ms"], 59);
    let initial = data(early);
    assert_eq!(initial["dropped"], 0);
    assert_eq!(initial["events"].as_array().unwrap().len(), 2);
    assert_eq!(initial["events"][0]["event"], "scene_change");
    assert_eq!(initial["events"][0]["data"]["subject"], "tv");
    assert_eq!(initial["events"][1]["event"], "scene_action");
    assert_eq!(initial["events"][1]["ms"], 10);
}
