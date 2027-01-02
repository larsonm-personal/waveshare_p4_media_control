//! A physical release already passed the viewer's single-use check.
//! Browser coordinates and named shortcuts need a fresh lookup.
use super::*;
use avr_control::owned::Reading as Receiver;
use avr_control::{Command, Input};
use puck_policy::{
    bindings::{self, Device, catalog::Verb},
    routing::Delivery,
};

pub(super) enum Selection<'a> {
    Named { role: &'static str, id: &'a str },
    At { device: Device, x: f64, y: f64 },
    Release(Press),
}

impl Selection<'_> {
    fn role(&self) -> &'static str {
        match self {
            Self::Named { role, .. } => role,
            Self::At { device, .. } => device.role(),
            Self::Release(press) => press.device.role(),
        }
    }
}

enum CommandRequest {
    Send(Order),
    Control(Key),
    Compression(Compression),
}

/// Receiver operations need evidence from the current input and signal.
fn api_command(
    verb: Verb,
    role: &str,
    value: &str,
    receiver: Option<&Receiver>,
) -> Result<CommandRequest> {
    use CommandRequest::{Control, Send};
    let order = match verb {
        Verb::Compression => {
            let r = receiver.ok_or("API unavailable")?;
            let level = Compression::named(value).ok_or("Unknown DRC level")?;
            if !room::valid_reading(r) {
                return Err("Check Denon signal".into());
            }
            if let Some(why) = r.compression_block(Some(level)) {
                return Err(format!("DRC / {why}"));
            }
            return Ok(CommandRequest::Compression(level));
        }
        Verb::Menu => Order::ReceiverMenu(value.into()),
        Verb::ReceiverInput => {
            let r = receiver.ok_or("API unavailable")?;
            let source = Input::from_source(value).ok_or("API unavailable")?;
            if !room::valid_reading(r) {
                return Err("Check Denon input".into());
            }
            match r.matches(Command::Input(source)) {
                Some(true) => return Err("Already set".into()),
                None => return Err("Check Denon input".into()),
                Some(false) => Order::ReceiverInput(value.into()),
            }
        }
        Verb::TvInput => Order::TvInput(value.into()),
        Verb::Key | Verb::Player => match role {
            "tv" => Order::TvKey(value.into()),
            "shield" => Order::ShieldKey(value.into()),
            _ => return Err("API unavailable".into()),
        },
        Verb::Mute => return Ok(Control(Key::Mute)),
        Verb::Louder => return Ok(Control(Key::Louder)),
        Verb::Quieter => return Ok(Control(Key::Quieter)),
        _ => return Err("API unavailable".into()),
    };
    Ok(Send(order))
}

impl Dial {
    pub(super) fn select_key(
        &mut self,
        api: Option<&DeviceKeys<'_>>,
        selection: Selection<'_>,
    ) -> Option<Compression> {
        match self.handset_request(api, selection) {
            Ok(CommandRequest::Send(order)) => self.pending.action = Some(order),
            Ok(CommandRequest::Control(key)) => self.press(key),
            Ok(CommandRequest::Compression(level)) => return Some(level),
            Err(why) => self.pending.feedback = why,
        }
        None
    }

    fn handset_request(
        &mut self,
        api: Option<&DeviceKeys<'_>>,
        selection: Selection<'_>,
    ) -> Result<CommandRequest> {
        let role = selection.role();
        let label = &mut self.handset_key;
        label.clear();
        label.push_str(role);
        self.notify = self.panel.role() == role;
        if let Selection::Named { id, .. } = &selection {
            self.notify = true;
            label.push_str(" / ");
            label.push_str(id);
        }
        self.pending.handset = role.into();
        let map = self.panel.installed(role).ok_or("Remote unavailable")?;
        let profile = &map.record.profile;
        let slot = match &selection {
            Selection::Release(press) => press.index,
            Selection::Named { id, .. } => profile
                .buttons
                .iter()
                .position(|button| button.id == *id)
                .ok_or("Key hidden or missing")?,
            Selection::At { x, y, .. } => profile.hit(*x, *y).ok_or("No key")?,
        };
        let key = profile.buttons.get(slot).ok_or("No key")?;
        if !matches!(selection, Selection::Named { .. }) {
            label.push_str(" / ");
            label.push_str(&key.id);
        }
        let (verb, via) = match selection {
            Selection::Release(press) => (press.verb, press.via),
            _ => self
                .panel
                .resolve(role, slot, api, self.scene.pending() || self.direct.busy())
                .ok_or("Remote unavailable")?,
        };

        let value = key.value.as_str();
        if key.action == bindings::Action::Key && key.id != value {
            label.push_str(" -> ");
            label.push_str(value);
        }
        let prefix = match verb {
            Verb::Compression => "Denon / DRC ",
            Verb::ReceiverInput => "Denon / ",
            Verb::TvInput => "LG / ",
            Verb::Mute | Verb::Louder | Verb::Quieter if role != "receiver" => "Denon / ",
            _ => "",
        };
        if !prefix.is_empty() {
            label.push_str(" -> ");
            label.push_str(prefix);
            label.push_str(value);
        }
        match via {
            Delivery::Infrared => {
                let ir = map.emitter.emit(&key.id).ok_or("No IR command")?;
                Ok(CommandRequest::Send(Order::Infrared(ir)))
            }
            Delivery::Api => api_command(verb, role, value, self.players.receiver.as_deref()),
            // A working webOS connection still has no TV level control.
            // Explicit Denon assignments use their own verbs and guards.
            Delivery::NoApi | Delivery::RequiresApi
                if role == "tv" && verb == Verb::Key && bindings::is_volume_key(value) =>
            {
                Err("TV volume unavailable".into())
            }
            Delivery::RequiresApi
                if key.action == bindings::Action::Key
                    && bindings::catalog::explicit_ir_only(profile.device, &key.id) =>
            {
                Err("Tray IR not assigned".into())
            }
            Delivery::NoApi
                if profile.device == Device::Disc
                    && matches!(verb, Verb::Key | Verb::Player | Verb::Infrared) =>
            {
                Err("Disc keys need IR".into())
            }
            other => Err(reason(other).into()),
        }
    }

    fn handset_feedback(&mut self, message: &str, now: u64) {
        self.scene
            .host
            .log
            .line(now, format!("{} - {message}", self.handset_key));
        self.handset_key.clear();
        self.pending.feedback = message.into();
    }
    pub(super) fn finish_handset(
        &mut self,
        received: &Receipts,
        now: u64,
        compression: Option<Compression>,
        satisfied: bool,
    ) {
        if !self.pending.handset.is_empty() && self.pending.action.is_none() {
            let msg = std::mem::take(&mut self.pending.feedback);
            // A single turn may also contain readback for the previous
            // key. Only this selection's own outcome belongs to the press.
            let already = compression.is_some()
                && self.direct.status.selected
                && self.direct.status.outcome == puck_policy::direct::Outcome::Already;
            if msg == "Already set" || already {
                self.feedback.already();
            } else if !msg.is_empty() {
                self.feedback.blocked(&msg);
            }
            self.handset_feedback(
                if already {
                    "Already set"
                } else if msg.is_empty() {
                    "Check volume limit"
                } else {
                    &msg
                },
                now,
            );
        }
        if !received.handset.is_empty() && !received.handset_key.label.is_empty() {
            self.handset_key.clone_from(&received.handset_key.label);
            let confirmed = satisfied && received.buttons.answer().is_some();
            self.handset_feedback(
                if confirmed {
                    "API confirmed"
                } else {
                    &received.handset
                },
                now,
            );
        }
    }
}
