//! Reconcile worker samples at one instant. An unchanged subscription
//! can keep its connection fresh without renewing evidence for a command.
use super::{Room, equipment::*};
use crate::device::timing;
use crate::prelude::*;
use Endpoint::{Assistant, Cast, Denon, Shield, Tv};
use puck_controller::live::{Outcome, ScenePoll};
use puck_policy::{monitor::Event, room::Samples};
use puck_webmin::{Answer, Problem};

impl Room {
    pub(super) fn watch_cast(&mut self, enable: bool) -> Answer<()> {
        if !enable {
            if !self.casting {
                return Ok(());
            }
            self.capture.diagnostics.advance(now(), Event::Stop);
            self.casting = false;
            if let Some(cast) = self.devices.get_mut(Cast) {
                cast.configure(Subscription::Offline, false);
            }
            self.recovery.bind(now(), Cast, false);
            self.reports.clear_cast();
            self.routes.observe(now(), &self.reports, false);
            return Ok(());
        }
        let shield = self
            .devices
            .get(Shield)
            .filter(|s| {
                s.linked()
                    && self.watch
                    && self.cursor.run() == 0
                    && self.frame.cast_ready
                    && !self.casting
            })
            .ok_or_else(|| {
                Problem::conflict("Select the paired Shield and wait for the active app and input.")
            })?;
        if self.reports.shield_revision().is_none()
            || !self.devices.get(Denon).is_some_and(|d| d.live)
            || !shield.live
        {
            return Err(Problem::conflict(
                "Wait for a fresh Shield and receiver reading.",
            ));
        }
        let profile = Subscription::Cast(shield.subscription.address().into());
        let pins = self.control_pins();
        if !pins.current()
            || !self
                .capture
                .diagnostics
                .advance(now(), Event::Watch(pins.captured()))
                .watching
        {
            return Err(Problem::conflict(
                "Wait for the paired Shield and receiver.",
            ));
        }
        self.devices.start(Cast)?.configure(profile, true);
        self.recovery.bind(now(), Cast, true);
        self.casting = true;
        self.routes.observe(now(), &self.reports, true);
        Ok(())
    }
    fn check_cast(&mut self) -> bool {
        if !self.casting {
            return false;
        }
        let Some(cast) = self.devices.get(Cast) else {
            return false;
        };
        let pins = self.control_pins();
        let route = if self.watch && cast.linked() && pins.current() {
            pins.captured()
        } else {
            Default::default()
        };
        if !self
            .capture
            .diagnostics
            .advance(
                now(),
                Event::Update {
                    route,
                    sampled: cast.sample.sampled,
                },
            )
            .watching
        {
            self.cast_message = "Cast stopped. The app, input or connection changed.".into();
        } else if let Snapshot::Failed(e) = cast.sample.snapshot {
            self.cast_message = e.into();
        } else {
            return false;
        }
        let _ = self.watch_cast(false);
        true
    }
    pub(super) fn observe(&mut self, t: u64) -> bool {
        let _span = timing::Span::new("observe");
        let link = |id: Endpoint| self.devices.get(id).filter(|d| d.linked());
        let at = |id: Endpoint| link(id).map_or(0, |d| d.sample.sampled);
        let ha = link(Assistant);
        let outlets = ha.map_or(&[][..], |d| d.sample.switches());
        let window = Samples {
            watch: self.watch,
            receiver: at(Denon),
            tv: at(Tv),
            shield: at(Shield),
            assistant: at(Assistant),
            cast: at(Cast),
            signal: link(Denon)
                .filter(|d| {
                    d.sample
                        .receiver()
                        .is_some_and(|r| r.reading.signal.is_some())
                })
                .map_or(0, |d| d.sample.signal_at),
            source: ha.map_or(0, |d| u64::from(d.worker.generation())),
        };
        let quality = self
            .cursor
            .observe(t, window, outlets.iter().copied().map(Some))
            .unwrap_or_default();
        let changes =
            self.reports
                .update(&quality, self.settings.installed.model.switches(), |id| {
                    link(id).map(|d| &d.sample)
                });
        let sample = self.sample_scene(t);
        self.dial.scene.track(
            sample,
            self.reports.for_dial(),
            &self.dial.outlets,
            self.watch,
            t,
        );
        for (id, live) in availability(&quality) {
            if let Some(device) = self.devices.get_mut(id) {
                device.live = live;
                let (state, changed) = self.reports.recovery_state(id);
                self.recovery.observe(t, id, state, changed);
            }
        }
        if changes.values || changes.keys {
            self.cursor
                .observed(changes, &mut self.presses, &mut self.capture.diagnostics);
        }
        let stopped = self.check_cast();
        if !stopped {
            self.routes.observe(t, &self.reports, self.casting);
        }
        stopped || changes.values || changes.keys
    }
    pub(super) fn sample_scene(&self, t: u64) -> ScenePoll {
        let mut sample = ScenePoll::default();
        for id in Endpoint::ALL {
            let Some(d) = self.devices.get(id) else {
                continue;
            };
            sample.occupied |= d.worker.scene_pending();
            match id {
                Denon => sample.sources.receiver = d.worker.subscription_version(),
                Tv => sample.sources.tv = d.worker.subscription_version(),
                Assistant => sample.sources.assistant = d.worker.subscription_version(),
                _ => {}
            }
            if !d.linked() {
                continue;
            }
            let at = d.sample.sampled;
            let observed = at != 0 && at <= t;
            match id {
                Denon => {
                    sample.receiver = true;
                    sample.denon = at;
                    if observed {
                        sample.signal = d.sample.signal_at;
                    }
                }
                Tv => {
                    sample.television = true;
                    sample.tv = at;
                }
                Assistant if observed => {
                    let Subscription::Assistant(account) = &d.subscription else {
                        continue;
                    };
                    sample.switches = self
                        .settings
                        .installed
                        .model
                        .switches()
                        .iter()
                        .enumerate()
                        .map(|(i, role)| u8::from(account.bound_at(i, &role.id)))
                        .collect();
                }
                _ => {}
            }
        }
        sample
    }
    pub(super) fn collect(&mut self, expired: bool) {
        let mut routed = None;
        let mut changed = expired;
        // Process the receiver preflight only after seeing every subscription
        // that could have changed during the receiver's round trip.
        for id in Endpoint::ALL {
            let Some(d) = self.devices.get_mut(id) else {
                continue;
            };
            let last = d.sample.sampled;
            let (updated, result) = d.worker.read_tracked(&mut d.sample, &mut self.recovery);
            if updated {
                if d.sample.heartbeat && d.live {
                    continue;
                }
                changed = true;
                if id == Denon && last != d.sample.sampled {
                    self.capture.observe(&d.sample, now());
                }
                if id == Assistant {
                    self.dial.observe_switches(
                        d.sample.switches_mut(),
                        u64::from(d.worker.generation()),
                        now(),
                    );
                }
            }
            let Some(done) = result else { continue };
            if id == Denon && self.dial.level_wake() != 0 {
                self.pending.refresh = true;
            }
            match done.request {
                Completed::Guard(job) => {
                    if let Reservation::Scene { run, ticket } = job.reservation
                        && self.cursor.busy()
                        && self.cursor.accepts(run, ticket)
                    {
                        if done.response.delivery == Outcome::Checked && job.sources.current() {
                            self.dispatch(job);
                        } else {
                            self.deliver(job, Response::default());
                        }
                    }
                }
                Completed::Route(job) => routed = Some((job, done.response)),
                Completed::Send(job) => self.deliver(job, done.response),
                Completed::Setup { purpose, approval } => {
                    self.received(id, purpose, approval, done.response)
                }
            }
        }
        if (changed && self.observe(now()))
            || self.pending.receipts.level != Outcome::None
            || self.pending.receipts.buttons.has_direct_result()
            || self.pending.scene.is_some()
        {
            self.pending.refresh = true;
        }
        if let Some((mut job, response)) = routed {
            if self.cursor.run() != 0
                || !self.watch
                || job.submitted.is_none()
                || response.delivery != Outcome::Checked
                || job.expires <= now()
                || !job.sources.current()
            {
                self.deliver(job, Response::failed("Player changed or unavailable."));
            } else {
                job.op = Op::Send;
                self.dispatch(job);
            }
        }
    }
}
