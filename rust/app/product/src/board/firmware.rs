//! One local upload grant and one local install decision. The HTTPS task
//! borrows the only writer for a single block. No direct request can
//! select a boot slot, even after a complete transfer.
use super::*;
use crate::{
    device::update::Esp,
    platform::{random, task},
};
use inbox::Client;
use puck_controller::view::Payload;
use puck_policy::approval::{Origin, Ticket, Window};
use puck_update::{PREFIX, Review, Source, Target, Writer};
use puck_webmin::IMAGE_BLOCK;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use webmin::Access;

type Image = Box<Writer<Esp>>;
const GONE: &str = "No matching upload. Start again from Firmware.";
const CANCELLED: &str = "Upload cancelled or expired.";

enum Phase {
    Permission,
    Ready(Image),
    Writing,
    Stopping,
    Review(Image, Box<Review>),
    Verifying(Receiver<Result<()>>),
    Restarting(u64),
    Error(String, u64),
    Closed(Option<String>),
}

pub(super) struct UpdateSession {
    request: String,
    window: Window,
    ticket: Ticket,
    code: String,
    transfer: String,
    size: usize,
    expected_hash: String,
    phase: Phase,
}

impl UpdateSession {
    fn committed(&self) -> bool {
        matches!(self.phase, Phase::Verifying(_) | Phase::Restarting(_))
    }

    fn report(&self) -> Json {
        let mut result = json!({"request": self.request, "seconds":self.ticket.deadline.saturating_sub(now()).div_ceil(1000)});
        let state = match &self.phase {
            Phase::Permission => {
                result.set("code", self.code.as_str());
                result.set(
                    "detail",
                    format!(
                        "Allow a {} byte upload. Installation needs a second approval.",
                        self.size
                    ),
                );
                "waiting"
            }
            Phase::Ready(writer) => {
                result.set("transfer", self.transfer.as_str());
                result.set("offset", writer.received());
                result.set("block", IMAGE_BLOCK);
                "ready"
            }
            Phase::Writing => "receiving",
            Phase::Review(_, review) => {
                result["review"] = review.describe();
                "review"
            }
            Phase::Verifying(_) => "verifying",
            Phase::Restarting(_) => "restarting",
            Phase::Error(message, _) | Phase::Closed(Some(message)) => {
                result.set("detail", message.as_str());
                "failed"
            }
            Phase::Stopping | Phase::Closed(None) => "cancelled",
        };
        result.set("state", state);
        result
    }

    fn close(&mut self, room: &mut Room, error: Option<String>) {
        room.pairings.review.cancel(self.ticket.id);
        self.phase = Phase::Closed(error);
        room.dismiss_card();
    }

    fn fail(&mut self, room: &mut Room, message: String) {
        room.pairings.review.cancel(self.ticket.id);
        let guard = DisplayLock::take();
        room.card.show(&guard, "Update stopped");
        room.card.label(&guard, -52, 20, &message);
        room.card
            .label(&guard, 12, 20, "Keeping the current firmware");
        room.card.button(&guard, 0, (0, 117), 154, "Back");
        self.phase = Phase::Error(message, now() + 10000);
    }

    fn authorize(&mut self, room: &mut Room) -> bool {
        room.pairings
            .review
            .finish(
                now(),
                self.ticket.id,
                Origin::Browser(self.window),
                room.editor_generation,
            )
            .is_some()
            && room.idle().is_ok()
    }

    fn renew(&mut self, room: &mut Room) -> Result<()> {
        if !self.authorize(room) {
            return Err(CANCELLED.into());
        }
        self.ticket = room
            .pairings
            .review
            .begin(now(), Origin::Browser(self.window), room.editor_generation)
            .ok_or(CANCELLED)?;
        Ok(())
    }

    fn accept_upload(&mut self, room: &mut Room) -> Result<()> {
        self.renew(room)?;
        let mut writer = Box::new(Writer::new(Esp::default()));
        writer.begin(self.size, Source::Lan)?;
        self.phase = Phase::Ready(writer);
        let guard = DisplayLock::take();
        room.card.show(&guard, "Firmware upload");
        room.card.label(&guard, -70, 20, "Keep the phone connected");
        room.card.progress(&guard, 0);
        room.card.button(&guard, 0, (-83, 117), 148, "Cancel");
        Ok(())
    }

    fn compare(&mut self, room: &mut Room, writer: Image, review: Box<Review>) -> Result<()> {
        // Bind the exact file selected before permission to the bytes
        // staged in this slot. Signature verification remains mandatory.
        let hex = review.sha256();
        if review.file.length != self.size || hex != self.expected_hash {
            return Err("File changed during upload".into());
        }
        self.renew(room)?;
        let guard = DisplayLock::take();
        let card = &mut room.card;
        card.show(&guard, &format!("{} firmware?", review.file.kind.name()));
        card.label(
            &guard,
            -104,
            18,
            &format!(
                "Current   {}   {}",
                review.current.version, review.current.build
            ),
        );
        let next = &review.file.image;
        card.label(
            &guard,
            -74,
            18,
            &format!("New   {}   {}", next.version, next.build),
        );
        card.label(&guard, -37, 16, "Compare SHA-256 in Webmin");
        card.label(&guard, -10, 16, &hex[..32]);
        card.label(&guard, 12, 16, &hex[32..]);
        card.label(&guard, 52, 18, "Signature check pending");
        card.choice(&guard, "Install");
        self.phase = Phase::Review(writer, review);
        Ok(())
    }

    fn install(&mut self, room: &mut Room) -> Result<()> {
        if !self.authorize(room) {
            return Err(CANCELLED.into());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let Phase::Review(mut writer, review) =
            std::mem::replace(&mut self.phase, Phase::Verifying(rx))
        else {
            return Err(GONE.into());
        };
        room.settings.flush();
        {
            let guard = DisplayLock::take();
            room.card.show(&guard, "Verifying update");
            room.card
                .label(&guard, -24, 20, "Keep the puck connected to power");
            room.card
                .label(&guard, 32, 18, "Will restart if the signature is valid");
        }
        task::start("web-install", 32768, 4, move || {
            let _ = tx.send(writer.install(&review));
            WAKE.signal();
        })
    }

    fn tick(&mut self, room: &mut Room, pressed: Option<usize>) -> Result<()> {
        match &self.phase {
            Phase::Verifying(rx) => match rx.try_recv() {
                Ok(result) => {
                    result?;
                    let guard = DisplayLock::take();
                    room.card.show(&guard, "Update verified");
                    room.card.label(&guard, 0, 24, "Restarting...");
                    self.phase = Phase::Restarting(now() + 1800);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => return Err("Verification interrupted".into()),
            },
            Phase::Restarting(at) => {
                if now() >= *at {
                    task::restart();
                }
            }
            Phase::Error(message, until) => {
                if pressed.is_some() || now() >= *until {
                    self.close(room, Some(message.clone()));
                }
            }
            Phase::Closed(_) => {}
            Phase::Writing | Phase::Stopping => {
                if pressed == Some(0) || now() >= self.ticket.deadline {
                    self.phase = Phase::Stopping;
                }
            }
            _ if pressed == Some(0) || now() >= self.ticket.deadline => self.close(room, None),
            Phase::Permission if pressed == Some(1) => self.accept_upload(room)?,
            Phase::Review(..) if pressed == Some(1) => self.install(room)?,
            _ => {}
        }
        Ok(())
    }
}

impl Room {
    pub(super) fn revoke_firmware(&mut self) {
        // Once the local Install press has committed, losing the browser
        // must not interrupt IDF's verify-and-select operation.
        if self.firmware.as_ref().is_some_and(UpdateSession::committed) {
            return;
        }
        if let Some(mut update) = self.firmware.take()
            && !matches!(update.phase, Phase::Closed(_))
        {
            update.close(self, None);
        }
    }

    pub(super) fn firmware_input(&mut self, pressed: Option<usize>) -> bool {
        let Some(mut update) = self.firmware.take() else {
            return false;
        };
        let active = !matches!(update.phase, Phase::Closed(_));
        if active && let Err(e) = update.tick(self, pressed) {
            update.fail(self, e);
        }
        self.firmware = Some(update);
        active
    }

    pub(super) fn update_request(&mut self, user: BrowserId, form: Json) -> Answer {
        let action = form["action"].text();
        let request = form["request"].string();
        let status = matches!(action, "status" | "cancel");
        let window = self.window(
            user,
            if status {
                Access::Status
            } else {
                Access::Current
            },
        )?;
        if status {
            let mut update = self
                .firmware
                .take_if(|u| u.window == window && u.request == request)
                .ok_or_else(|| Problem::conflict(GONE))?;
            if !update.committed()
                && !matches!(update.phase, Phase::Closed(_) | Phase::Error(..))
                && (action == "cancel" || now() >= update.ticket.deadline)
            {
                update.close(self, None);
            }
            let data = update.report();
            self.firmware = Some(update);
            return Ok(data);
        }
        let app = Esp::default();
        let capacity = app.capacity();
        if action == "open" {
            let image = app.current()?;
            return Ok(
                json!({"available":true,"current":image.describe(),"board":image.board,
            "channel":image.channel,"profile":image.profile,"slot":Esp::slot(),"min":PREFIX,"max":capacity}),
            );
        }
        if action != "begin"
            || !(12..=64).contains(&request.len())
            || !request.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            return Err("Choose a firmware file in Webmin.".into());
        }
        let size = form["size"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| (PREFIX..=capacity).contains(n))
            .ok_or("Invalid firmware size.")?;
        let expected_hash = form["sha256"].text();
        if expected_hash.len() != 64
            || !expected_hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("Check the selected firmware file.".into());
        }
        self.idle()?;
        if app.pending() || !self.settings.storage.lock().unwrap().valid() {
            return Err(Problem::conflict(
                "Check startup and the saved settings first.",
            ));
        }
        let guard = DisplayLock::take();
        if self.widget.waiting() || controls::pending() || self.password.deadline() != 0 {
            return Err(Problem::conflict(
                "Close the password and release the dial first.",
            ));
        }
        let ticket = self
            .pairings
            .review
            .begin(now(), Origin::Browser(window), self.editor_generation)
            .ok_or_else(|| Problem::conflict("Finish the current setup request first."))?;
        let update = UpdateSession {
            request,
            window,
            ticket,
            size,
            expected_hash: expected_hash.to_owned(),
            code: format!("{:06}", u32::from_ne_bytes(random::bytes()) % 1_000_000),
            transfer: random::ticket::<16>(),
            phase: Phase::Permission,
        };
        self.begin_card(&guard, "Allow upload?");
        self.card.label(&guard, -86, 20, "Match the code in Webmin");
        self.card.label(&guard, -24, 32, &update.code);
        self.card
            .label(&guard, 35, 18, "You will review before installing");
        self.card.choice(&guard, "Allow");
        let data = update.report();
        self.firmware = Some(update);
        Ok(data)
    }

    fn claim_block(
        &mut self,
        user: BrowserId,
        transfer: &str,
        offset: usize,
        len: usize,
    ) -> Answer<(Ticket, Image, bool)> {
        let window = self.window(user, Access::Status)?;
        let update = self
            .firmware
            .as_mut()
            .filter(|u| u.window == window && u.transfer == transfer && now() < u.ticket.deadline)
            .ok_or_else(|| Problem::conflict(GONE))?;
        let Phase::Ready(writer) = &update.phase else {
            return Err(Problem::conflict(GONE));
        };
        if offset != writer.received() || len != (update.size - offset).min(IMAGE_BLOCK) {
            return Err(Problem::conflict(
                "Unexpected firmware block. Check progress.",
            ));
        }
        let Phase::Ready(writer) = std::mem::replace(&mut update.phase, Phase::Writing) else {
            unreachable!()
        };
        Ok((update.ticket, writer, offset + len == update.size))
    }

    fn finish_block(
        &mut self,
        ticket: Ticket,
        writer: Image,
        result: Result<Option<Box<Review>>>,
    ) -> Answer {
        let mut update = self
            .firmware
            .take_if(|u| u.ticket == ticket && matches!(u.phase, Phase::Writing | Phase::Stopping))
            .ok_or_else(|| Problem::conflict(GONE))?;
        if matches!(update.phase, Phase::Stopping)
            || now() >= ticket.deadline
            || !self.pairings.review.permits(now(), update.window)
        {
            update.close(self, None);
        } else {
            match result {
                Ok(None) => {
                    self.card
                        .progress(&DisplayLock::take(), writer.received() * 100 / update.size);
                    update.phase = Phase::Ready(writer);
                }
                Ok(Some(review)) => {
                    if let Err(e) = update.compare(self, writer, review) {
                        update.fail(self, e);
                    }
                }
                Err(e) => update.fail(self, e),
            }
        }
        let data = update.report();
        self.firmware = Some(update);
        Ok(data)
    }
}

impl Client {
    pub(super) fn stage_block(
        &self,
        user: BrowserId,
        transfer: String,
        offset: usize,
        bytes: &[u8],
    ) -> Answer<Payload> {
        let len = bytes.len();
        let (ticket, mut writer, last) =
            self.call(move |r| r.claim_block(user, &transfer, offset, len))?;
        // Flash erasure, SHA-256 and image I/O run on the HTTPS task.
        // Dropping a disconnected call aborts the writer automatically.
        let result = writer.write(bytes).and_then(|_| {
            if last {
                writer.complete().map(Box::new).map(Some)
            } else {
                Ok(None)
            }
        });
        self.call(move |r| r.finish_block(ticket, writer, result))
            .map(Payload::Data)
    }
}
