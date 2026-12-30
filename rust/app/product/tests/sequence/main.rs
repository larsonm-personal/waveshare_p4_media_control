//! Exercise the scene planner with the same snapshots used by a live room.
use Power::{Off, On, Unknown};
use puck_policy::scene::{AudioFacts, AudioSetting, Lifecycle, Selection};
use puck_product::{
    config::{Config, SceneTarget, files::factory, roles::Target},
    room::{Command, Decision, Device, Phase, Power, Reading, Snapshot, State, TvSource, on},
};

mod feedback;
mod trajectories;

fn config(guards: usize, lead: u32, timeout: u64, attempts: u32) -> Config {
    let mut cfg = (*factory().model).clone();
    cfg.plan = Default::default();
    cfg.plan.before_power_change = (0..guards)
        .map(|slot| outlet(slot, false, true, 0, 0))
        .collect();
    cfg.plan.off_lead_ms = lead;
    cfg.linked_tv = false;
    cfg.timeout = timeout;
    cfg.max_attempts = attempts;
    cfg
}
fn outlet(slot: usize, on: bool, required: bool, receiver_on_ms: u32, group: usize) -> Target {
    Target {
        slot,
        on,
        required,
        receiver_on_ms,
        group,
    }
}
fn readings() -> State {
    State {
        switches: vec![Reading::default(); 2],
        ..Default::default()
    }
}
struct Planner {
    cfg: Config,
    target: SceneTarget,
    worker: Lifecycle,
}
impl Planner {
    fn new(cfg: Config) -> Self {
        Self {
            cfg,
            target: SceneTarget::default(),
            worker: Lifecycle::default(),
        }
    }
    fn start(&mut self, target: &SceneTarget, now: u64, settings: u32) {
        self.target = target.clone();
        let world = Snapshot {
            cfg: &self.cfg,
            target: &self.target,
            state: &State::default(),
            now,
        };
        let mut plan = world.plan(self.cfg.linked_tv).unwrap();
        plan.settings = settings;
        self.worker
            .select(Selection::default(), false, plan, &world, now)
            .unwrap();
    }
    fn poll(
        &mut self,
        state: &State,
        now: u64,
        setting: Option<AudioSetting>,
        waiting: Command,
    ) -> Decision {
        if self.worker.pending() {
            let world = Snapshot {
                cfg: &self.cfg,
                target: &self.target,
                state,
                now,
            };
            let sound = AudioFacts {
                selected: setting,
                ..Default::default()
            };
            self.worker
                .poll(&world, now, waiting, &sound, None)
                .unwrap();
        }
        self.worker.current()
    }
}
