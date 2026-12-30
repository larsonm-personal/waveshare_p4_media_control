use crate::{Check, Driver, Job, Op, ReceiverPoll, Reply, Reservation, Response, Sample, Shown};
use denon_client::Reading;
use denon_client::{Command, MENU_PORT, MenuKey, Power, Receiver, SendResult};
use media_transport::now;
use puck_profiles::{Pairing, Subscription};
use puck_room::device::{Order, Outcome, volume};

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
pub struct Avr {
    client: Option<Receiver>,
    poll: ReceiverPoll,
    delay: u32,
}
impl Avr {
    fn send(client: &mut Receiver, job: &Job, check: &Check) -> Outcome {
        let Some(submitted) = job.submitted.as_ref() else {
            return Outcome::Blocked;
        };
        if matches!(submitted.order, Order::Read) {
            return Outcome::Read;
        }
        let (Some(cmd), Shown::Receiver(shown)) = (command(&submitted.order), &submitted.shown)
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
impl Driver for Avr {
    fn reset(&mut self, subscription: &Subscription) {
        if let Subscription::Denon(profile) = subscription {
            self.poll.reset(&profile.model);
            self.client = Some(Receiver::new(&profile.host, &profile.model, 8080));
        } else {
            self.poll.reset("");
            self.client = None;
        }
        self.delay = 0;
    }
    fn period(&self) -> u32 {
        self.delay
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if let Op::PairDenon { host, model } = &job.op {
            return if Receiver::new(host, model, 8080).read_zone().is_some() {
                Response::paired(Pairing::Denon {
                    host: host.clone(),
                    model: model.clone(),
                })
            } else {
                Response::failed("Cannot verify this receiver. Check the address and model.")
            };
        }
        let mut reply = Response::default();
        let Some(client) = &mut self.client else {
            return reply;
        };
        if matches!(job.op, Op::Inputs) {
            return Response::reply(Reply::Inputs(client.inputs(MENU_PORT).unwrap_or_default()));
        }
        if matches!(job.op, Op::Send) {
            reply.delivery = Self::send(client, job, check);
        }
        let start = now();
        if matches!(job.reservation, Reservation::Level(_)) || matches!(job.op, Op::Route) {
            let zone = client.read_zone();
            let exact = zone.as_ref().and_then(volume::sample);
            if matches!(job.op, Op::Route)
                && zone.as_ref().is_some_and(|z| z.view().can_read_signal())
            {
                reply.delivery = Outcome::Checked;
            }
            self.delay = self.poll.publish(
                sample,
                zone.map(|zone| Reading { zone, signal: None }),
                start,
                now(),
                true,
                client.session(),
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
            self.delay = self
                .poll
                .publish(sample, reading, start, now(), false, client.session());
        }
        reply
    }
}
