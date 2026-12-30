use super::*;
use crate::private::{Secret, devices::secret};
use media_clients::lan::{Delivery, Fault, Identity, Peer, android, cast, webos};

#[derive(Default)]
pub(super) struct Television {
    tv: webos::Client,
    peer: Peer,
    key: Secret<String>,
    delay: u32,
    next: u64,
}
impl Television {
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
        let mut saved = obj!("host"=>host,"model"=>"webOS","pin"=>tv.fingerprint());
        saved.set("key", mem::take(&mut tv.key));
        Response::paired(saved)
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
impl Driver for Television {
    fn reset(&mut self, config: &Json) {
        self.tv.close();
        self.delay = 0;
        self.next = 0;
        self.peer = Peer::pinned(config["host"].text(), config["pin"].text());
        self.key = secret(&Nvs, "tv", config).unwrap_or_default();
    }
    fn period(&self) -> u32 {
        self.delay
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if job.op == Op::Pair {
            return Self::pair(job.data["host"].text(), check);
        }
        let mut response = Response::default();
        if self.key.is_empty() || self.peer.host.is_empty() {
            return response;
        }
        // Only polls reconnect. Never replay a button after reconnecting.
        if job.op == Op::Poll && !self.tv.connected() {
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
        if job.op == Op::Send {
            response = self.send(job, check);
        }
        if job.op == Op::Picture {
            response = match self.tv.picture(job.data["group"].text()) {
                Some(doc) => Response::data(doc),
                None => Response::failed("Check the TV power and selected input."),
            };
        }
        let ready = self.tv.poll(0);
        self.delay = if ready { 30 } else { 3000 };
        let t = now();
        if ready && t < self.next && job.op == Op::Poll && sample.source == self.tv.revision {
            sample.heartbeat = true;
        } else {
            let value = self.tv.observation();
            let keys = self.tv.keys();
            if ready
                && job.op == Op::Poll
                && sample.sampled != 0
                && sample.source == self.tv.revision
                && sample.value == value
                && sample.inputs == *self.tv.ports()
                && sample.keys == keys
            {
                sample.heartbeat = true;
            } else {
                sample.source = self.tv.revision;
                sample.value = value;
                sample.inputs = self.tv.ports().clone();
                sample.keys = keys;
            }
            sample.sampled = t;
            self.next = t + 250;
        }
        response
    }
}

struct Prompt {
    pair: android::Pairing,
    request: Json,
    expires: u64,
}
impl Prompt {
    fn matches(&self, next: &Json) -> bool {
        now() < self.expires
            && ["configuration", "owner", "host", "attempt"]
                .iter()
                .all(|&field| self.request[field] == next[field])
    }
}
#[derive(Default)]
pub(super) struct Shield {
    connection: android::Connection,
    remote: android::Remote,
    delay: u32,
    prompt: Option<Prompt>,
}
impl Shield {
    fn prompt(&mut self, data: &Json, check: &Check) -> Response {
        self.prompt = None;
        let mut pair = android::Pairing::default();
        if pair
            .start(data["host"].text(), "Media Puck", || check.cancelled())
            .is_err()
        {
            return Response::failed("No Shield pairing prompt. Check Android TV Remote Service.");
        }
        self.prompt = Some(Prompt {
            pair,
            request: data.clone(),
            expires: now() + 90000,
        });
        self.delay = 50;
        Response::default()
    }
    fn finish(&mut self, data: &Json, check: &Check) -> Response {
        if !self.prompt.as_ref().is_some_and(|p| p.matches(data)) {
            return Response::failed("Request a fresh pairing code on this Shield.");
        }
        let pending = self.prompt.take().unwrap();
        let Some(pair) = pending
            .pair
            .finish(data["code"].text())
            .filter(|_| !check.cancelled())
        else {
            return Response::failed("Pairing failed. Check the code and try again.");
        };
        let mut profile = obj!("host"=>pair.peer.host,"pin"=>pair.peer.fingerprint,"certificate"=>pair.identity.certificate);
        profile.set("key", pair.identity.key);
        Response::paired(profile)
    }
}
impl Driver for Shield {
    fn reset(&mut self, config: &Json) {
        self.prompt = None;
        self.remote.close();
        self.delay = 0;
        let mut key = secret(&Nvs, "shield", config).unwrap_or_default();
        self.connection = android::Connection {
            peer: Peer::pinned(config["host"].text(), config["pin"].text()),
            identity: Identity {
                certificate: config["certificate"].string(),
                key: mem::take(&mut *key),
            },
        };
    }
    fn period(&self) -> u32 {
        self.delay
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if job.op == Op::StartShield {
            return self.prompt(&job.data, check);
        }
        if job.op == Op::Pair {
            return self.finish(&job.data, check);
        }
        if self.prompt.as_ref().is_some_and(|p| now() >= p.expires) {
            self.prompt = None;
        }
        let mut reply = Response::default();
        if self.connection.identity.key.is_empty() {
            self.delay = if self.prompt.is_some() { 1000 } else { 0 };
            return reply;
        }
        if job.op == Op::Poll && !self.remote.connected() {
            let _ = self.remote.open(&mut self.connection);
        }
        if job.op == Op::Send
            && let Some(submitted) = &job.submitted
            && let Some(revision) = submitted.shield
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
            let remote = &self.remote;
            if job.op == Op::Poll
                && sample.sampled != 0
                && sample.source == remote.revision
                && !sample.value.contains("error")
            {
                sample.heartbeat = true;
            } else {
                sample.source = remote.revision;
                sample.value = obj!("model"=>if remote.model.is_empty(){"Shield"}else{&remote.model},"app_id"=>remote.app,"revision"=>remote.revision);
                if let Some(on) = remote.on {
                    sample.value.set("on", on);
                }
                sample.keys = remote.keys();
            }
            sample.sampled = now();
        }
        reply
    }
}

#[derive(Default)]
pub(super) struct Cast(Option<cast::Monitor>);
impl Driver for Cast {
    fn reset(&mut self, config: &Json) {
        self.0 = config["host"].as_str().map(cast::Monitor::new);
    }
    fn period(&self) -> u32 {
        if self.0.is_some() { 2000 } else { 0 }
    }
    fn run(&mut self, _: &Job, sample: &mut Sample, _: &Check) -> Response {
        if let Some(reader) = &mut self.0 {
            if let Some(value) = reader.read() {
                sample.value = value;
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
pub(super) struct Heos {
    client: Option<media_clients::lan::heos::Observer>,
    until: u64,
}
impl Driver for Heos {
    fn reset(&mut self, data: &Json) {
        self.client = None;
        if let Some(host) = data["host"].as_str() {
            let mut client = media_clients::lan::heos::Observer::default();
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
            let event = client.reading();
            if !event.is_null() {
                sample.value = event.clone();
                sample.sampled = now();
                if event["state"] == "NO_MATCH" {
                    self.client = None;
                }
                return Response::default();
            }
            if now() < self.until {
                return Response::default();
            }
        }
        self.client = None;
        sample.value = obj!("state"=>"UNAVAILABLE");
        sample.sampled = now();
        Response::default()
    }
}
