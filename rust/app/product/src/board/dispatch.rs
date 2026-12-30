//! A worker sees an immutable snapshot and a revocable set of source
//! generations. The dial owns reservations, retries and completion.
use super::{Room, equipment::*};
use crate::{
    device::timing,
    live::{Order, Origin, Outcome, SceneEvent, SceneUpdate},
    platform::controls,
    prelude::*,
};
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
    pub(super) fn deliver(&mut self, job: &Job, reply: Response) {
        timing::mark("delivery", 0);
        let Some(submitted) = &job.submitted else {
            return;
        };
        let order = &submitted.order;
        let mut status = reply.delivery;
        if matches!(job.reservation, Reservation::Press(_)) {
            let event = match status {
                Outcome::Sent | Outcome::Confirmed | Outcome::Accepted | Outcome::Unchanged => {
                    Event::Sent
                }
                Outcome::Uncertain => Event::Uncertain,
                _ => Event::Blocked,
            };
            match self.authorize(job, event).result {
                routing::Result::Ignored => return,
                routing::Result::Uncertain => status = Outcome::Uncertain,
                _ => {}
            }
        }
        let receipts = &mut self.pending.receipts;
        let text = feedback(infrared(order), status);
        match job.reservation {
            Reservation::Scene { run, ticket } => {
                if self.cursor.delivered(run, ticket) {
                    self.pending.scene = Some(SceneEvent {
                        run,
                        kind: SceneUpdate::Delivered {
                            ticket,
                            receipt: status.scene(),
                        },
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
                    receipts.player_key = submitted.origin.clone();
                } else if !job.handset {
                    self.record(format!("{} / {} - {text}", order.device(), order.key()));
                }
            }
        }
        if job.handset {
            self.pending.receipts.handset = text.clone();
            self.pending.receipts.handset_key = submitted.origin.clone();
        }
        self.message = if reply.error.is_empty() {
            text
        } else {
            reply.error
        };
    }

    fn source_pins(&self, mask: dispatch::Sources, lane: Lane, grant: Grant) -> Sources {
        let pin = |name: &str, needed: bool| {
            if !needed {
                return Pin::default();
            }
            let Some(d) = self.devices.get(name).filter(|d| d.linked()) else {
                return Pin::default();
            };
            if d.sample.sampled != 0 || grant != Grant::Press {
                d.worker.pin(&d.sample)
            } else if lane != Lane::Player || name == "home_assistant" {
                d.worker.link_pin()
            } else {
                Pin::default()
            }
        };
        Sources {
            receiver: pin("denon", mask.receiver),
            tv: pin("tv", mask.tv),
            shield: pin("shield", mask.shield),
            assistant: pin("home_assistant", mask.assistant),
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
    pub(super) fn send(
        &mut self,
        order: Order,
        handset: bool,
        scene: u64,
        browser: Option<u32>,
        origin: Origin,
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
            sources: self.source_pins(plan.sources, plan.lane, plan.grant),
            ..Job::default()
        };
        {
            let _copy = timing::Span::new("shown");
            let receiver = if plan.evidence == Evidence::Receiver {
                self.dial.players.receiver.clone()
            } else {
                None
            };
            let shield = if matches!(plan.evidence, Evidence::Shield | Evidence::RouteShield) {
                self.readings["shield"]["revision"]
                    .as_u64()
                    .and_then(|n| n.try_into().ok())
            } else {
                None
            };
            job.submitted = Some(Box::new(Submitted {
                order,
                origin,
                receiver,
                shield,
                target: plan.worker,
            }));
        }
        match plan.grant {
            Grant::Scene => {
                job.reservation = Reservation::Scene {
                    run: scene,
                    ticket: plan.operation,
                }
            }
            Grant::Light => job.reservation = Reservation::Light(plan.operation),
            Grant::Direct => job.reservation = Reservation::Direct(plan.operation),
            Grant::Level => {
                let Some(ticket) = self.dial.volume.session.ticket() else {
                    return;
                };
                if ticket.operation != plan.operation {
                    return;
                }
                job.reservation = Reservation::Level(ticket);
                if self
                    .devices
                    .get("denon")
                    .is_some_and(|d| u64::from(d.sample.generation) != ticket.source)
                {
                    return self.deliver(&job, Response::failed("Receiver changed."));
                }
            }
            Grant::Press => {
                job.sources.config = Pin::latest(&self.controls);
                if let Some(browser) = browser {
                    job.sources.owner = Pin::new(controls::epoch(), browser);
                }
                let permit = self.authorize(&job, Event::Request);
                if permit.result != routing::Result::Reserved {
                    return self.deliver(&job, Response::failed("Key already pending."));
                }
                job.reservation = Reservation::Press(permit.operation);
                job.expires = job.expires.min(permit.deadline);
            }
        }
        if plan.lane == Lane::Player {
            job.op = Op::Route;
            if !self.watch
                || !self
                    .devices
                    .get("denon")
                    .is_some_and(|d| d.linked() && d.live)
                || plan.evidence == Evidence::RouteShield
                    && job.submitted.as_ref().is_none_or(|s| s.shield.is_none())
            {
                return self.deliver(&job, Response::failed("Wait for the receiver."));
            }
            if let Err(job) = self.devices["denon"].worker.submit(job) {
                self.deliver(&job, Response::failed("Wait for the receiver."));
            }
        } else {
            self.dispatch(job);
        }
    }

    fn service(&self, link: &Link, job: &mut Job) -> Permit {
        if !link.linked() || !job.sources.current() {
            return Permit::Refuse;
        }
        if job.op != Op::Guard {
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
        let (binding, intent, seen) = match job.order() {
            Some(Order::Light(role)) if link.config["lighting_scenes"].contains(role) => {
                (Binding::Scene, Intent::Activate, None)
            }
            Some(order @ (Order::Check(role) | Order::Outlet(role, _))) => {
                let Some(index) = self
                    .settings
                    .installed
                    .model
                    .switches()
                    .iter()
                    .position(|v| v.id == *role)
                else {
                    return Permit::Refuse;
                };
                let slot = index as u32;
                let entity = link.config["switches"][role].text();
                let binding = if entity.starts_with("light.") {
                    Binding::Light
                } else if entity.starts_with("switch.") {
                    Binding::Switch
                } else {
                    return Permit::Refuse;
                };
                if let Order::Outlet(_, on) = order {
                    let seen = if check_since.is_none() || job.op == Op::Guard {
                        let Some(s) = link
                            .sample
                            .switches
                            .iter()
                            .find(|s| s.slot == slot && s.source != 0)
                        else {
                            return Permit::Refuse;
                        };
                        Some(*s)
                    } else {
                        None
                    };
                    (binding, Intent::Set(slot, *on), seen)
                } else {
                    (binding, Intent::Check(slot), None)
                }
            }
            _ => return Permit::Refuse,
        };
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
                    self.deliver(&job, Response::failed("The control changed or expired."));
                }
                return;
            }
        }
        timing::mark("dispatch", 0);
        let Some(s) = &job.submitted else { return };
        let Some(link) = self
            .devices
            .get(s.worker())
            .filter(|d| self.watch && d.linked())
        else {
            return self.deliver(&job, Response::failed("Device unavailable or busy."));
        };
        if s.target == dispatch::Worker::Assistant && !infrared(&s.order) {
            match self.service(link, &mut job) {
                Permit::Refuse => return self.deliver(&job, Response::default()),
                Permit::Unchanged => {
                    return self.deliver(&job, Response::status(Outcome::Unchanged));
                }
                Permit::Read if matches!(job.reservation, Reservation::Scene { .. }) => {
                    job.op = Op::Guard
                }
                _ => job.op = Op::Send,
            }
        }
        let reservation = job.reservation;
        match link.worker.submit(job) {
            Err(job) => self.deliver(&job, Response::failed("Device unavailable or busy.")),
            Ok(()) => {
                if let Reservation::Scene { run, ticket } = reservation {
                    self.cursor.queued(run, ticket);
                }
            }
        }
    }
}
