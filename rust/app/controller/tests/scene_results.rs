//! These are actual controller polls. Only transport and elapsed time are supplied.
use avr_control::owned::{Reading, Zone};
use puck_config::{
    files::factory,
    roles::{Switch, Target},
};
use puck_controller::live::{
    Effects, Readings, SceneEvent, ScenePoll, SceneUpdate, Scenes, TvReading,
};
use puck_dial::model::Key;
use puck_room::{Power, Receipt, State, Status};
use std::sync::Arc;

fn controller(optional: bool) -> Scenes {
    let mut cfg = (*factory().model).clone();
    cfg.timeout = 250;
    cfg.max_attempts = 1;
    for t in &mut cfg.targets[1..] {
        t.audio = Default::default();
        t.switches = Default::default();
    }
    if optional {
        cfg.targets[1].switches.after_route.push(Target {
            slot: 0,
            required: false,
            on: true,
            ..Default::default()
        });
    }
    Scenes::new(cfg.into())
}

fn denon(input: &str) -> Arc<Reading> {
    Arc::new(Reading {
        zone: Zone {
            power: avr_control::Power::On,
            input: input.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn tv() -> TvReading<'static> {
    TvReading {
        on: Some(true),
        ..Default::default()
    }
}

fn observe(s: &mut Scenes, input: &str, at: u64, source: u32) -> ScenePoll {
    observe_room(s, input, at, source, &State::default(), None)
}

fn observe_room(
    s: &mut Scenes,
    input: &str,
    at: u64,
    source: u32,
    switches: &State,
    shield: Option<bool>,
) -> ScenePoll {
    let count = s.host.cfg.switches().len();
    let r = denon(input);
    let mut readings = Readings {
        receiver: Some(&r),
        tv: tv(),
        ..Default::default()
    };
    readings.shield.on = shield;
    let sample = || {
        let mut p = ScenePoll {
            denon: at,
            receiver: true,
            tv: at,
            television: true,
            tv_power: true,
            switches: vec![1; count],
            ..Default::default()
        };
        p.sources.receiver = source;
        p
    };
    s.track(sample(), readings, switches, true, at);
    s.follow(
        readings,
        &readings.tv.source(),
        switches,
        at,
        &mut Effects::default(),
    );
    sample()
}

fn event(s: &mut Scenes, input: &str, at: u64, run: u64, kind: SceneUpdate) -> Effects {
    let mut effects = Effects::default();
    s.update(
        &SceneEvent { run, kind },
        Some(&denon(input)),
        tv(),
        &State::default(),
        at,
        &mut effects,
    );
    effects
}

fn poll(s: &mut Scenes, input: &str, at: u64) -> Effects {
    let sample = observe(s, input, at, 1);
    event(
        s,
        input,
        at,
        s.host.progress().run,
        SceneUpdate::Poll(sample),
    )
}

#[test]
fn shield_reports_belong_to_the_completed_route_and_never_request_a_wake() {
    let mut s = controller(false);
    for (at, on, power) in [
        (10, Some(true), "on"),
        (30, Some(false), "off"),
        (50, None, "unknown"),
    ] {
        s.select(Key::Scene2, at);
        let sample = observe_room(&mut s, "MPLAY", at + 2, 1, &State::default(), on);
        let run = s.host.progress().run;
        let out = event(&mut s, "MPLAY", at + 2, run, SceneUpdate::Poll(sample));
        assert!(out.scene_action.is_none());
        let result = s.results(at + 2);
        assert_eq!(result[0]["state"], "confirmed");
        assert_eq!(result[0]["shieldAtFinish"], power);
    }
    observe(&mut s, "BD", 60, 1);
    let cards = s.results(60);
    assert_eq!(cards[0]["shieldAtFinish"], "unknown");
    assert_eq!(cards[1]["shieldAtFinish"], "off");
    s.select(Key::Scene1, 70);
    poll(&mut s, "BD", 80);
    assert_eq!(s.results(80)[0]["label"], "Blu-ray");
    assert!(s.results(80)[0].get("shieldAtFinish").is_none());
}

#[test]
fn later_observations_need_the_same_session_and_cannot_replay_a_control() {
    let mut s = controller(false);
    s.select(Key::Scene1, 10);
    assert!(poll(&mut s, "BD", 20).scene_action.is_none());
    assert_eq!(s.host.progress().status, Status::Confirmed);
    assert_eq!(s.results(20)[0]["comparison"]["state"], "waiting");
    observe(&mut s, "BD", 50, 1);
    assert_eq!(s.results(50)[0]["comparison"]["state"], "matches");
    observe(&mut s, "MPLAY", 100, 1);
    let latest = &s.results(110)[0];
    assert_eq!(latest["state"], "confirmed");
    assert_eq!(latest["comparison"]["state"], "changed");
    assert!(!latest.to_string().contains("CEC"));
    assert_eq!(s.host.progress().status, Status::Following);
    assert_eq!(s.results(5100)[0]["comparison"]["state"], "stale");
    s.track(
        ScenePoll {
            sources: puck_controller::live::Sources {
                receiver: 1,
                ..Default::default()
            },
            ..Default::default()
        },
        Readings::default(),
        &State::default(),
        true,
        5200,
    );
    assert_eq!(s.results(5200)[0]["comparison"]["state"], "missing");
    observe(&mut s, "MPLAY", 5300, 2);
    assert_eq!(s.results(5300)[0]["comparison"]["state"], "session");
    assert_eq!(s.host.progress().ticket, 0);
    assert!(controller(false).results(1).as_array().unwrap().is_empty());
}

#[test]
fn replacement_cancellation_and_late_ack_leave_distinct_bounded_results() {
    let mut s = controller(false);
    s.select(Key::Scene1, 10);
    assert!(poll(&mut s, "MPLAY", 20).scene_action.is_some());
    let issued = s.host.progress();
    s.select(Key::Scene2, 25);
    assert_eq!(s.results(25)[0]["state"], "replaced");
    assert_eq!(s.results(25)[0]["unconfirmed"], "Denon input");
    s.select(Key::CancelScene, 30);
    let before = s.results(31);
    assert_eq!(before[0]["state"], "cancelled");
    assert_eq!(before[1]["state"], "replaced");
    let receipt = SceneUpdate::Delivered {
        ticket: issued.ticket,
        receipt: Receipt::Sent,
    };
    assert!(
        event(&mut s, "BD", 31, issued.run, receipt)
            .scene_action
            .is_none()
    );
    assert_eq!(before, s.results(31));
    for i in 4..20 {
        s.select(Key::Scene1, 10 * i);
        s.select(Key::CancelScene, 10 * i + 1);
    }
    assert_eq!(s.results(250).as_array().unwrap().len(), 2);
}

#[test]
fn a_missing_reply_is_not_success_and_an_optional_skip_is_not_a_required_failure() {
    let mut s = controller(false);
    s.select(Key::Scene1, 10);
    assert!(poll(&mut s, "MPLAY", 20).scene_action.is_some());
    let issued = s.host.progress();
    let receipt = SceneUpdate::Delivered {
        ticket: issued.ticket,
        receipt: Receipt::Uncertain,
    };
    event(&mut s, "MPLAY", 25, issued.run, receipt);
    event(&mut s, "MPLAY", 30, issued.run, SceneUpdate::Disconnected);
    let result = s.results(30);
    assert_eq!(result[0]["state"], "uncertain");
    assert_eq!(result[0]["reason"], "Connection lost");
    assert_eq!(result[0]["unconfirmed"], "Denon input");
    let mut s = controller(true);
    s.select(Key::Scene1, 10);
    for at in [20, 280, 300, 560] {
        if s.pending() {
            assert!(poll(&mut s, "BD", at).scene_action.is_none());
        }
    }
    assert_eq!(s.host.progress().status, Status::Confirmed);
    let result = s.results(600);
    assert_eq!(result[0]["state"], "partial");
    assert_eq!(result[0]["skipped"][0], "Plug A");
    assert_eq!(result[0]["matchedCount"], 3);
}

fn switch_poll(s: &mut Scenes, at: u64, first: Option<Power>) {
    let mut state = State::default();
    if let Some(value) = first {
        state.switches.resize(1, Default::default());
        state.switches[0].record(value, at, at);
    }
    let sample = observe_room(s, "BD", at, 1, &state, None);
    let mut effects = Effects::default();
    s.update(
        &SceneEvent {
            run: s.host.progress().run,
            kind: SceneUpdate::Poll(sample),
        },
        Some(&denon("BD")),
        tv(),
        &state,
        at,
        &mut effects,
    );
    assert!(effects.scene_action.is_none());
}

#[test]
fn the_result_limits_example_labels_without_forgetting_later_skips() {
    let mut s = controller(false);
    let mut cfg = (*s.host.cfg).clone();
    cfg.plan.roles.switches.clear();
    cfg.plan.before_power_change.clear();
    for slot in 0..10 {
        cfg.plan.roles.switches.push(Switch {
            id: format!("lamp_{slot}"),
            label: format!("Lamp {slot}"),
            guarded: false,
        });
        cfg.targets[1].switches.after_route.push(Target {
            slot,
            on: true,
            ..Default::default()
        });
    }
    s.install(cfg.into());
    s.select(Key::Scene1, 10);
    for i in 0..10 {
        switch_poll(&mut s, 20 + 260 * i, None);
        switch_poll(&mut s, 270 + 260 * i, None);
    }
    switch_poll(&mut s, 2620, None);
    assert_eq!(s.host.progress().status, Status::Confirmed);
    switch_poll(&mut s, 2650, None);
    let result = s.results(2650);
    assert_eq!(result[0]["state"], "partial");
    assert_eq!(result[0]["skipped"].as_array().unwrap().len(), 8);
    assert_eq!(result[0]["skipped"][7], "Lamp 7");
    assert_eq!(result[0]["comparison"]["state"], "matches");
    assert_eq!(result[0]["skippedCount"], 10);
}

#[test]
fn a_skip_before_routing_cannot_hide_a_later_change_to_the_same_switch() {
    for required in [true, false] {
        let mut s = controller(false);
        let mut cfg = (*s.host.cfg).clone();
        cfg.plan.before_power_change.clear();
        cfg.plan.roles.switches[0].guarded = false;
        let tasks = &mut cfg.targets[1].switches;
        let lamp = Target {
            on: true,
            ..Default::default()
        };
        tasks.before.push(lamp);
        tasks.after_route.push(Target { required, ..lamp });
        s.install(cfg.into());
        s.select(Key::Scene1, 10);
        switch_poll(&mut s, 20, None);
        switch_poll(&mut s, 280, None);
        switch_poll(&mut s, 300, Some(Power::On));
        assert_eq!(s.host.progress().status, Status::Confirmed);
        switch_poll(&mut s, 340, Some(Power::Off));
        let result = s.results(340);
        assert_eq!(result[0]["state"], "partial");
        assert_eq!(result[0]["comparison"]["state"], "changed");
        assert_eq!(result[0]["matchedCount"], 4);
        assert_eq!(result[0]["skippedCount"], 1);
    }
}

#[test]
fn skipping_both_phases_leaves_no_final_switch_claim() {
    let mut s = controller(true);
    let mut cfg = (*s.host.cfg).clone();
    cfg.plan.before_power_change.clear();
    cfg.plan.roles.switches[0].guarded = false;
    let tasks = &mut cfg.targets[1].switches;
    tasks.before.push(tasks.after_route[0]);
    s.install(cfg.into());
    s.select(Key::Scene1, 10);
    for at in [20, 280, 300, 560, 590] {
        switch_poll(&mut s, at, None);
    }
    assert_eq!(s.host.progress().status, Status::Confirmed);
    switch_poll(&mut s, 650, Some(Power::Off));
    let result = s.results(650);
    assert_eq!(result[0]["state"], "partial");
    assert_eq!(result[0]["comparison"]["state"], "matches");
    assert_eq!(result[0]["skippedCount"], 2);
    assert_eq!(result[0]["skipped"][0], "Plug A (before route)");
    assert_eq!(result[0]["skipped"][1], "Plug A (after route)");
}

#[test]
fn an_all_optional_scene_without_evidence_never_says_ready() {
    use puck_dial::model::{Face, View};
    let mut s = controller(true);
    let mut cfg = (*s.host.cfg).clone();
    cfg.plan.before_power_change.clear();
    cfg.plan.roles.switches[0].guarded = false;
    let target = &mut cfg.targets[1];
    target.receiver = Power::Unknown;
    target.tv = Power::Unknown;
    target.input.clear();
    s.install(cfg.into());
    s.select(Key::Scene1, 10);
    for at in [20, 280, 300] {
        switch_poll(&mut s, at, None);
    }
    assert_eq!(s.host.progress().status, Status::Confirmed);
    let result = s.results(320);
    let card = &result[0];
    assert_eq!(card["matchedCount"], 0);
    assert_eq!(card["skippedCount"], 1);
    assert_eq!(card["reason"], "All steps skipped");
    assert!(card.get("comparison").is_none());
    let mut face = Face {
        view: View::Home,
        ..Default::default()
    };
    let mut delay = 0;
    let report = s.show(&mut face, 320, &mut delay);
    assert_eq!(report.hint, "All steps skipped");
    assert_eq!(face.notice, report.hint);
    assert!(delay > 0 && face.warning);
    s.select(Key::Scene2, 400);
    assert!(s.show(&mut face, 400, &mut delay).hint.is_empty());
}
