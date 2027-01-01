use super::*;

fn stock() -> Config {
    config(2, 3000, 4000, 3)
}
fn off() -> SceneTarget {
    let mut target = SceneTarget {
        receiver: Off,
        tv: Off,
        ..Default::default()
    };
    target.switches.before = stock().plan.before_power_change;
    target
}
fn movie(delay: u32) -> SceneTarget {
    let mut target = SceneTarget {
        receiver: On,
        tv: On,
        input: "HDMI1".into(),
        ..Default::default()
    };
    target.switches.after_route = (0..2)
        .map(|slot| outlet(slot, true, true, delay, 1))
        .collect();
    target
}
fn video() -> SceneTarget {
    movie(3000)
}
fn music() -> SceneTarget {
    SceneTarget {
        tv: Off,
        input: "AUX".into(),
        ..video()
    }
}
fn pending_b() -> Command {
    Command::Outlet(puck_room::OutletCommand::new(1, false))
}

fn is_outlet(d: Decision, slot: u8) -> bool {
    d.command.outlet().is_some_and(|o| o.slot == slot)
}
fn sends_outlet(d: Decision, slot: u8, power: Power) -> bool {
    is_outlet(d, slot) && sends(d, Device::Outlet, power)
}
fn sends(d: Decision, device: Device, power: Power) -> bool {
    d.phase == Phase::Send && d.command.device() == device && d.command.power() == power
}

fn read(state: &mut State, now: u64, values: [Power; 4], input: &str) {
    let [receiver, tv, left, right] = values;
    state.receiver.record(receiver, now, now);
    state.tv.record(tv, now, now);
    state.switches[0].record(left, now, now);
    state.switches[1].record(right, now, now);
    state.input.record(input.into(), now, now);
}
fn first(target: &SceneTarget, seen: &State, now: u64, cfg: &Config) -> Decision {
    let mut worker = Planner::new(cfg.clone());
    worker.start(target, now, 0);
    worker.poll(seen, now, None, Command::default())
}

/// Reproduce a pending selection through public events when a case
/// branches. There is no way to duplicate a live controller or its tickets.
struct History {
    planner: Planner,
    selected: u64,
    settings: u32,
    polls: Vec<(State, u64, Option<AudioSetting>, Command)>,
}
impl History {
    fn new(cfg: Config) -> Self {
        Self {
            planner: Planner::new(cfg),
            selected: 0,
            settings: 0,
            polls: vec![],
        }
    }
    fn branch(&self) -> Self {
        let mut next = Self::new(self.planner.cfg.clone());
        next.start(&self.planner.target, self.selected, self.settings);
        for (s, t, a, w) in &self.polls {
            next.poll(s, *t, *a, *w);
        }
        next
    }
    fn start(&mut self, target: &SceneTarget, now: u64, settings: u32) {
        self.polls.clear();
        self.selected = now;
        self.settings = settings;
        self.planner.start(target, now, settings);
    }
    fn status(&self) -> Decision {
        self.planner.worker.current()
    }
    fn poll(
        &mut self,
        s: &State,
        now: u64,
        audio: Option<AudioSetting>,
        wait: Command,
    ) -> Decision {
        self.polls.push((s.clone(), now, audio, wait));
        self.planner.poll(s, now, audio, wait)
    }
    fn step(&mut self, s: &State, now: u64) -> Decision {
        self.poll(s, now, None, Command::default())
    }
    fn audio(&mut self, s: &State, now: u64, which: AudioSetting) -> Decision {
        self.poll(s, now, Some(which), Command::default())
    }
    fn waiting(&mut self, s: &State, now: u64, cmd: Command) -> Decision {
        self.poll(s, now, None, cmd)
    }
}

#[test]
fn tv_input_feedback() {
    let mut target = movie(0);
    target.tv_input = "HDMI2".into();
    let mut timing = config(0, 0, 4000, 3);
    timing.timeout = 500;
    timing.max_attempts = 2;
    let mut worker = History::new(timing);
    let mut state = readings();
    read(&mut state, 0, [On, On, On, On], "HDMI1");
    worker.start(&target, 0, 0);
    assert_eq!(worker.step(&state, 0).command.device(), Device::TvInput);
    state.tv_source.record(
        TvSource {
            input: "HDMI1".into(),
            app: false,
        },
        100,
        100,
    );
    assert_eq!(worker.step(&state, 100).phase, Phase::Missing);
    state.tv_source.record(
        TvSource {
            input: String::new(),
            app: true,
        },
        500,
        500,
    );
    assert_eq!(worker.step(&state, 500).attempt, 2);
    state.tv_source.record(
        TvSource {
            input: "HDMI2".into(),
            app: false,
        },
        750,
        750,
    );
    assert_eq!(worker.step(&state, 750).phase, Phase::Ready);

    // A matching but expired port cannot release the after-route task.
    read(&mut state, 5750, [On, On, Off, On], "HDMI1");
    worker.start(&target, 5750, 0);
    assert_eq!(
        worker.audio(&state, 5750, AudioSetting::Loudness).phase,
        Phase::Missing
    );
    assert_eq!(worker.step(&state, 6250).attempt, 2);
    assert_eq!(worker.step(&state, 6750).phase, Phase::Failed);
    assert_eq!(worker.status().command.device(), Device::TvInput);
    state.tv_source.record(
        TvSource {
            input: "HDMI2".into(),
            app: false,
        },
        6900,
        6900,
    );
    assert_eq!(worker.step(&state, 6900).phase, Phase::Failed);
    worker.start(&target, 7000, 0);
    assert!(sends_outlet(worker.step(&state, 7000), 0, On));
}

#[test]
fn startup() {
    let mut s = readings();
    assert_eq!(first(&video(), &s, 0, &stock()).phase, Phase::Missing);
    read(&mut s, 1, [Unknown, On, On, On], "HDMI1");
    assert_eq!(first(&video(), &s, 1, &stock()).phase, Phase::Missing);
    assert_eq!(
        first(&video(), &s, 1, &stock()).command.device(),
        Device::Receiver
    );
    read(&mut s, 10, [Off, Off, Off, On], "HDMI1");
    assert!(sends_outlet(first(&video(), &s, 10, &stock()), 1, Off));
    read(&mut s, 20, [Off, Off, Off, Unknown], "HDMI1");
    assert!(is_outlet(first(&video(), &s, 20, &stock()), 1));
    read(&mut s, 30, [Off, Off, Off, Off], "HDMI1");
    let mut seq = History::new(stock());
    seq.start(&video(), 30, 0);
    assert!(sends(seq.step(&s, 30), Device::Receiver, On));
    assert_eq!(seq.step(&s, 500).phase, Phase::Confirming);
    read(&mut s, 1000, [On, Off, Off, Off], "AUX");
    assert!(sends(seq.step(&s, 1000), Device::Tv, On));
    read(&mut s, 1100, [On, On, Off, Off], "AUX");
    assert!(sends(seq.step(&s, 1100), Device::Input, Unknown));
    read(&mut s, 1300, [On, On, Off, Off], "HDMI1");
    assert_eq!(seq.step(&s, 1300).remaining, 2700);
    assert_eq!(seq.step(&s, 3999).phase, Phase::Settling);
    assert_eq!(seq.step(&s, 4000).phase, Phase::Missing);
    read(&mut s, 4000, [On, On, Off, Off], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 4000), 0, On));
    read(&mut s, 4100, [On, On, On, Off], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 4100), 1, On));
    read(&mut s, 4300, [On, On, On, On], "HDMI1");
    assert_eq!(seq.step(&s, 4300).phase, Phase::Ready);

    // The transition is over. Respect a subsequent physical remote change.
    read(&mut s, 4500, [On, On, On, On], "AUX");
    assert_eq!(seq.step(&s, 4500).phase, Phase::Ready);
    assert!(sends(
        first(&video(), &s, 4500, &stock()),
        Device::Input,
        Unknown
    ));
    assert!(sends(first(&music(), &s, 4500, &stock()), Device::Tv, Off));
    assert_eq!(
        first(&SceneTarget::default(), &s, 4500, &stock()).phase,
        Phase::Ready
    );
    let mut linked = stock();
    linked.linked_tv = true;
    assert!(sends_outlet(first(&music(), &s, 4500, &linked), 0, Off));
    read(&mut s, 5000, [On, On, Off, Off], "AUX");
    assert_eq!(first(&music(), &s, 7999, &linked).phase, Phase::Lead);
    read(&mut s, 8000, [On, On, Off, Off], "AUX");
    assert!(sends(first(&music(), &s, 8000, &linked), Device::Tv, Off));
}

#[test]
fn tv_power() {
    let mut linked = stock();
    linked.linked_tv = true;
    let mut s = readings();
    read(&mut s, 0, [Off, Off, Off, Off], "HDMI1");
    assert!(sends(first(&video(), &s, 0, &linked), Device::Tv, On));
    // The TV answers before an earlier receiver poll. Do not issue a
    // redundant wake or trust the old input while the power settles.
    s.tv.record(On, 100, 150);
    s.receiver.record(Off, 125, 160);
    let power = first(&video(), &s, 160, &linked);
    assert!(power.phase == Phase::Missing && power.command.device() == Device::Receiver);
    s.receiver.record(On, 175, 200);
    s.input.record("AUX".into(), 125, 210);
    let route = first(&video(), &s, 210, &linked);
    assert!(route.phase == Phase::Missing && route.command.device() == Device::Input);
    read(&mut s, 250, [On, On, Off, Off], "HDMI1");
    assert_eq!(first(&video(), &s, 250, &linked).remaining, 2950);

    // Even if power stays on while the TV changes, its previous route is stale.
    read(&mut s, 500, [On, On, Off, Off], "AUX");
    let mut seq = History::new(linked);
    seq.start(&music(), 500, 0);
    let lead = seq.step(&s, 500);
    assert!(
        lead.phase == Phase::Lead
            && lead.command.device() == Device::Tv
            && lead.command.power() == Off
    );
    read(&mut s, 3000, [On, On, Off, Off], "AUX");
    let off_request = seq.step(&s, 3000);
    assert!(sends(off_request, Device::Tv, Off) && off_request.attempt == 1);
    s.tv.record(Off, 3100, 3200);
    s.receiver.record(On, 3200, 3250);
    s.input.record("AUX".into(), 3150, 3300);
    assert!(
        seq.step(&s, 3300).phase == Phase::Missing
            && seq.status().command.device() == Device::Input
    );
    read(&mut s, 3400, [On, Off, Off, Off], "AUX");
    assert_eq!(seq.step(&s, 3400).remaining, 2800);
    read(&mut s, 6200, [On, Off, Off, Off], "AUX");
    assert!(sends_outlet(seq.step(&s, 6200), 0, On));
}

#[test]
fn shutdown() {
    let mut seq = History::new(stock());
    let mut s = readings();
    read(&mut s, 1000, [On, On, On, On], "HDMI1");
    seq.start(&off(), 1000, 0);
    assert!(sends_outlet(seq.step(&s, 1000), 0, Off));
    read(&mut s, 2000, [On, On, Off, On], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 2000), 1, Off));
    read(&mut s, 5000, [On, On, Off, Off], "HDMI1");
    assert_eq!(seq.step(&s, 5000).remaining, 3000);
    assert!(!s.switches[1].record(On, 4900, 5100)); // Out of order
    assert!(!s.switches[1].record(Off, 5000, 5300)); // Duplicate
    assert!(!s.switches[1].record(Off, 9000, 5500)); // Future
    assert_eq!(seq.step(&s, 7899).remaining, 101);

    let mut cancelled = seq.branch();
    cancelled.start(&video(), 7900, 0);
    assert!(sends_outlet(cancelled.step(&s, 7900), 0, On));
    assert_eq!(cancelled.step(&s, 8000).phase, Phase::Confirming);
    assert_eq!(seq.step(&s, 7999).remaining, 1);
    assert_eq!(seq.step(&s, 8000).phase, Phase::Missing);
    s.switches[0].record(Off, 8000, 8000);
    assert!(is_outlet(seq.step(&s, 8000), 1));
    read(&mut s, 8000, [On, On, Off, Off], "HDMI1");
    assert!(sends(seq.step(&s, 8000), Device::Receiver, Off));
    assert_eq!(seq.step(&s, 8050).phase, Phase::Confirming);
    read(&mut s, 8100, [Off, On, Off, Off], "HDMI1");
    assert!(sends(seq.step(&s, 8100), Device::Tv, Off));
    read(&mut s, 8200, [Off, Off, Off, Off], "HDMI1");
    assert_eq!(seq.step(&s, 8200).phase, Phase::Ready);
}

#[test]
fn recheck() {
    let mut s = readings();
    read(&mut s, 5000, [On, On, Off, Off], "HDMI1");
    read(&mut s, 7900, [On, On, Off, Unknown], "HDMI1");
    assert_eq!(first(&off(), &s, 8000, &stock()).phase, Phase::Missing);
    read(&mut s, 8100, [On, On, Off, Off], "HDMI1");
    assert_eq!(first(&off(), &s, 8100, &stock()).remaining, 3000);
    read(&mut s, 11100, [On, On, Off, On], "HDMI1");
    assert!(sends_outlet(first(&off(), &s, 11100, &stock()), 1, Off));
    read(&mut s, 12000, [On, On, Off, Off], "HDMI1");
    assert_eq!(first(&off(), &s, 14999, &stock()).remaining, 1);
    // Only B goes stale. A cannot replace it. Recovery starts a new interval.
    s.switches[0].record(Off, 16999, 16999);
    s.receiver.record(On, 16999, 16999);
    assert_eq!(first(&off(), &s, 17000, &stock()).phase, Phase::Missing);
    read(&mut s, 18000, [On, On, Off, Off], "HDMI1");
    assert_eq!(first(&off(), &s, 18000, &stock()).remaining, 3000);
    let mut restarted = History::new(stock());
    restarted.start(&off(), 19000, 0);
    assert_eq!(restarted.step(&s, 19000).remaining, 2000);
    let immediate = config(2, 0, 4000, 3);
    assert!(sends(
        first(&off(), &s, 18000, &immediate),
        Device::Receiver,
        Off
    ));
    read(&mut s, 21000, [On, On, Off, Off], "HDMI1");
    assert!(sends(restarted.step(&s, 21000), Device::Receiver, Off));
}

#[test]
fn delayed_reads() {
    let mut s = readings();
    read(&mut s, 100, [On, On, Off, On], "HDMI1");
    // The request started at 1 s but did not confirm off until 3 s.
    assert!(s.switches[1].record(Off, 1000, 3000));
    assert_eq!(s.switches[1].since(), 3000);
    read(&mut s, 4000, [On, On, Off, Off], "HDMI1");
    assert_eq!(first(&off(), &s, 4000, &stock()).remaining, 2000);
    assert_eq!(first(&off(), &s, 5999, &stock()).remaining, 1);
    read(&mut s, 6000, [On, On, Off, Off], "HDMI1");
    assert!(sends(
        first(&off(), &s, 6000, &stock()),
        Device::Receiver,
        Off
    ));
    assert!(!s.switches[1].record(Off, 7000, 13000));
    assert_eq!(s.switches[1].at(13000), Unknown);
    assert!(s.switches[1].record(Off, 12500, 13000));
    assert_eq!(s.switches[1].since(), 13000);
}

#[test]
fn scene_deadline() {
    // Each change takes exactly one timeout. Both plugs were left on.
    let timing = config(2, 0, 125, 1);
    let mut seq = History::new(timing);
    let mut s = readings();
    seq.start(&movie(0), 0, 2);
    read(&mut s, 0, [Off, Off, On, On], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 0), 0, Off));
    read(&mut s, 125, [Off, Off, Off, On], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 125), 1, Off));
    read(&mut s, 250, [Off, Off, Off, Off], "HDMI1");
    assert!(sends(seq.step(&s, 250), Device::Receiver, On));
    read(&mut s, 375, [On, Off, Off, Off], "AUX");
    assert!(sends(seq.step(&s, 375), Device::Tv, On));
    read(&mut s, 500, [On, On, Off, Off], "AUX");
    assert!(sends(seq.step(&s, 500), Device::Input, Unknown));
    read(&mut s, 625, [On, On, Off, Off], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 625), 0, On));
    read(&mut s, 750, [On, On, On, Off], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 750), 1, On));
    read(&mut s, 875, [On, On, On, On], "HDMI1");
    assert!(sends(
        seq.audio(&s, 875, AudioSetting::Mode),
        Device::Audio,
        Unknown
    ));
    assert!(sends(
        seq.audio(&s, 1000, AudioSetting::Loudness),
        Device::Audio,
        Unknown
    ));
    let mut changed = seq.branch();
    assert_eq!(seq.step(&s, 1125).phase, Phase::Ready);
    // A moving target cannot keep starting new actions indefinitely.
    assert_eq!(
        changed.audio(&s, 1125, AudioSetting::Mode).phase,
        Phase::Failed
    );
    assert_eq!(changed.status().command.device(), Device::None);
}

#[test]
fn replacement() {
    let mut seq = History::new(config(2, 0, 250, 2));
    let mut s = readings();
    read(&mut s, 0, [On, On, On, On], "HDMI1");
    seq.start(
        &SceneTarget {
            input: "AUX".into(),
            ..video()
        },
        0,
        0,
    );
    assert!(sends(seq.step(&s, 0), Device::Input, Unknown));

    // The old reading still matches the new selection. The accepted AUX
    // request could change that, so don't report ready or issue another write.
    seq.start(&video(), 100, 0);
    let waiting = seq.waiting(&s, 100, Command::SelectInput);
    assert!(waiting.phase == Phase::Finishing && waiting.remaining == 500 && waiting.attempt == 1);
    assert!(
        seq.waiting(&s, 350, Command::SelectInput).phase == Phase::Finishing
            && seq.status().attempt == 2
    );
    let mut lost = seq.branch();
    assert_eq!(
        lost.waiting(&s, 600, Command::SelectInput).phase,
        Phase::Failed
    );
    assert_eq!(lost.status().command.device(), Device::Input);
    read(&mut s, 600, [On, On, On, On], "AUX");
    assert_eq!(lost.step(&s, 601).phase, Phase::Failed); // No replay after timeout.

    // Feedback at the deadline wins. Give the correction its own full budget.
    let fix = seq.step(&s, 600);
    assert!(
        sends(fix, Device::Input, Unknown)
            && fix.command == Command::SelectInput
            && seq.planner.target.input == "HDMI1"
            && fix.attempt == 1
    );
    assert_eq!(
        seq.waiting(&s, 725, Command::SelectInput).phase,
        Phase::Confirming
    );
    read(&mut s, 850, [On, On, On, On], "HDMI1");
    assert_eq!(seq.step(&s, 850).phase, Phase::Ready);
    read(&mut s, 900, [On, On, On, On], "AUX");
    assert_eq!(seq.step(&s, 900).phase, Phase::Ready); // A later remote is independent.
}

#[test]
fn missing_during_write() {
    let mut s = readings();
    let mut seq = History::new(config(2, 0, 1000, 1));
    seq.start(&video(), 0, 0);
    for t in (0..1000).step_by(125) {
        let missing = t % 250 != 0;
        read(
            &mut s,
            t,
            [if missing { Unknown } else { On }, On, On, On],
            "AUX",
        );
        let step = seq.step(&s, t);
        assert_eq!(step.attempt, 1);
        if t == 0 {
            assert!(sends(step, Device::Input, Unknown));
        } else {
            assert!(
                step.phase
                    == if missing {
                        Phase::Missing
                    } else {
                        Phase::Confirming
                    }
            );
        }
    }
    read(&mut s, 1000, [On, On, On, On], "AUX");
    assert_eq!(seq.step(&s, 1000).phase, Phase::Failed);
    assert_eq!(seq.status().command.device(), Device::Input);
    seq.start(&video(), 1000, 0);
    assert!(sends(seq.step(&s, 1000), Device::Input, Unknown) && seq.status().attempt == 1);

    // A retry can become due during a gap. Wait for the route to be known.
    let mut retry = History::new(config(2, 0, 250, 2));
    retry.start(&video(), 1000, 0);
    assert!(sends(retry.step(&s, 1000), Device::Input, Unknown));
    read(&mut s, 1250, [Unknown, On, On, On], "AUX");
    assert_eq!(retry.step(&s, 1250).phase, Phase::Missing);
    read(&mut s, 1375, [On, On, On, On], "AUX");
    assert!(sends(retry.step(&s, 1375), Device::Input, Unknown) && retry.status().attempt == 2);
    assert_eq!(retry.step(&s, 1625).phase, Phase::Failed);
}

#[test]
fn fresh_retry() {
    let mut seq = History::new(config(0, 0, 250, 2));
    let mut s = readings();
    read(&mut s, 0, [On, On, On, On], "AUX");
    seq.start(&video(), 0, 0);
    assert!(sends(seq.step(&s, 0), Device::Input, Unknown));
    assert_eq!(seq.step(&s, 250).phase, Phase::Missing);
    read(&mut s, 260, [On, On, On, On], "HDMI1");
    assert_eq!(seq.step(&s, 260).phase, Phase::Ready);

    seq.start(&video(), 300, 1);
    assert!(sends(
        seq.audio(&s, 300, AudioSetting::Loudness),
        Device::Audio,
        Unknown
    ));
    assert_eq!(
        seq.audio(&s, 550, AudioSetting::Loudness).phase,
        Phase::Missing
    );
    read(&mut s, 560, [On, On, On, On], "HDMI1");
    assert!(
        sends(
            seq.audio(&s, 560, AudioSetting::Loudness),
            Device::Audio,
            Unknown
        ) && seq.status().attempt == 2
    );
    assert_eq!(
        seq.audio(&s, 810, AudioSetting::Loudness).phase,
        Phase::Failed
    );

    // A route gap hides the audio check. It cannot grant another write.
    seq.start(&video(), 900, 1);
    read(&mut s, 900, [On, On, On, On], "HDMI1");
    assert!(sends(
        seq.audio(&s, 900, AudioSetting::Loudness),
        Device::Audio,
        Unknown
    ));
    read(&mut s, 1150, [On, On, On, On], "");
    assert_eq!(
        seq.audio(&s, 1150, AudioSetting::Loudness).phase,
        Phase::Missing
    );
    read(&mut s, 1160, [On, On, On, On], "HDMI1");
    assert!(
        sends(
            seq.audio(&s, 1160, AudioSetting::Loudness),
            Device::Audio,
            Unknown
        ) && seq.status().attempt == 2
    );
    assert_eq!(
        seq.audio(&s, 1410, AudioSetting::Loudness).phase,
        Phase::Failed
    );
}

#[test]
fn outstanding_write() {
    let mut s = readings();
    let mut seq = History::new(config(2, 0, 500, 2));
    seq.start(&off(), 0, 0);
    read(&mut s, 0, [On, On, Off, On], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 0), 1, Off));
    read(&mut s, 125, [On, On, On, On], "HDMI1");
    let wait = seq.waiting(&s, 125, pending_b());
    assert!(wait.phase == Phase::Confirming && is_outlet(wait, 1));
    assert!(wait.remaining == 875 && wait.attempt == 1);
    let mut stuck = seq.branch();
    read(&mut s, 250, [Off, Off, Off, Off], "HDMI1");
    assert_eq!(stuck.waiting(&s, 250, pending_b()).phase, Phase::Confirming);
    assert_eq!(stuck.waiting(&s, 499, pending_b()).attempt, 1);
    assert!(
        stuck.waiting(&s, 500, pending_b()).phase == Phase::Confirming
            && stuck.status().attempt == 2
    );
    assert!(
        stuck.waiting(&s, 1000, pending_b()).phase == Phase::Failed && stuck.status().attempt == 2
    );
    assert_eq!(stuck.step(&s, 1001).phase, Phase::Failed);
    read(&mut s, 1000, [On, On, On, Off], "HDMI1");
    assert!(sends_outlet(seq.step(&s, 1000), 0, Off));
    assert_eq!(seq.status().attempt, 1);

    // The third read finally reports On. Correct it within attempt 3, without
    // resurrecting the intervals already spent waiting for confirmation.
    let mut late = History::new(config(2, 0, 500, 3));
    late.start(&off(), 1100, 0);
    read(&mut s, 1100, [On, Off, Off, On], "HDMI1");
    assert!(sends_outlet(late.step(&s, 1100), 1, Off));
    assert_eq!(late.waiting(&s, 1600, pending_b()).attempt, 2);
    assert_eq!(late.waiting(&s, 2100, pending_b()).attempt, 3);
    read(&mut s, 2125, [On, Off, Off, On], "HDMI1");
    assert!(sends_outlet(late.step(&s, 2125), 1, Off) && late.status().attempt == 3);
    assert_eq!(late.step(&s, 2625).phase, Phase::Failed);
}

#[test]
fn separate_switch_budgets() {
    // The second guarded switch is slot 2. Slot 1 belongs to a lamp.
    let mut cfg = config(2, 100, 200, 2);
    cfg.plan.before_power_change[1].slot = 2;
    let mut stop = SceneTarget {
        receiver: Off,
        ..Default::default()
    };
    stop.switches.before = cfg.plan.before_power_change.clone();
    let mut seq = History::new(cfg);
    let mut s = readings();
    s.receiver.record(On, 0, 0);
    s.switches.resize(3, Reading::default());
    s.switches[0].record(Off, 0, 0);
    s.switches[2].record(On, 0, 0);
    seq.start(&stop, 0, 0);
    assert!(sends_outlet(seq.step(&s, 0), 2, Off));
    // Another outlet cycles while waiting. Neither its correction nor a
    // late lamp reply can restart or confirm the request for slot 2.
    s.switches[0].record(On, 100, 100);
    assert!(sends_outlet(seq.step(&s, 100), 0, Off) && seq.status().attempt == 1);
    s.switches[0].record(Off, 200, 200);
    s.switches[1].record(Off, 200, 200);
    assert!(seq.step(&s, 200).phase == Phase::Missing && is_outlet(seq.status(), 2));
    s.switches[2].record(On, 199, 200); // Started before the retry, delivered at the deadline.
    assert_eq!(seq.step(&s, 200).phase, Phase::Missing);
    s.switches[2].record(On, 200, 200);
    assert!(sends_outlet(seq.step(&s, 200), 2, Off) && seq.status().attempt == 2);
    let mut lost = seq.branch();
    assert!(lost.step(&s, 400).phase == Phase::Failed && is_outlet(lost.status(), 2));
    s.switches[2].record(Off, 400, 400);
    assert_eq!(seq.step(&s, 400).phase, Phase::Lead);

    // Slot 2's cached off report predates the guard deadline.
    s.switches[0].record(Off, 500, 500);
    assert!(seq.step(&s, 500).phase == Phase::Missing && is_outlet(seq.status(), 2));
    assert_eq!(seq.step(&s, 700).attempt, 2);
    let mut stale = seq.branch();
    assert!(stale.step(&s, 900).phase == Phase::Failed && is_outlet(stale.status(), 2));
    s.switches[2].record(On, 800, 800);
    assert!(sends_outlet(seq.step(&s, 800), 2, Off));
    s.switches[2].record(Off, 900, 900);
    assert_eq!(seq.step(&s, 900).remaining, 100);
    for slot in [0, 2] {
        s.switches[slot].record(Off, 1000, 1000);
    }
    assert!(sends(seq.step(&s, 1000), Device::Receiver, Off));
}

#[test]
fn switch_phases() {
    let mut s = readings();
    s.switches[0].record(On, 0, 0);
    s.switches[1].record(Off, 0, 0);
    let mut seq = History::new(config(0, 0, 125, 1));
    let mut only = SceneTarget::default();
    only.switches.before = vec![outlet(0, false, false, 0, 0)];
    only.switches.after_route = vec![outlet(1, true, true, 0, 1)];
    seq.start(&only, 0, 0);
    assert!(sends_outlet(seq.step(&s, 0), 0, Off));
    assert!(seq.step(&s, 125).phase == Phase::Skipped && is_outlet(seq.status(), 0));
    assert!(sends_outlet(seq.step(&s, 250), 1, On));
    s.switches[1].record(On, 375, 375);
    assert_eq!(seq.step(&s, 375).phase, Phase::Ready);

    // A one-time entry action can be reversed after routing without looping.
    only.switches.after_route = vec![outlet(0, true, true, 0, 1)];
    seq.start(&only, 500, 0);
    assert!(sends_outlet(seq.step(&s, 500), 0, Off));
    s.switches[0].record(Off, 625, 625);
    assert!(sends_outlet(seq.step(&s, 625), 0, On));
    s.switches[0].record(On, 750, 750);
    assert_eq!(seq.step(&s, 750).phase, Phase::Ready);
}

#[test]
fn retries() {
    let mut timing = stock();
    timing.max_attempts = 2;
    timing.timeout = 500;
    let mut worker = History::new(timing);
    let mut s = readings();
    read(&mut s, 0, [On, On, Off, On], "HDMI1");
    worker.start(&off(), 0, 0);
    assert!(sends_outlet(worker.step(&s, 0), 1, Off));
    assert_eq!(worker.step(&s, 499).phase, Phase::Confirming);

    // A late confirmation at the timeout wins over another command.
    let mut late = worker.branch();
    let mut confirmed = s.clone();
    read(&mut confirmed, 500, [On, On, Off, Off], "HDMI1");
    assert_eq!(late.step(&confirmed, 500).phase, Phase::Lead);

    read(&mut s, 500, [On, On, Off, On], "HDMI1");
    assert!(sends_outlet(worker.step(&s, 500), 1, Off));
    assert_eq!(worker.step(&s, 500).phase, Phase::Confirming);
    assert_eq!(worker.status().attempt, 2);

    // Changing the target discards the shutdown and its retry timer.
    let mut changed = worker.branch();
    changed.start(&movie(0), 600, 0);
    assert!(sends_outlet(changed.step(&s, 600), 0, On));
    read(&mut s, 1000, [On, On, On, On], "HDMI1");
    assert_eq!(changed.step(&s, 1000).phase, Phase::Ready);
    read(&mut s, 1001, [On, On, Off, On], "HDMI1");
    assert_eq!(worker.step(&s, 1001).phase, Phase::Failed);
    assert!(is_outlet(worker.status(), 1));
    read(&mut s, 1100, [On, On, Off, Off], "HDMI1");
    assert_eq!(worker.step(&s, 4100).phase, Phase::Failed);
    worker.start(&off(), 4100, 0);
    read(&mut s, 4100, [On, On, Off, Off], "HDMI1");
    assert!(sends(worker.step(&s, 4100), Device::Receiver, Off));

    // Audio waits for the route, and each new setting gets its own budget.
    worker.start(&video(), 4200, 0);
    read(&mut s, 4200, [On, On, On, On], "AUX");
    assert!(sends(
        worker.audio(&s, 4200, AudioSetting::Mode),
        Device::Input,
        Unknown
    ));
    read(&mut s, 4300, [On, On, On, On], "HDMI1");
    assert!(sends(
        worker.audio(&s, 4300, AudioSetting::Mode),
        Device::Audio,
        Unknown
    ));
    assert_eq!(worker.audio(&s, 4800, AudioSetting::Mode).attempt, 2);
    assert_eq!(worker.audio(&s, 5300, AudioSetting::Loudness).attempt, 1);
    assert_eq!(worker.audio(&s, 5800, AudioSetting::Loudness).attempt, 2);
    assert_eq!(
        worker.audio(&s, 6300, AudioSetting::Loudness).phase,
        Phase::Failed
    );
    assert_eq!(worker.step(&s, 6301).phase, Phase::Failed);
}

#[test]
fn policy_time_scene_retry_needs_new_evidence() {
    let mut state = readings();
    read(&mut state, 0, [On; 4], "AUX");
    let mut initial = History::new(config(0, 0, 250, 2));
    initial.start(&video(), 0, 0);
    assert!(sends(initial.step(&state, 0), Device::Input, Unknown));
    for now in [249, 250, 251] {
        let mut seq = initial.branch();
        let mut fresh = state.clone();
        read(&mut fresh, now, [On; 4], "AUX");
        let decision = seq.step(&fresh, now);
        assert_eq!(sends(decision, Device::Input, Unknown), now >= 250);
        assert_ne!(seq.step(&fresh, now).phase, Phase::Send);
    }
    let day = 86_400_000;
    for _ in 0..2 {
        assert_ne!(initial.step(&state, day).phase, Phase::Send);
    }
    initial.planner.worker.cancel(day);
    read(&mut state, day, [On; 4], "AUX");
    assert_ne!(initial.step(&state, day).phase, Phase::Send);
    initial.start(&video(), day + 1, 0);
    assert!(sends(initial.step(&state, day + 1), Device::Input, Unknown));
    read(&mut state, day + 2, [On; 4], "HDMI1");
    assert_eq!(initial.step(&state, day + 2).phase, Phase::Ready);
}
