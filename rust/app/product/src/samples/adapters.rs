use super::*;
use denon_client::{Power, SendResult, Zone};
use puck_monitor::step::{Reply, Step};

pub fn hid() {
    capture(|runtime, frames, commands| {
        let mut trace = Trace::start(runtime, sim::hid::Panel::new(0), frames);
        trace.draw();
        trace.save();
        for line in commands {
            trace.time += 1;
            let t = trace.time;
            if line.starts_with("t ") {
                trace.touch(line);
            } else if line.starts_with("k ") {
                trace.view.turn(&mut trace.dial, amount(line), t);
            } else if line == "w" {
                trace.time += 125;
                trace.dial.tick(trace.time);
            } else {
                assert!(trace.dial.event(line, t), "unknown HID input {line}");
            }
            trace.draw();
            trace.save();
        }
        trace.finish();
    })
}

pub fn one_step() {
    capture(|runtime, frames, commands| {
        let mut trace = Trace::start(
            runtime,
            Step::rehearsal(-45., puck_config::files::factory_pages()).unwrap(),
            frames,
        );
        let mut zone = Zone {
            power: Power::On,
            input: "BD".into(),
            db: Some(-45.),
            muted: Some(false),
            mode: "Stereo".into(),
        };
        let mut writes = 0;
        trace.level("read", &mut zone, &mut writes);
        if commands.is_empty() {
            zone.input = "MPLAY".into();
            trace.time += 1;
            trace.dial.record(zone.clone(), trace.time, trace.time);
            assert!(trace.dial.refresh(trace.time) && trace.dial.face.source == "MPLAY");
            zone.input = "BD".into();
            for line in ["read", "k -1", "t 233 55"] {
                trace.level(line, &mut zone, &mut writes);
            }
            assert_eq!(trace.dial.face.step_action, Key::CancelStep);
            for line in ["t 233 55", "k -1", "t 233 55", "expire", "k -1"] {
                trace.level(line, &mut zone, &mut writes);
            }
            assert_eq!(writes, 0);
            assert_eq!(trace.dial.face.step_action, Key::ArmStep);
            for line in ["t 233 55", "k -6", "lost", "t 233 55", "k -1"] {
                trace.level(line, &mut zone, &mut writes);
            }
            assert_eq!(writes, 1);
            assert_eq!(trace.dial.face.audio, "Not confirmed");
            assert_eq!(trace.dial.face.volume, "-45.5");
        } else {
            for line in commands {
                trace.level(line, &mut zone, &mut writes);
            }
        }
        trace.finish();
    })
}
impl Trace<'_, Step> {
    fn level(&mut self, line: &str, zone: &mut Zone, writes: &mut usize) {
        self.time += 1;
        match line {
            "expire" => {
                for _ in 0..10 {
                    self.time += 1000;
                    self.dial.record(zone.clone(), self.time, self.time);
                }
            }
            "blocked" | "disconnect" | "reversed" | "takeover" => {
                if line == "reversed" {
                    let cancelled = self.dial.cancellation();
                    assert!(cancelled());
                }
                if line != "takeover" {
                    self.dial.finish(
                        Reply {
                            zone: None,
                            write: Some(SendResult::Skipped),
                        },
                        self.time,
                        self.time,
                    );
                }
                if matches!(line, "blocked" | "takeover") {
                    zone.db = Some(-47.);
                }
                self.dial.record(zone.clone(), self.time, self.time);
            }
            "ack" | "lost" | "input" | "delayed" => {
                if line == "input" {
                    zone.input = "MPLAY".into();
                }
                if line != "delayed" {
                    zone.db = Some(-45.5);
                }
                let write = if line == "lost" {
                    SendResult::Uncertain
                } else {
                    SendResult::Acknowledged
                };
                self.dial.finish(
                    Reply {
                        zone: Some(zone.clone()),
                        write: Some(write),
                    },
                    self.time,
                    self.time,
                );
            }
            "read" | "lower" | "late" => {
                self.time += if line == "late" { 3000 } else { 250 };
                if line != "read" {
                    zone.db = Some(-45.5);
                }
                self.dial.record(zone.clone(), self.time, self.time);
            }
            _ if line.starts_with("k ") => {
                self.view.turn(&mut self.dial, amount(line), self.time);
            }
            _ => {
                self.touch(line);
            }
        }
        if self.dial.dispatch(self.time).is_some() {
            *writes += 1;
        }
        self.dial.refresh(self.time);
        self.draw();
        self.save();
    }
}
