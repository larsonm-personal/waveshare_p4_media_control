use super::*;
use media_clients::denon::{Command, MENU_PORT, MenuKey, Power, Receiver, SendResult};

fn command(order: &Order) -> Option<Command> {
    Some(match order {
        Order::Volume { db, ceiling } if db <= ceiling => Command::SetVolume(*db),
        Order::Mute { muted, .. } => Command::SetMute(*muted),
        Order::ReceiverPower(on) => Command::Power(if *on { Power::On } else { Power::Standby }),
        Order::ReceiverMenu(key) => Command::MenuKey(MenuKey::named(key)?),
        Order::ReceiverInput(input) => Command::setting("input", input)?,
        Order::Audio(c) => *c,
        Order::Compression(c) => Command::Compression(*c),
        _ => return None,
    })
}
#[derive(Default)]
pub(super) struct Avr {
    client: Option<Receiver>,
    model: String,
    delay: u32,
    revision: u32,
    previous: Option<Reading>,
    diagnostics: u64,
}
impl Avr {
    fn observe(
        &mut self,
        sample: &mut Sample,
        mut reading: Option<Reading>,
        start: u64,
        zone_only: bool,
    ) {
        let same = self
            .previous
            .as_ref()
            .zip(reading.as_ref())
            .is_some_and(|(a, b)| a.zone.same_source(&b.zone));
        if !same && (self.previous.is_some() || reading.is_some()) {
            self.revision = self.revision.wrapping_add(1);
        }
        if zone_only && same {
            if let Some(r) = &mut reading {
                r.signal = self.previous.take().and_then(|p| p.signal);
            }
        } else {
            self.diagnostics = start;
        }
        if reading.as_ref().is_none_or(|r| r.signal.is_none()) {
            self.diagnostics = 0;
        }
        self.previous = reading;
        *sample = Sample {
            sampled: start,
            received: now(),
            source: self.revision,
            signal_at: self.diagnostics,
            ..Sample::default()
        };
        let Some(previous) = &self.previous else {
            sample.value = obj!("error"=>"Receiver unavailable. Power unknown.");
            self.delay = 4000;
            return;
        };
        sample.value = crate::live::public_reading(previous);
        sample.value.set("model", self.model.as_str());
        if previous.zone.power == Power::On {
            sample.keys = json!([
                "input",
                "volume_up",
                "volume_down",
                "mute",
                "compression",
                "menu"
            ]);
        }
        self.delay = if zone_only
            && (self.diagnostics == 0 || sample.received.saturating_sub(self.diagnostics) >= 3000)
        {
            250
        } else {
            2000
        };
    }
    fn send(client: &mut Receiver, job: &Job, check: &Check) -> Outcome {
        let Some(submitted) = job.submitted.as_ref() else {
            return Outcome::Blocked;
        };
        if matches!(submitted.order, Order::Read) {
            return Outcome::Read;
        }
        let (Some(cmd), Some(shown)) = (command(&submitted.order), submitted.receiver.as_ref())
        else {
            return Outcome::Blocked;
        };
        if job.expires <= now()
            || check.cancelled()
            || matches!(cmd, Command::Compression(_)) && shown.signal.is_none()
        {
            return Outcome::Blocked;
        }
        match client.send_if_unchanged(
            cmd,
            &shown.zone,
            job.expires,
            || check.cancelled(),
            shown.signal.as_ref(),
        ) {
            SendResult::Acknowledged => Outcome::Sent,
            SendResult::Uncertain => Outcome::Uncertain,
            SendResult::Skipped => Outcome::Blocked,
        }
    }
}
fn open(profile: &Json) -> Receiver {
    Receiver::new(profile["host"].text(), profile["model"].text(), 8080)
}
impl Driver for Avr {
    fn reset(&mut self, config: &Json) {
        *self = Self {
            revision: self.revision.wrapping_add(1),
            model: config["model"].string(),
            client: config.contains("host").then(|| open(config)),
            ..Self::default()
        };
    }
    fn period(&self) -> u32 {
        self.delay
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if job.op == Op::Pair {
            return if open(&job.data).read_zone().is_some() {
                Response::paired(job.data.clone())
            } else {
                Response::failed("Cannot verify this receiver. Check the address and model.")
            };
        }
        let mut reply = Response::default();
        let Some(client) = &mut self.client else {
            return reply;
        };
        if job.op == Op::Inputs {
            for item in client.inputs(MENU_PORT).unwrap_or_default() {
                reply.value[item.source] =
                    json!({"label":item.label,"visible":item.visible,"hdmi_port":item.hdmi_port});
            }
            return reply;
        }
        if job.op == Op::Send {
            reply.delivery = Self::send(client, job, check);
        }
        let start = now();
        if matches!(job.reservation, Reservation::Level(_)) || job.op == Op::Route {
            let zone = client.read_zone();
            let exact = zone.as_ref().and_then(volume::sample);
            if job.op == Op::Route && zone.as_ref().is_some_and(|z| z.view().can_read_signal()) {
                reply.delivery = Outcome::Checked;
            }
            self.observe(
                sample,
                zone.map(|zone| Reading { zone, signal: None }),
                start,
                true,
            );
            if let Reservation::Level(ticket) = job.reservation {
                reply.evidence = volume::Evidence {
                    operation: ticket.operation,
                    receipt: start,
                    started: start,
                    received: sample.received,
                    sample: exact,
                    source: 0,
                };
            }
        } else {
            let reading = client.read();
            self.observe(sample, reading, start, false);
        }
        reply
    }
}
