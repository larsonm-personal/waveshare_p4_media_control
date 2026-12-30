//! Exercise the scheduler with the real sequencer at exact timestamps.
//! With a port argument, replay against the loopback HTTP peer as well.
use assistant_client::{self as assistant, Outcome, RequestError, switch_state};
use media_transport::http::Server;
use puck_config::{
    Config, SceneTarget,
    files::factory,
    roles::{self, Target},
};
use puck_policy::scene::{AudioFacts, MAX_AGE, Sequence};
use puck_room::{
    Command, Decision, Device, OutletCommand, Phase, Power, Snapshot, State, outlets::Switches,
};
use serde_json::json;

const FIRST: &str = "switch.private_z";
const SECOND: &str = "switch.private_a";
const LAMP: &str = "switch.private_lamp";

fn reply(id: &str, state: &str) -> Result<bool, Outcome> {
    let reading = assistant::decode(id, 200, json!({"entity_id":id,"state":state}).to_string());
    switch_state(&reading)
}
struct Trial {
    cfg: Config,
    goal: SceneTarget,
    seen: State,
    seq: Box<Sequence>,
    switches: Switches,
}
impl Trial {
    fn new(id: &str) -> Self {
        Self::configured(id, |_| {})
    }
    fn configured(id: &str, edit: impl FnOnce(&mut Config)) -> Self {
        let mut cfg = (*factory().model).clone();
        edit(&mut cfg);
        let assignments = if id.is_empty() {
            json!({})
        } else {
            json!({"switches":{"sub_a":{"entity_id":id},"sub_b":{"entity_id":SECOND}}})
        };
        let links = roles::resolve(cfg.switches(), &assignments).unwrap();
        let switches = Switches::new(links.entities, &cfg);
        let goal = cfg.targets[0].clone();
        let mut me = Self {
            cfg,
            goal,
            seen: Default::default(),
            seq: Default::default(),
            switches,
        };
        me.start(0);
        me
    }
    fn start(&mut self, now: u64) {
        self.switches.start_scene();
        let world = Snapshot {
            cfg: &self.cfg,
            target: &self.goal,
            state: &self.seen,
            now,
        };
        self.seq.start(world.plan(false).unwrap(), &world, now);
    }
    fn poll(&mut self, now: u64) -> Decision {
        self.seen.receiver.record(Power::On, now, now);
        self.seen.tv.record(Power::On, now, now);
        self.switches.sample(&mut self.seen);
        let world = Snapshot {
            cfg: &self.cfg,
            target: &self.goal,
            state: &self.seen,
            now,
        };
        self.seq
            .poll(&world, now, self.switches.waiting(), &AudioFacts::default())
            .0
    }
    fn read(&mut self, now: u64) -> Option<String> {
        let step = self.poll(now);
        self.switches.read(step, now).map(|(_, id)| id)
    }
    fn expect(&mut self, now: u64, id: &str) {
        assert_eq!(self.read(now).as_deref(), Some(id), "at {now}");
    }
    fn record(&mut self, state: &str, now: u64) {
        self.switches.record_read(reply(FIRST, state), now);
    }
    fn send(&mut self, slot: u8, goal: Power, now: u64) -> (String, bool) {
        let step = self.poll(now);
        assert_eq!(
            (
                step.phase,
                step.command.device(),
                step.command.outlet().unwrap().slot,
                step.command.power()
            ),
            (Phase::Send, Device::Outlet, slot, goal)
        );
        let action = self.switches.begin_write(step, now).unwrap();
        assert_eq!(action.1, goal == Power::On);
        assert!(self.switches.begin_write(step, now).is_none());
        assert!(self.read(now).is_none());
        action
    }
    fn initial(&mut self, status: Outcome) {
        self.expect(0, FIRST);
        self.record("on", 25);
        self.send(0, Power::Off, 25);
        self.switches.record_write(status);
    }
}

fn observations() {
    let mut absent = Trial::new("");
    for t in (0..12000).step_by(125) {
        assert!(absent.read(t).is_none());
    }
    assert_eq!(absent.poll(12000).phase, Phase::Failed);
    let mut idle = Trial::new(FIRST);
    for (state, at) in [("unknown", 0), ("unavailable", 4000), ("standby", 8000)] {
        idle.expect(at, FIRST);
        idle.record(state, at + 25);
        assert!(idle.read(at + 50).is_none());
        assert_eq!(idle.seen.outlet(0).at(at + 50), Power::Unknown);
    }
    assert_eq!(idle.poll(12000).phase, Phase::Failed);
    // A GET started before a write must not confirm the write.
    let mut t = Trial::new(FIRST);
    let waiting = t.poll(0);
    t.expect(10, FIRST);
    assert!(t.read(11).is_none());
    t.record("on", 12);
    assert_eq!(t.switches.read(waiting, 15).unwrap().1, FIRST);
    t.send(0, Power::Off, 20);
    t.switches.record_write(Outcome::Ok);
    t.record("off", 30);
    assert_eq!(t.poll(30).phase, Phase::Confirming);
    assert_eq!(t.seen.outlet(0).at(30), Power::Unknown);
    t.expect(40, FIRST);
    t.record("off", 50);
    assert_eq!(t.switches.waiting().device(), Device::None);
    t.start(50);
    t.expect(55, FIRST);
    t.record("off", 4056);
    assert_eq!(t.poll(4056).phase, Phase::Missing);
    assert_eq!(t.seen.outlet(0).at(4056), Power::Unknown);
    let mut stale = Trial::configured(FIRST, |c| c.timeout = 6000);
    stale.expect(0, FIRST);
    stale.record("off", MAX_AGE);
    assert_eq!(stale.poll(MAX_AGE).phase, Phase::Missing);
    assert!(stale.read(5999).is_none());
    stale.expect(6000, FIRST);
}

fn confirmation() {
    let mut t = Trial::new(FIRST);
    t.expect(0, FIRST);
    t.record("on", 50);
    t.send(0, Power::Off, 50);
    assert!(t.read(75).is_none());
    t.switches.record_write(Outcome::Retry);
    t.expect(100, FIRST);
    assert_eq!(t.seq.current.phase, Phase::Confirming);
    t.record("unknown", 125);
    assert!(t.read(4049).is_none());
    t.expect(4050, FIRST);
    t.goal = Default::default();
    t.start(4100);
    assert_eq!(t.poll(4100).phase, Phase::Finishing);
    t.record("off", 4125);
    assert_eq!(t.switches.waiting().device(), Device::Outlet);
    t.expect(4150, FIRST);
    t.record("off", 4200);
    assert_eq!(t.switches.waiting().device(), Device::None);
    assert_eq!(t.poll(4200).phase, Phase::Ready);
    let mut t = Trial::new(FIRST);
    t.initial(Outcome::Ok);
    t.expect(50, FIRST);
    t.record("on", 75);
    assert_eq!(t.poll(4024).phase, Phase::Confirming);
    t.expect(4025, FIRST);
    assert!(t.read(4026).is_none());
    assert_eq!(t.seq.current.phase, Phase::Missing);
    t.record("off", 4050);
    t.expect(4050, SECOND);
    let mut t = Trial::new(FIRST);
    t.initial(Outcome::Retry);
    for now in [50, 4050, 8050] {
        t.expect(now, FIRST);
        t.switches.record_read(
            switch_state(&Err(RequestError::Transport(
                media_transport::http::Error::Timeout,
            ))),
            now + 25,
        );
        assert!(t.read(now + 50).is_none());
        assert_eq!(t.seq.current.phase, Phase::Confirming);
    }
    assert_eq!(t.poll(12025).phase, Phase::Failed);
}

fn long_lead() {
    let mut t = Trial::configured(FIRST, |cfg| cfg.plan.off_lead_ms = 8000);
    for now in (0..10000).step_by(125) {
        let step = t.poll(now);
        if step.phase == Phase::Send {
            assert_eq!((step.command.device(), now), (Device::Receiver, 8500));
            return;
        }
        if let Some((_, id)) = t.switches.read(step, now) {
            t.switches.record_read(reply(&id, "off"), now + 125);
        }
    }
    panic!("Off lead restarted unexpectedly");
}
fn idle() {
    let id = "switch.lamp";
    let mut s = Switches::new([String::new(), id.into()], &factory().model);
    let step = Decision {
        phase: Phase::Ready,
        ..Default::default()
    };
    let next = |s: &mut Switches, t| s.read(step, t).map(|(_, v)| v);
    let mut seen = State::default();
    assert_eq!(next(&mut s, 0).unwrap(), id);
    assert!(next(&mut s, 1).is_none());
    s.start_scene();
    assert!(!s.record_read(reply(id, "off"), 5));
    s.sample(&mut seen);
    assert_eq!(seen.outlet(1).at(5), Power::Unknown);
    assert_eq!(next(&mut s, 10).unwrap(), id);
    assert!(s.record_read(reply(id, "on"), 20));
    assert!(next(&mut s, 21).is_none());
    assert_eq!(next(&mut s, 2510).unwrap(), id);
    s.record_read(
        switch_state(&Err(RequestError::Transport(
            media_transport::http::Error::Timeout,
        ))),
        2530,
    );
    assert!(next(&mut s, 10000).is_none());
    s.start_scene();
    assert_eq!(next(&mut s, 10001).unwrap(), id);
    assert!(s.record_read(reply(id, "on"), 10002));
    let off = Decision {
        phase: Phase::Send,
        command: Command::Outlet(OutletCommand::new(1, false)),
        ..Default::default()
    };
    assert!(s.begin_write(off, 10003).is_some());
    s.start_scene();
    assert!(next(&mut s, 10004).is_none());
    s.record_write(Outcome::Retry);
    assert_eq!(next(&mut s, 10005).unwrap(), id);
    assert!(s.record_read(reply(id, "off"), 10006));
    assert_eq!(s.waiting().device(), Device::None);
    assert_eq!(next(&mut s, 12505).unwrap(), id);
    s.stop();
    assert!(!s.record_read(reply(id, "on"), 12506));
    s.sample(&mut seen);
    assert_eq!(seen.outlet(1).at(12506), Power::Unknown);
    s.start_scene();
    assert!(next(&mut s, 20000).is_none());
    assert!(s.begin_write(off, 20001).is_none());
}

fn main() {
    #[cfg(windows)]
    if let Some(port) = std::env::args().nth(1) {
        loopback(&Server::new("127.0.0.1", port.parse().unwrap(), false));
        return;
    }
    idle();
    observations();
    confirmation();
    long_lead();
}

#[cfg(windows)]
impl Trial {
    fn fetch(&mut self, peer: &Server, start: u64, end: u64) {
        let id = self.read(start).unwrap();
        assert!(self.read(start + 1).is_none());
        self.switches
            .record_read(switch_state(&assistant::desktop_read(peer, &id)), end);
    }
    fn write(&mut self, peer: &Server, slot: u8, to: Power, now: u64, status: Outcome) {
        let (id, on) = self.send(slot, to, now);
        let reply = assistant::desktop_write(peer, &id, on, || {});
        assert_eq!(reply, status);
        self.switches.record_write(status);
        self.switches.sample(&mut self.seen);
        assert_eq!(self.seen.outlet(slot as usize).at(now), Power::Unknown);
    }
    fn lamp() -> Self {
        let mut t = Self::new(LAMP);
        t.goal = SceneTarget::default();
        t.goal.switches.before.push(Target {
            slot: 0,
            on: true,
            required: true,
            receiver_on_ms: 0,
            group: 0,
        });
        t.start(0);
        t
    }
}
#[cfg(windows)]
fn loopback(peer: &Server) {
    let mut t = Trial::new(FIRST);
    t.fetch(peer, 0, 25);
    t.write(peer, 0, Power::Off, 25, Outcome::Retry);
    t.fetch(peer, 50, 100);
    t.fetch(peer, 100, 125);
    t.write(peer, 1, Power::Off, 125, Outcome::Ok);
    t.fetch(peer, 150, 250);
    assert_eq!(t.poll(250).remaining, 3000);
    assert!(t.read(3249).is_none());
    t.fetch(peer, 3250, 3275);
    t.fetch(peer, 3275, 3300);
    let step = t.poll(3300);
    assert_eq!(
        (step.phase, step.command.device(), step.command.power()),
        (Phase::Send, Device::Receiver, Power::Off)
    );
    assert_eq!(t.seen.outlet(1).since(), 250);
    for id in [
        "switch.private_missing",
        "switch.private_swapped",
        "switch.private_blocked",
    ] {
        let mut t = Trial::new(id);
        for now in (0..12000).step_by(125) {
            if let Some(entity) = t.read(now) {
                t.switches.record_read(
                    switch_state(&assistant::desktop_read(peer, &entity)),
                    now + 25,
                );
            }
            assert_eq!(t.seq.current.phase, Phase::Missing);
        }
        assert_eq!(t.poll(12000).phase, Phase::Failed);
        assert_eq!(t.switches.stopped(), id == "switch.private_blocked");
    }
    let mut lamp = Trial::lamp();
    lamp.fetch(peer, 0, 25);
    lamp.write(peer, 0, Power::On, 25, Outcome::Ok);
    lamp.fetch(peer, 50, 4025);
    assert_eq!(lamp.poll(4025).phase, Phase::Ready);
    let mut again = Trial::lamp();
    again.fetch(peer, 0, 25);
    assert_eq!(again.poll(25).phase, Phase::Ready);
    let stale = Decision {
        phase: Phase::Send,
        command: Command::Outlet(OutletCommand::new(0, true)),
        ..Default::default()
    };
    assert!(again.switches.begin_write(stale, 25).is_none());
    let mut stuck = Trial::new("switch.private_stuck");
    stuck.fetch(peer, 0, 25);
    for now in [25, 4035, 8045] {
        if now != 25 {
            stuck.fetch(peer, now - 10, now);
        }
        stuck.write(peer, 0, Power::Off, now, Outcome::Ok);
        stuck.fetch(peer, now + 25, now + 50);
        assert_eq!(stuck.poll(now + 3999).phase, Phase::Confirming);
    }
    assert_eq!(stuck.poll(12055).phase, Phase::Failed);
    let mut blocked = Trial::new("switch.private_refused");
    blocked.fetch(peer, 0, 25);
    blocked.write(peer, 0, Power::Off, 25, Outcome::StopSession);
    assert!(blocked.switches.stopped() && blocked.read(50).is_none());
    blocked.goal = lamp.goal;
    blocked.start(100);
    assert!(blocked.read(100).is_none());
    assert_eq!(
        assistant::desktop_write(peer, "media_player.example", true, || {}),
        Outcome::StopEntity
    );
    assert_eq!(
        assistant::desktop_write(peer, "light.reading", true, || {}),
        Outcome::Ok
    );
}
