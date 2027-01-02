use super::*;
use puck_monitor::step::{Reply, Step, Write as Job};

const SCENARIOS: [&str; 9] = [
    "normal",
    "remote",
    "delayed",
    "late",
    "lost",
    "disconnect",
    "input",
    "takeover",
    "guard",
];
#[derive(Default)]
struct State {
    scenario: usize,
    writes: usize,
    reads: usize,
    dropped: bool,
    delayed_guard: bool,
    deadline: u64,
}
fn serve(s: &mut State, request: Request) -> Response {
    let scenario = SCENARIOS[s.scenario];
    match request {
        Request::Model => Some((200, sample::MODEL.to_vec())),
        Request::Main => {
            if scenario == "disconnect" && !s.dropped {
                s.dropped = true;
                println!("Denon simulator dropped main-zone connection");
                return None;
            }
            if scenario == "guard" && !s.delayed_guard {
                s.delayed_guard = true;
                println!("Denon simulator holding final check");
                task::pause(1200);
            }
            let mut level = "-45.0";
            let mut input = "BD";
            if scenario == "remote" {
                level = "-47.0";
            } else if s.writes > 0 {
                s.reads += 1;
                let delay = match scenario {
                    "late" => 2,
                    "delayed" => 1,
                    _ => 0,
                };
                if scenario == "input" {
                    level = "-45.5";
                    input = "MPLAY";
                } else if scenario == "takeover" && s.reads > 1 {
                    level = "-47.0";
                } else if s.reads > delay {
                    level = "-45.5";
                }
                // Hold two stale samples, then cross the decision
                // deadline without hitting the per-socket timeout.
                if scenario == "late" && s.reads <= 3 {
                    let delay = if s.reads < 3 {
                        650
                    } else {
                        (s.deadline + 100).saturating_sub(now()).min(1800) as u32
                    };
                    task::pause(delay);
                }
            }
            Some((200, sample::level(level, input)))
        }
        Request::Volume => {
            s.writes += 1;
            println!(
                "Denon simulator received GET /goform/formiPhoneAppVolume.xml?1+-45.5 (write {})",
                s.writes
            );
            (scenario != "lost").then_some((200, Vec::new()))
        }
        Request::Details => None,
    }
}
pub struct OneStep {
    dial: Step,
    worker: Loopback<State, Option<Job>, Reply>,
    selected: usize,
    started: Option<u64>,
    previous: String,
}
impl OneStep {
    pub fn new() -> Result<Self> {
        println!("One step on simulated Denon loopback. No radio or live equipment.");
        let dial = Step::rehearsal(-45., puck_config::files::factory_pages()).unwrap();
        let cancelled = dial.cancellation();
        Ok(Self {
            dial,
            worker: Loopback::open(
                serve,
                move |receiver, job| receiver.volume_step(job, &cancelled),
                || Doorbell.signal(),
            )?,
            selected: 0,
            started: None,
            previous: String::new(),
        })
    }
}
impl Dial for OneStep {
    fn face(&self) -> &Face {
        &self.dial.face
    }
    fn press(&mut self, k: Key, t: u64) {
        self.dial.press(k, t);
    }
    fn turn(&mut self, steps: i32, t: u64) -> bool {
        self.dial.turn(steps, t)
    }
}
impl Exercise for OneStep {
    fn poll(&mut self, line: Option<&str>, t: u64) -> bool {
        if self.dial.face.step_action != Key::None
            && let Some(i) = SCENARIOS.iter().position(|name| Some(*name) == line)
        {
            self.selected = i;
        }
        if let Some(start) = self.started
            && let Ok(reply) = self.worker.receive.try_recv()
        {
            self.dial.finish(reply, start, t);
            self.started = None;
        }
        let dirty = self.dial.refresh(t);
        if self.started.is_none() && self.dial.due(t) {
            let job = self.dial.dispatch(t);
            if let Some(write) = &job {
                let mut state = self.worker.server.lock().unwrap();
                state.scenario = self.selected;
                state.deadline = write.deadline;
            }
            self.started = Some(t);
            self.worker.send.send(job).expect("receiver offline");
        }
        dirty
    }
    fn report(&mut self) {
        report(&mut self.dial.log);
        let f = &self.dial.face;
        let mode = if f.step_action == Key::None {
            "locked"
        } else {
            "open"
        };
        let line = format!(
            "STEP {}|{mode}|{}|{}|{}",
            SCENARIOS[self.selected], f.audio, f.volume, self.dial.elapsed
        );
        if line != self.previous {
            println!("{line}");
            self.previous = line;
        }
    }
}
