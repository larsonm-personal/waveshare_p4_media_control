//! Keyboard, touch and the dial share a single guarded step. Closing
//! or unfocusing the window also cancels the final pre-write check.
use super::*;
use denon_client::{Power, Reading, SendResult, Zone};
use puck_monitor::step::{Reply, Step, Write};
use std::sync::{
    Arc,
    atomic::{
        AtomicBool,
        Ordering::{Acquire, Release},
    },
};

enum Target {
    Demo(Zone),
    Live(Worker<(Option<Write>, Arc<AtomicBool>), Reply>),
}
pub struct Trial {
    pub dial: Step,
    target: Target,
    cancelled: Arc<AtomicBool>,
}
impl Trial {
    pub fn demo() -> Self {
        let zone = Zone {
            power: Power::On,
            input: "BD".into(),
            db: Some(-45.),
            muted: Some(false),
            mode: "Stereo".into(),
        };
        Self {
            dial: Step::rehearsal(-45., puck_config::files::factory_pages()).unwrap(),
            target: Target::Demo(zone),
            cancelled: Default::default(),
        }
    }
    pub fn live(doc: &Json, db: f64) -> Result<Self> {
        let c = Connection::read(doc)?;
        if c.model != "AVR-X3900H" {
            return Err("Step trial requires an AVR-X3900H.".into());
        }
        let dial = Step::live(db, puck_config::files::factory_pages())
            .ok_or("Enter the current negative dB level from -79.5 to -0.5 in half steps.")?;
        let worker = Worker::new(move || {
            let mut receiver = c.open();
            move |(job, stop): (Option<Write>, Arc<AtomicBool>)| {
                receiver.volume_step(job, || stop.load(Acquire))
            }
        })?;
        Ok(Self {
            dial,
            target: Target::Live(worker),
            cancelled: Default::default(),
        })
    }
    pub fn rehearsal(&self) -> bool {
        matches!(self.target, Target::Demo(_))
    }
    pub fn cancel(&mut self, now: u64) {
        self.cancelled.store(true, Release);
        self.dial.cancel(now);
        self.dial.refresh(now);
    }
    pub fn tick(&mut self, now: u64) {
        let dial = &mut self.dial;
        dial.refresh(now);
        if let Target::Live(worker) = &mut self.target {
            if let Some((started, result)) = worker.take() {
                dial.finish(
                    result.unwrap_or(Reply {
                        zone: None,
                        write: None,
                    }),
                    started,
                    now,
                );
                dial.refresh(now);
            }
            if worker.busy() {
                return;
            }
        }
        if !dial.due(now) {
            return;
        }
        let job = dial.dispatch(now);
        match &mut self.target {
            Target::Demo(z) => {
                let write = job.map(|step| {
                    z.db = Some(step.target_db());
                    SendResult::Acknowledged
                });
                dial.finish(
                    Reply {
                        zone: Some(z.clone()),
                        write,
                    },
                    now,
                    now,
                );
            }
            Target::Live(worker) => {
                self.cancelled = Arc::default();
                worker.launch((job, self.cancelled.clone()), now);
            }
        }
        dial.refresh(now);
    }
    pub fn snapshot(&self, now: u64) -> Dashboard {
        let s = &self.dial;
        let mut d = match s.current(now) {
            Some(z) => views::denon(
                &Reading {
                    zone: z.clone(),
                    signal: None,
                },
                s.face.settings,
            ),
            None => views::idle("", s.face.settings),
        };
        d.face = s.face.clone();
        d.step_demo = self.rehearsal();
        d.status.clone_from(&s.status);
        d.note.clone_from(&s.note);
        d.can_arm = s.can_arm;
        d
    }
}
impl Drop for Trial {
    fn drop(&mut self) {
        self.cancelled.store(true, Release);
    }
}
