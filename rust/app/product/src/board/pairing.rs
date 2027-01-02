//! Setup answers carry opaque poll tickets. The device worker produces a
//! proposal and the room alone may accept it, once, on the original base.
mod forms;
use super::*;
use crate::platform::random::ticket;
use equipment::{Discoveries, Job, Op, Pairing, Reply, Response};
use puck_policy::{approval::Origin, dial::pairing::Effect};

use puck_dial::model::Row;
use puck_equipment::setup::Purpose;
use puck_policy::approval::{Review, Ticket, Window};

#[derive(Default)]
pub(super) struct State {
    pub(super) review: Review,
    pub(super) attempt: Option<Attempt>,
    pub(super) enrollment: Option<assistant::Setup>,
    pub(super) candidates: equipment::Candidates,
    // The queued start request and then the Shield driver own the prompt.
    // Watching it must not extend its lifetime after failure, expiry or reset.
    pub(super) shield_prompt: std::sync::Weak<equipment::ShieldAttempt>,
    pub(super) open_form: String,
}

enum Accepted {
    Dashboard,
    Public(Json),
    Found(Box<Discoveries>),
}

pub(super) struct Attempt {
    ticket: String,
    // The form can cancel before it receives the server's poll ticket.
    form_id: String,
    pub(super) device: Endpoint,
    pub(super) source: Requester,
    grant: Ticket,
    op: Purpose,
    scope: Origin,
    picture: Option<Box<Json>>,
    // A completed browser result can be consumed exactly once by its owner.
    answer: Option<Result<Accepted>>,
}
impl Attempt {
    pub(super) fn deadline(&self) -> Option<u64> {
        self.pending().then_some(self.grant.deadline)
    }
    pub(super) fn pending(&self) -> bool {
        self.answer.is_none()
    }
}

impl Room {
    pub(super) fn cancel_attempt(&mut self) {
        if let Some(a) = self.pairings.attempt.take()
            && a.pending()
        {
            self.pairings.review.cancel(a.grant.id);
        }
    }
    pub(super) fn expire_attempt(&mut self) {
        let Some(a) = self.pairings.attempt.take_if(|a| a.pending()) else {
            return;
        };
        self.pairings.review.cancel(a.grant.id);
        if a.device == Endpoint::Assistant {
            self.pairings.enrollment = None;
        }
        self.bind(a.device);
        self.complete_setup(a, Err("Pairing timed out.".into()));
    }
    pub(super) fn end_setup(&mut self) {
        #[cfg(feature = "emulator")]
        self.close_ir();
        let Some(window) = self.pairings.review.window() else {
            return;
        };
        self.clear_proposal();
        #[cfg(any(feature = "board", feature = "update-trial"))]
        self.revoke_firmware();
        self.pairings.candidates.close_window(window);
        if let Some(a) = self
            .pairings
            .attempt
            .as_ref()
            .filter(|a| a.source.owns(window.owner))
        {
            if a.source.on_dial() {
                self.pending.pairing =
                    Some(PairReport::Failed("Setup closed. Search again.".into()));
            }
            if a.pending() {
                self.bind(a.device);
            }
            self.cancel_attempt();
        }
        self.pairings.review.close(window);
        if self.pairings.shield_prompt.upgrade().is_some() {
            self.bind(Endpoint::Shield);
        }
        self.pairings.enrollment = None;
        self.cursor.authorized();
    }
    // Picture values belong to one TV and AVR route. Compare the video
    // fields separately from volume and keep input generations so that
    // leaving a route and coming back also ends the comparison.
    fn picture_context(&self) -> Json {
        let generation = |id| self.devices.get(id).map_or(0, |d| d.worker.generation());
        let session = format!(
            "{}.{}.{}",
            self.settings.revision(),
            generation(Endpoint::Tv),
            generation(Endpoint::Denon)
        );
        let mut receiver = json!({"input": ""});
        if let Some(r) = self
            .reports
            .for_dial()
            .receiver
            .filter(|r| r.zone.power == denon_client::Power::On)
        {
            receiver.set("input", r.zone.input.as_str());
            if avr_control::Input::from_source(&r.zone.input) != Some(avr_control::Input::Bluetooth)
                && let Some(signal) = &r.signal
            {
                for (key, value) in [
                    ("hdmi_in", &signal.hdmi_in),
                    ("hdmi_out", &signal.hdmi_out),
                    ("hdr_in", &signal.hdr_in),
                    ("hdr_out", &signal.hdr_out),
                ] {
                    if !value.is_empty() {
                        receiver.set(key, value.as_str());
                    }
                }
            }
        }
        json!({"session":session, "receiver":receiver})
    }
    pub(super) fn begin(&mut self, source: Requester, device: Endpoint, job: Job) -> Answer {
        self.begin_form(source, device, job, "")
    }
    pub(super) fn begin_form(
        &mut self,
        source: Requester,
        device: Endpoint,
        mut job: Job,
        form_id: &str,
    ) -> Answer {
        if !self.watch {
            return Err("Resume room updates first.".into());
        }
        if self.pairings.attempt.as_ref().is_some_and(|a| a.pending()) {
            return Err(Problem::conflict(
                "Finish the current setup or cancel it first.",
            ));
        }
        let busy = || Problem::conflict("Device busy or unavailable.");
        let link = self.devices.get(device).ok_or_else(busy)?;
        let op = Purpose::for_job(&job).ok_or("Unexpected setup operation.")?;
        let scope = source
            .origin(op, &self.pairings.review)
            .ok_or_else(|| Problem::new("Confirm the Webmin password to change equipment.", 403))?;
        let grant = self
            .pairings
            .review
            .begin(now(), scope, self.settings.generation)
            .ok_or_else(|| Problem::conflict("Approval expired."))?;
        job.approval = grant.id;
        job.expires = grant.deadline;
        let picture = (op == Purpose::Picture).then(|| {
            if let Some(d) = self
                .devices
                .get(Endpoint::Denon)
                .filter(|d| d.linked() && d.sample.sampled != 0)
            {
                job.sources.receiver = d.worker.pin(&d.sample);
            }
            Box::new(self.picture_context())
        });
        if link.worker.submit(job).is_err() {
            self.pairings.review.cancel(grant.id);
            return Err(busy());
        }
        let key = ticket::<12>();
        self.pairings.attempt = Some(Attempt {
            ticket: key.clone(),
            form_id: form_id.into(),
            device,
            op,
            source,
            scope,
            grant,
            picture,
            answer: None,
        });
        Ok(json!({ "operation": key }))
    }
    pub(super) fn poll(&mut self, browser: &Browser, form: &Json) -> Answer {
        let a = self
            .pairings
            .attempt
            .as_mut()
            .filter(|a| {
                a.source == Requester::Web(browser.id) && form["ticket"] == a.ticket.as_str()
            })
            .ok_or_else(|| Problem::conflict("Operation ended."))?;
        let Some(reply) = a.answer.take() else {
            return Ok(json!({ "operation": a.ticket }));
        };
        self.pairings.attempt = None;
        Ok(match reply? {
            Accepted::Dashboard => self.dashboard(browser),
            Accepted::Public(value) => value,
            Accepted::Found(results) => results.public(),
        })
    }

    fn install_pairing(&mut self, device: Endpoint, profile: Pairing) -> Answer<()> {
        if profile.endpoint() != device {
            return Err("Unexpected device reply.".into());
        }
        if self.settings.saved.receiver_changed(&profile) {
            self.clear_ceiling()?;
        }
        self.settings.saved.save_peer(&Nvs, profile)?;
        Media::sync();
        self.settings.changed();

        self.bind(device);
        Ok(())
    }

    fn accept(&mut self, request: &Attempt, reply: Response) -> Result<Accepted> {
        const FAILED: &str = "Could not finish device setup.";
        match (request.op, reply.result?) {
            (Purpose::Assign | Purpose::Usb, Reply::Account(change)) => {
                change
                    .apply(&Nvs)
                    .and_then(|_| self.save_assistant())
                    .map_err(|_| FAILED)?;
                Ok(Accepted::Dashboard)
            }
            (Purpose::Usb, Reply::Empty) => Ok(Accepted::Dashboard),
            (Purpose::Pair(target), Reply::Paired(profile)) if request.device == target => {
                self.install_pairing(request.device, *profile)
                    .map_err(|_| FAILED)?;
                Ok(Accepted::Dashboard)
            }
            (Purpose::Inputs, Reply::Inputs(items)) if !items.is_empty() => {
                Ok(Accepted::Public(equipment::scene_inputs(
                    &items,
                    &self.settings.wheel()["scenes"],
                    reports::seconds(),
                )))
            }
            (Purpose::Inputs, Reply::Inputs(_) | Reply::Empty) => {
                Err("Receiver did not return its input list.".into())
            }
            (Purpose::Picture, Reply::Picture(p)) => {
                let mut result = self.picture_context();
                if request.picture.as_deref() != Some(&result) {
                    return Err("Source changed during the picture check. Read again.".into());
                }
                result["tv"] = json!({"model":p.model,"input":p.input,"app":p.app,"sound":p.sound});
                result.set("checked", reports::seconds());
                result["settings"] = p.settings;
                Ok(Accepted::Public(result))
            }
            (Purpose::StartShield, Reply::Empty) => Ok(Accepted::Public(Json::object())),
            (Purpose::Discover, Reply::Found(devices)) => Ok(Accepted::Found(devices)),
            (Purpose::Account | Purpose::Catalog, Reply::Public(doc)) => Ok(Accepted::Public(doc)),
            _ => Err(FAILED.into()),
        }
    }
    fn clear_ceiling(&mut self) -> Answer<()> {
        let mut wheel = self.settings.wheel().clone();
        wheel["volume_ceiling_db"] = Json::Null;
        self.settings.apply(&wheel, Default::default())?;
        self.configure()
    }
    pub(super) fn received(
        &mut self,
        device: Endpoint,
        purpose: Purpose,
        approval: u64,
        response: Response,
    ) {
        let Some(a) = self.pairings.attempt.take_if(|a| {
            a.pending() && a.device == device && a.op == purpose && a.grant.id == approval
        }) else {
            return;
        };
        let result = if self
            .pairings
            .review
            .finish(now(), a.grant.id, a.scope, self.settings.generation)
            .is_none()
        {
            if device == Endpoint::Assistant {
                self.pairings.enrollment = None;
            }
            self.bind(device);
            Err("Approval expired. Check settings and try again.".into())
        } else {
            self.accept(&a, response)
        };
        self.complete_setup(a, result);
    }

    fn complete_setup(&mut self, mut attempt: Attempt, result: Result<Accepted>) {
        match attempt.source {
            Requester::Usb => {
                if let Err(error) = result {
                    self.settings.warning = error;
                }
            }
            Requester::Web(_) => {
                attempt.answer = Some(result);
                self.pairings.attempt = Some(attempt);
            }
            Requester::Panel | Requester::Mirror(_) => {
                let window = match attempt.scope {
                    Origin::Browser(window) => Some(window),
                    Origin::Read | Origin::Local => None,
                };
                self.pending.pairing = Some(match result {
                    Err(error) => PairReport::Failed(error),
                    Ok(Accepted::Found(devices)) => self.found_devices(*devices, window),
                    Ok(_) => PairReport::Saved,
                });
            }
        }
    }
    fn found_devices(&mut self, result: Discoveries, window: Option<Window>) -> PairReport {
        let candidates = &mut self.pairings.candidates;
        candidates.replace(result, self.settings.generation, window, ticket::<6>);
        let rows = candidates
            .labels()
            .map(|choice| {
                let note = format!("IP ending in .{}", choice.last_octet);
                Row {
                    id: choice.id.to_owned(),
                    ..Row::new(choice.name, &note, true)
                }
            })
            .collect();
        PairReport::Matches(rows)
    }

    pub(super) fn pairing(&mut self, request: live::PairChoice, browser: bool) {
        let _span = timing::Span::new("pair");
        if let Err(e) = self.dial_pair(request, browser) {
            self.pending.pairing = Some(PairReport::Failed(e.message));
        }
    }
    fn dial_pair(&mut self, request: live::PairChoice, browser: bool) -> Answer<()> {
        let device = request.device;
        match request.effect {
            Effect::Cancel => {
                self.pairings.candidates.clear();
                self.pending.pairing = None;
                if let Some(a) = self
                    .pairings
                    .attempt
                    .as_ref()
                    .filter(|a| a.source.on_dial())
                {
                    self.bind(a.device);
                    self.cancel_attempt();
                }
                return Ok(());
            }
            Effect::Form => {
                self.pairings.open_form = device.into();
                return Ok(());
            }
            _ => {}
        }
        let source = if browser {
            let id = self
                .control_browser
                .filter(|id| self.pairings.review.window_for(*id).is_some())
                .ok_or_else(|| Problem::new("Unlock setup first.", 403))?;
            Requester::Mirror(id)
        } else {
            Requester::Panel
        };
        if request.effect == Effect::Find {
            self.pairings.candidates.clear();
            let target = Endpoint::named(device)
                .filter(|id| matches!(id, Endpoint::Tv | Endpoint::Denon))
                .ok_or("Unknown device type.")?;
            self.begin(
                source,
                Endpoint::Discovery,
                Job::new(Op::Discover(Some(target))),
            )?;
        } else if request.effect == Effect::Connect {
            let row = self
                .pairings
                .candidates
                .take(
                    &request.id,
                    device,
                    self.settings.generation,
                    self.pairings.review.window(),
                )
                .ok_or("Search again.")?;
            let old = self.settings.saved.address(row.device);
            if !old.is_empty() && row.host != old {
                return Err("Review change in Webmin.".into());
            }
            self.pair_device(source, row.device, &row.host, &row.name, "", "")?;
        }
        Ok(())
    }
}
