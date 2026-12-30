//! Decisions captured at b48cb1a1. Keep the original input generator's
//! exact draw order, including conditionals and the early exits.
use super::*;
const TRACE: &str = include_str!("../../../../../tests/migration/sequence-trace.txt");

struct Generator(u64);
impl Generator {
    // Park-Miller multiplier used by std::minstd_rand.
    fn draw(&mut self, limit: u64) -> u64 {
        self.0 = self.0 * 48_271 % 2_147_483_647;
        self.0 % limit
    }
    fn coin(&mut self) -> bool {
        self.draw(2) != 0
    }
    fn config(&mut self) -> Config {
        let mut cfg = config(1, self.draw(500) as u32, 125, 1);
        cfg.linked_tv = self.coin();
        cfg.max_attempts = self.draw(3) as u32 + 1;
        cfg
    }
    fn target(&mut self) -> SceneTarget {
        let mut goal = SceneTarget {
            receiver: on(self.coin()),
            tv: [Unknown, Off, On][self.draw(3) as usize],
            ..Default::default()
        };
        if goal.receiver == On && self.coin() {
            goal.input = "BD".into();
        }
        if goal.tv == On && self.coin() {
            goal.tv_input = "HDMI1".into();
        }
        if self.coin() {
            goal.switches
                .before
                .push(outlet(1, false, self.coin(), 0, 0));
        }
        if self.coin() {
            goal.switches
                .after_route
                .push(outlet(1, true, self.coin(), self.draw(250) as u32, 1));
        }
        goal
    }
    fn update(&mut self, seen: &mut State, now: u64) {
        let at = if self.draw(4) == 0 {
            now - self.draw(5200)
        } else {
            now
        };
        if self.coin() {
            seen.receiver.record(on(self.coin()), at, now);
        }
        if self.coin() {
            seen.tv.record(on(self.coin()), at, now);
        }
        if self.coin() {
            let input = if self.coin() { "BD" } else { "AUX" };
            seen.input.record(input.into(), at, now);
        }
        if self.coin() {
            let port = if self.coin() { "HDMI1" } else { "HDMI2" };
            seen.tv_source.record(
                TvSource {
                    input: port.into(),
                    app: false,
                },
                at,
                now,
            );
        }
        for switch in &mut seen.switches {
            if self.coin() {
                switch.record(on(self.coin()), at, now);
            }
        }
    }
}

fn row(step: Decision) -> String {
    let cmd = step.command;
    // Original trace rows use slot and group zero for non-outlet actions.
    let (slot, required, group) = match cmd {
        Command::Outlet(target) => (target.slot, !target.optional, target.group),
        _ => (0, true, 0),
    };
    let input = if cmd == Command::SelectInput {
        "BD"
    } else {
        ""
    };
    let setting = match cmd.setting() {
        None => "",
        Some(AudioSetting::Mode) => "mode",
        _ => panic!("unknown setting"),
    };
    format!(
        "{} {} {} {} {input:?} {setting:?} {} {} {}",
        step.phase as u8,
        step.attempt,
        cmd.device() as u8,
        cmd.power() as u8,
        slot,
        u8::from(required),
        group
    )
}

#[test]
fn replay_original_decisions() {
    let mut lines = TRACE.lines();
    let count = lines.next().unwrap().parse().unwrap();
    let rows: Vec<_> = lines.by_ref().take(count).collect();
    let mut records = lines.flat_map(str::split_ascii_whitespace);
    let mut rng = Generator(1873);
    let mut steps = 0;
    for case in 0..1500 {
        let mut planner = Planner::new(rng.config());
        let target = rng.target();
        let mut now = 5_000_000_000;
        let mut seen = readings();
        let mut waiting = Command::default();
        planner.start(&target, now, 2);
        for poll in 0..28 {
            now += rng.draw(174);
            rng.update(&mut seen, now);
            if rng.coin() {
                waiting = Command::default();
            }
            if poll == 10 && rng.coin() {
                planner.start(&target, now, 2);
            }
            let step = planner.poll(
                &seen,
                now,
                rng.coin().then_some(AudioSetting::Mode),
                waiting,
            );
            let index = records.next().unwrap().parse::<usize>().unwrap();
            let remaining = records.next().unwrap().parse::<u64>().unwrap();
            let actual = row(step);
            assert_eq!(
                (actual.as_str(), step.remaining),
                (rows[index], remaining),
                "case {case}, poll {poll}, step {steps}, time {now}"
            );
            steps += 1;
            if step.phase == Phase::Send && rng.coin() {
                waiting = step.command;
            }
            if matches!(step.phase, Phase::Ready | Phase::Failed) {
                break;
            }
        }
    }
    assert_eq!(steps, 12_989);
    assert!(records.next().is_none());
}
