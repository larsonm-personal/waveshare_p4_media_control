//! A worker sees an immutable snapshot and a revocable set of source
//! generations. The dial owns reservations, retries and completion.
use super::{Room, equipment::*};
use crate::device::timing;
use crate::platform::controls;
use crate::prelude::*;
use puck_controller::live::{Order, Origin, Outcome, SceneEvent, SceneUpdate};
use puck_policy::{
    assistant::{Binding, Intent, Permit, Request},
    room::{
        Operations,
        dispatch::{self, Context, Evidence, Grant},
    },
    routing::{self, Event, Lane, Press},
};

fn feedback(ir: bool, status: Outcome) -> String {
    let transport = if ir { "IR" } else { "API" };
    match status {
        Outcome::Unchanged => "Already set".into(),
        Outcome::Blocked => format!("{transport} unavailable"),
        Outcome::Read => "Checking level".into(),
        _ => format!("{transport} {}", status.name()),
    }
}
fn infrared(order: &Order) -> bool {
    matches!(
        order,
        Order::Infrared(_) | Order::DiscPlayer(..) | Order::RokuPlayer(..)
    )
}

impl Room {
    pub(super) fn operations(&self) -> Operations {
        let (direct, light) = self.dial.direct.control.operations();
        Operations {
            level: self.dial.volume.session.operation(),
            direct,
            light,
        }
    }
    fn authorize(&mut self, job: &Job, event: Event) -> routing::Permit {
        self.presses.apply(Press {
            now: now(),
            operation: match job.reservation {
                Reservation::Press(n) => n,
                _ => 0,
            },
            pins: if event == Event::Request {
                job.sources.captured()
            } else {
                job.sources.latest()
            },
            lane: job.lane,
            event,
        })
    }
    pub(super) fn deliver(&mut self, mut job: Job, reply: Response) {
        timing::mark("delivery", 0);
        let Some(submitted) = job.submitted.take() else {
            return;
        };
        let order = &submitted.order;
        let mut status = reply.delivery;
        if matches!(job.reservation, Reservation::Press(_)) {
            let event = match (status, order) {
                (Outcome::Confirmed, Order::TvInput(id)) => {
                    match self.devices.get(Endpoint::Tv).map(|d| &d.sample) {
                        Some(sample)
                            if !sample.route_pending
                                && sample
                                    .tv()
                                    .is_some_and(|tv| tv.on == Some(true) && tv.input == *id) =>
                        {
                            Event::TvInputConfirmed(sample.generation)
                        }
                        _ => Event::Uncertain,
                    }
                }
                (
                    Outcome::Sent | Outcome::Confirmed | Outcome::Accepted | Outcome::Unchanged,
                    _,
                ) => Event::Sent,
                (Outcome::Uncertain, _) => Event::Uncertain,
                _ => Event::Blocked,
            };
            match self.authorize(&job, event).result {
                routing::Result::Ignored => return,
                routing::Result::Uncertain => status = Outcome::Uncertain,
                _ => {}
            }
        }
        if let Shown::ShieldText { version, .. } = &submitted.shown {
            if let Some(receipt) = &mut self.text_receipt {
                receipt.finish(*version, status);
            }
            return;
        }
        let receipts = &mut self.pending.receipts;
        match job.reservation {
            Reservation::Scene { run, ticket } => {
                if self.cursor.delivered(run, ticket) {
                    let receipt = match (status, job.sources.power.stopped_by()) {
                        (Outcome::Blocked, Some(slot)) => {
                            puck_policy::scene::Receipt::Interlock(slot)
                        }
                        _ => status.scene(order),
                    };
                    self.pending.scene = Some(SceneEvent {
                        run,
                        kind: SceneUpdate::Delivered { ticket, receipt },
                    });
                }
                return;
            }
            Reservation::Light(operation) => {
                if operation != self.dial.direct.control.operations().1 {
                    return;
                }
                receipts.buttons.record_light(operation, status);
            }
            Reservation::Direct(operation) => {
                if operation != self.dial.direct.control.operations().0 {
                    return;
                }
                receipts.buttons.record_direct(operation, status);
            }
            Reservation::Level(ticket) => {
                if ticket.operation != self.dial.volume.session.operation() {
                    return;
                }
                self.level_evidence = reply.evidence;
                if self.level_evidence.operation == 0 {
                    self.level_evidence.operation = ticket.operation;
                    self.level_evidence.receipt = now();
                }
                receipts.level = status;
            }
            Reservation::Press(_) | Reservation::Unreserved => {
                if job.lane == Lane::Player {
                    receipts.player = status;
                }
            }
        }
        let id = submitted.origin.notice;
        if id != 0 && self.dial.expects_key(id) {
            receipts.key = Some((id, status));
        }
        let text = feedback(infrared(order), status);
        if job.handset {
            receipts.handset.clone_from(&text);
            receipts.handset_key = submitted.origin;
        } else if job.lane == Lane::Player {
            receipts.player_key = submitted.origin;
        } else if matches!(
            job.reservation,
            Reservation::Press(_) | Reservation::Unreserved
        ) {
            self.record(format!("{} / {} - {text}", order.device(), order.key()));
        }
        self.message = reply.result.err().unwrap_or(text);
    }

    fn source_pins(&self, mask: dispatch::Sources, lane: Lane, grant: Grant) -> Sources {
        let pin = |id: Endpoint, needed: bool| {
            if !needed {
                return Pin::default();
            }
            let Some(d) = self.devices.get(id).filter(|d| d.linked()) else {
                return Pin::default();
            };
            if d.sample.sampled != 0 || grant != Grant::Press {
                d.worker.pin(&d.sample)
            } else if lane != Lane::Player || id == Endpoint::Assistant {
                d.worker.link_pin()
            } else {
                Pin::default()
            }
        };
        Sources {
            receiver: pin(Endpoint::Denon, mask.receiver),
            tv: pin(Endpoint::Tv, mask.tv),
            shield: pin(Endpoint::Shield, mask.shield),
            assistant: pin(Endpoint::Assistant, mask.assistant),
            ..Sources::default()
        }
    }
    pub(super) fn control_pins(&self) -> Sources {
        let mask = dispatch::Sources {
            receiver: true,
            tv: true,
            shield: true,
            assistant: false,
        };
        let mut pins = self.source_pins(mask, Lane::Player, Grant::Press);
        pins.config = Pin::latest(&self.controls);
        pins
    }
    fn shown(&self, evidence: Evidence) -> Shown {
        let _span = timing::Span::new("shown");
        match evidence {
            Evidence::Receiver => self
                .dial
                .players
                .receiver
                .clone()
                .map_or(Shown::None, Shown::Receiver),
            Evidence::Shield | Evidence::RouteShield => self
                .reports
                .shield_revision()
                .map_or(Shown::None, Shown::Shield),
            Evidence::None | Evidence::Route => Shown::None,
        }
    }

    fn power_permitted(&self, job: &mut Job) -> bool {
        let guarded = match job.order() {
            Some(Order::ReceiverPower(_)) => true,
            Some(Order::TvPower(_)) => self.dial.scene.host.linked,
            _ => false,
        };
        let guards = &self.settings.installed.model.plan.before_power_change;
        if !guarded || guards.is_empty() {
            return true;
        }
        self.devices
            .get(Endpoint::Assistant)
            .filter(|d| self.watch && d.linked())
            .is_some_and(|d| job.protect_power(&d.sample, d.worker.pin(&d.sample), guards))
    }

    pub(super) fn send(
        &mut self,
        order: Order,
        handset: bool,
        scene: u64,
        browser: Option<u32>,
        origin: Origin,
    ) {
        self.queue(order, handset, scene, browser, origin, None)
    }

    pub(super) fn queue_text(
        &mut self,
        owner: u32,
        version: u32,
        revision: u32,
        text: puck_profiles::Secret<String>,
    ) {
        let order = Order::ShieldPlayer(puck_room::device::PlayerCommand {
            key: "text",
            check_tv: self.dial.players.navigation.check_tv,
        });
        self.queue(
            order,
            false,
            0,
            Some(owner),
            Origin::default(),
            Some(Shown::ShieldText {
                version,
                revision,
                text,
            }),
        );
    }

    fn queue(
        &mut self,
        order: Order,
        handset: bool,
        scene: u64,
        browser: Option<u32>,
        origin: Origin,
        shown: Option<Shown>,
    ) {
        timing::mark("eligible", 0);
        let issued = now();
        let ctx = Context::current(
            issued,
            &self.dial.volume.session,
            &self.dial.direct.control,
            self.cursor.dispatchable(&self.dial.scene.host.worker),
        );
        let Some(plan) = order.kind().prepare(ctx, scene, handset) else {
            return;
        };
        let mut job = Job {
            op: Op::Send,
            issued,
            expires: plan.deadline,
            lane: plan.lane,
            handset,
            submitted: Some(Box::new(Submitted {
                order,
                origin,
                shown: shown.unwrap_or_else(|| self.shown(plan.evidence())),
                target: plan.worker,
            })),
            sources: self.source_pins(plan.sources, plan.lane, plan.grant),
            ..Job::default()
        };
        match plan.grant {
            Grant::Scene { run, ticket } => {
                job.reservation = Reservation::Scene { run, ticket };
                if !self.power_permitted(&mut job) {
                    return self.deliver(job, Response::default());
                }
            }
            Grant::Light(id) => job.reservation = Reservation::Light(id),
            Grant::Direct(id) => job.reservation = Reservation::Direct(id),
            Grant::Level(ticket) => {
                job.reservation = Reservation::Level(ticket);
                if self
                    .devices
                    .get(Endpoint::Denon)
                    .is_some_and(|d| u64::from(d.sample.generation) != ticket.source)
                {
                    return self.deliver(job, Response::failed("Receiver changed."));
                }
            }
            Grant::Press => {
                job.sources.config = Pin::latest(&self.controls);
                if let Some(browser) = browser {
                    job.sources.owner = Pin::new(controls::epoch(), browser);
                }
                let permit = self.authorize(&job, Event::Request);
                if permit.result != routing::Result::Reserved {
                    return self.deliver(job, Response::failed("Key already pending."));
                }
                job.reservation = Reservation::Press(permit.operation);
                job.expires = job.expires.min(permit.deadline);
            }
        }
        if plan.lane == Lane::Player {
            self.route(job);
        } else {
            self.dispatch(job);
        }
    }

    // Ask the receiver to verify the input before forwarding a player
    // key. Never route a Shield key without its presented revision.
    fn route(&mut self, mut job: Job) {
        const WAIT: &str = "Wait for the receiver.";
        let Some(receiver) = self
            .devices
            .get(Endpoint::Denon)
            .filter(|d| self.watch && d.linked() && d.live)
        else {
            return self.deliver(job, Response::failed(WAIT));
        };
        if job.submitted.as_ref().is_none_or(|s| {
            s.target == dispatch::Worker::Shield
                && !matches!(s.shown, Shown::Shield(_) | Shown::ShieldText { .. })
        }) {
            return self.deliver(job, Response::failed(WAIT));
        }
        job.op = Op::Route;
        if let Err(job) = receiver.worker.submit(job) {
            self.deliver(*job, Response::failed(WAIT));
        }
    }

    fn service(&self, link: &Link, job: &mut Job) -> Permit {
        let Subscription::Assistant(account) = &link.subscription else {
            return Permit::Refuse;
        };
        if !job.sources.current() {
            return Permit::Refuse;
        }
        if !matches!(job.op, Op::Guard) {
            // A direct toggle is already bound to the exact sample it used.
            // A scene or lighting command needs a link without a sampled value.
            if !job.sources.assistant.bound() {
                job.sources.assistant = link.worker.link_pin();
            }
            job.sources.config = Pin::latest(&self.controls);
        }
        let source = u64::from(job.sources.assistant.seen);
        let t = now();
        let (expected, check_since) = match job.reservation {
            Reservation::Scene { .. } => {
                (self.dial.scene.host.worker.assignment(t), Some(job.issued))
            }
            Reservation::Light(op) | Reservation::Direct(op) => {
                (self.dial.direct.control.assignment(op, source, t), None)
            }
            _ => return Permit::Refuse,
        };
        let (binding, intent) = match job.order() {
            Some(Order::Light(role)) if account.lighting.contains_key(role) => {
                (Binding::Scene, Intent::Activate)
            }
            Some(order @ (Order::Check(role) | Order::Outlet(role, _))) => {
                let switches = self.settings.installed.model.switches();
                let Some((slot, binding)) = account.binding(role, switches) else {
                    return Permit::Refuse;
                };
                let intent = match order {
                    Order::Outlet(_, on) => Intent::Set(slot, *on),
                    _ => Intent::Check(slot),
                };
                (binding, intent)
            }
            _ => return Permit::Refuse,
        };
        // The first pass for a scene requests a fresh read. On the second
        // pass a missing reading must fail, even if another read is possible.
        let mut seen = None;
        if let Intent::Set(slot, _) = intent
            && (check_since.is_none() || matches!(job.op, Op::Guard))
        {
            seen = link
                .sample
                .switches()
                .iter()
                .find(|s| s.slot == slot && s.source != 0)
                .copied();
            if seen.is_none() {
                return Permit::Refuse;
            }
        }
        Request {
            binding,
            intent,
            source,
            expires: job.expires,
            check_since,
        }
        .permit(t, expected, seen)
    }
    pub(super) fn dispatch(&mut self, mut job: Job) {
        if matches!(job.reservation, Reservation::Press(_)) {
            let permit = self.authorize(&job, Event::Dispatch);
            if permit.result != routing::Result::Allowed {
                if permit.result == routing::Result::Blocked {
                    job.reservation = Reservation::Unreserved;
                    self.deliver(job, Response::failed("The control changed or expired."));
                }
                return;
            }
        }
        timing::mark("dispatch", 0);
        let Some(s) = &job.submitted else { return };
        #[cfg(feature = "emulator")]
        if let Order::Infrared(ir) = &s.order
            && &*ir.destination == puck_config::settings::RECORDER
        {
            let result = if job.handset
                && matches!(job.reservation, Reservation::Press(_))
                && self.record_button(&ir.group, &ir.command)
            {
                Response::status(Outcome::Sent)
            } else {
                Response::failed("Private IR button unavailable.")
            };
            return self.deliver(job, result);
        }
        let Some(link) = self
            .devices
            .get(s.target.into())
            .filter(|d| self.watch && d.linked())
        else {
            return self.deliver(job, Response::failed("Device unavailable or busy."));
        };
        if s.target == dispatch::Worker::Assistant && !infrared(&s.order) {
            match self.service(link, &mut job) {
                Permit::Refuse => return self.deliver(job, Response::default()),
                Permit::Unchanged => {
                    return self.deliver(job, Response::status(Outcome::Unchanged));
                }
                Permit::Read if matches!(job.reservation, Reservation::Scene { .. }) => {
                    job.op = Op::Guard
                }
                _ => job.op = Op::Send,
            }
        }
        let reservation = job.reservation;
        match link.worker.submit_tracked(job, &mut self.recovery) {
            Err(job) => self.deliver(*job, Response::failed("Device unavailable or busy.")),
            Ok(()) => {
                if let Reservation::Scene { run, ticket } = reservation {
                    self.cursor.queued(run, ticket);
                }
            }
        }
    }
}
