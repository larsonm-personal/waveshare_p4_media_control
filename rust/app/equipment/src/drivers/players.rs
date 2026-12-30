use crate::{Check, Driver, Job, Op, Reply, Response, Sample, ShieldAttempt, Shown, Snapshot};
use media_transport::now;
use player_clients::{Delivery, Fault, Peer, android, cast, webos};
use puck_profiles::{Pairing, Secret, Store, Subscription};
use puck_room::device::{Order, Outcome};
use std::{mem, sync::Arc};

pub struct Television<S> {
    store: S,
    tv: webos::Client,
    peer: Peer,
    key: Secret<String>,
    delay: u32,
    next: u64,
}
impl<S: Store> Television<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            tv: Default::default(),
            peer: Default::default(),
            key: Default::default(),
            delay: 0,
            next: 0,
        }
    }

    fn pair(host: &str, check: &Check) -> Response {
        let mut tv = webos::Client::default();
        let status = tv.connect(Peer::enrolling(host), "", "Media Puck", || {
            check.cancelled()
        });
        if status.is_err() || check.cancelled() {
            return Response::failed(if status == Err(Fault::Rejected) {
                "Pairing was declined."
            } else {
                "TV unavailable or pairing expired."
            });
        }
        Response::paired(Pairing::Tv {
            host: host.into(),
            pin: tv.fingerprint().into(),
            key: mem::take(&mut tv.key),
        })
    }
    fn send(&mut self, job: &Job, check: &Check) -> Response {
        let Some(order) = job.order() else {
            return Response::default();
        };
        if !self.tv.connected() || check.cancelled() || job.expired(now()) {
            return Response::default();
        }
        let result = if let Order::TvInput(id) = order {
            self.tv.select_input(id)
        } else {
            self.tv.press(order.key())
        };
        Response::status(match result {
            Delivery::Submitted => Outcome::Sent,
            Delivery::Confirmed => Outcome::Confirmed,
            Delivery::Unchanged => Outcome::Unchanged,
            Delivery::Uncertain => Outcome::Uncertain,
            Delivery::Unavailable => return Response::failed("TV input socket unavailable."),
        })
    }
}
impl<S: Store> Driver for Television<S> {
    fn reset(&mut self, subscription: &Subscription) {
        self.tv.close();
        self.delay = 0;
        self.next = 0;
        (self.peer, self.key) = subscription.television(&self.store).unwrap_or_default();
    }
    fn period(&self) -> u32 {
        self.delay
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if let Op::PairTv(host) = &job.op {
            return Self::pair(host, check);
        }
        let mut response = Response::default();
        if self.key.is_empty() || self.peer.host.is_empty() {
            return response;
        }
        // Only polls reconnect. Never replay a button after reconnecting.
        if matches!(job.op, Op::Poll) && !self.tv.connected() {
            if let Err(e) = self
                .tv
                .connect(self.peer.clone(), &self.key, "Media Puck", || {
                    check.cancelled()
                })
            {
                self.delay = if e == Fault::Rejected { 0 } else { 5000 };
                *sample = Sample::failed(if e == Fault::Rejected {
                    "Pair the TV again."
                } else {
                    "TV unreachable. Power unknown."
                });
                return response;
            }
            self.next = 0;
        }
        if matches!(job.op, Op::Send) {
            response = self.send(job, check);
        }
        if let Op::Picture(group) = &job.op {
            response = match self.tv.picture(group) {
                Some(doc) => Response::reply(Reply::Picture(Box::new(doc))),
                None => Response::failed("Check the TV power and selected input."),
            };
        }
        let ready = self.tv.poll(0);
        self.delay = if ready { 30 } else { 3000 };
        let t = now();
        if ready && t < self.next && matches!(job.op, Op::Poll) && sample.source == self.tv.revision
        {
            sample.heartbeat = true;
        } else {
            sample.television(
                self.tv.reading(),
                self.tv.revision,
                matches!(job.op, Op::Poll),
                t,
            );
            self.next = t + 250;
        }
        response
    }
}

struct Prompt {
    pair: android::Pairing,
    request: ShieldAttempt,
    expires: u64,
}

pub struct Shield<S> {
    store: S,
    connection: android::Connection,
    remote: android::Remote,
    delay: u32,
    prompt: Option<Prompt>,
}
impl<S: Store> Shield<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            connection: Default::default(),
            remote: Default::default(),
            delay: 0,
            prompt: None,
        }
    }

    fn prompt(&mut self, request: &ShieldAttempt, check: &Check) -> Response {
        self.prompt = None;
        let mut pair = android::Pairing::default();
        if pair
            .start(&request.host, "Media Puck", || check.cancelled())
            .is_err()
        {
            return Response::failed("No Shield pairing prompt. Check Android TV Remote Service.");
        }
        self.prompt = Some(Prompt {
            pair,
            request: request.clone(),
            expires: now() + 90000,
        });
        self.delay = 50;
        Response::default()
    }
    fn finish(&mut self, request: &ShieldAttempt, code: &str, check: &Check) -> Response {
        let Some(pending) = self
            .prompt
            .take_if(|p| now() < p.expires && &p.request == request)
        else {
            return Response::failed("Request a fresh pairing code on this Shield.");
        };
        let Some(pair) = pending.pair.finish(code).filter(|_| !check.cancelled()) else {
            return Response::failed("Pairing failed. Check the code and try again.");
        };
        Response::paired(Pairing::Shield(pair))
    }
}
impl<S: Store> Driver for Shield<S> {
    fn reset(&mut self, subscription: &Subscription) {
        self.prompt = None;
        self.remote.close();
        self.delay = 0;
        self.connection = subscription.shield(&self.store).unwrap_or_default();
    }
    fn period(&self) -> u32 {
        self.delay
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        match &job.op {
            Op::StartShield(request) => return self.prompt(request, check),
            Op::PairShield { request, code } => return self.finish(request, code, check),
            _ => {}
        }
        if self.prompt.as_ref().is_some_and(|p| now() >= p.expires) {
            self.prompt = None;
        }
        let mut reply = Response::default();
        if self.connection.identity.key.is_empty() {
            self.delay = if self.prompt.is_some() { 1000 } else { 0 };
            return reply;
        }
        if matches!(job.op, Op::Poll) && !self.remote.connected() {
            let _ = self.remote.open(&mut self.connection);
        }
        if matches!(job.op, Op::Send)
            && let Some(submitted) = &job.submitted
            && let Shown::Shield(revision) = submitted.shown
            && !check.cancelled()
        {
            reply.delivery = match self.remote.press(submitted.order.key(), revision, || {
                check.cancelled() || job.expired(now())
            }) {
                Delivery::Submitted => Outcome::Sent,
                Delivery::Uncertain => Outcome::Uncertain,
                _ => Outcome::Blocked,
            };
        }
        if !self.remote.poll() {
            self.delay = 3500;
            *sample = Sample::failed("Shield unavailable.");
        } else {
            self.delay = 45;
            sample.shield(self.remote.reading(), matches!(job.op, Op::Poll), now());
        }
        reply
    }
}

#[derive(Default)]
pub struct Cast(Option<cast::Monitor>);
impl Driver for Cast {
    fn reset(&mut self, subscription: &Subscription) {
        self.0 = match subscription {
            Subscription::Cast(host) => Some(cast::Monitor::new(host)),
            _ => None,
        };
    }
    fn period(&self) -> u32 {
        if self.0.is_some() { 2000 } else { 0 }
    }
    fn run(&mut self, _: &Job, sample: &mut Sample, _: &Check) -> Response {
        if let Some(reader) = &mut self.0 {
            if let Some(value) = reader.read() {
                sample.snapshot = Snapshot::Cast(Arc::new(value));
                sample.sampled = now();
            } else {
                self.0 = None;
                *sample = Sample::failed("Cast unavailable. Check the player and try again.");
            }
        }
        Response::default()
    }
}

#[derive(Default)]
pub struct Heos {
    client: Option<player_clients::heos::Observer>,
    until: u64,
}
impl Driver for Heos {
    fn reset(&mut self, subscription: &Subscription) {
        self.client = None;
        if let Subscription::Heos(host) = subscription {
            let mut client = player_clients::heos::Observer::default();
            if client.open(host).is_ok() {
                self.client = Some(client);
                self.until = now() + 5000;
            }
        }
    }
    fn period(&self) -> u32 {
        if self.client.is_some() { 100 } else { 0 }
    }
    fn run(&mut self, _: &Job, sample: &mut Sample, _: &Check) -> Response {
        if let Some(client) = &mut self.client
            && client.poll().is_ok()
        {
            if let Some(event) = client.reading() {
                sample.snapshot = Snapshot::Heos(event);
                sample.sampled = now();
                if event.state == "NO_MATCH" {
                    self.client = None;
                }
                return Response::default();
            }
            if now() < self.until {
                return Response::default();
            }
        }
        self.client = None;
        *sample = Sample::failed("HEOS unavailable.");
        Response::default()
    }
}

#[cfg(test)]
mod tests;
