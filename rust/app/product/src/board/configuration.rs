//! Authenticated public settings. Drafts and profile compilation live on
//! the server task. Only the room can open a local prompt or commit it.
use super::*;
use crate::{lvgl::Metrics, platform::random};
use inbox::Client;
use puck_config::{Edit, editor, files};
use puck_controller::view::{PageDraft, Payload};
use puck_policy::approval::{Origin, Ticket, Window};
use webmin::Access;

const STALE: &str = "Settings changed. Close this editor and reopen it.";
const CLOSED: &str = "Unlock setup again to edit settings.";

pub(super) struct Proposal {
    request: String,
    ticket: Ticket,
    window: Window,
    revision: String,
    edit: Option<Box<Edit>>,
    state: &'static str,
    changes: String,
    detail: String,
    code: String,
}

impl Proposal {
    fn report(&self) -> Json {
        json!({"request":self.request, "state":self.state, "changes":self.changes, "detail":self.detail, "code":self.code,
            "seconds":self.ticket.deadline.saturating_sub(now()).div_ceil(1000)})
    }
}

impl Room {
    pub(super) fn window(&mut self, user: BrowserId, access: Access) -> Answer<Window> {
        self.authorize_browser(user, access)?
            .window
            .ok_or_else(|| Problem::new(CLOSED, 403))
    }

    fn check_draft(&mut self, window: Window, version: &str) -> Answer<()> {
        if self.window(window.owner, Access::Current)? != window || self.draft_version() != version
        {
            return Err(Problem::conflict(STALE));
        }
        Ok(())
    }

    pub(super) fn idle(&self) -> Answer<()> {
        if self.cursor.run() != 0
            || self.cursor.busy()
            || self.dial.local_contact()
            || self.dial.has_input()
            || self.devices.values().any(|d| d.worker.busy())
            || self.operations() != policy::Operations::default()
            || self
                .pairings
                .attempt
                .as_ref()
                .is_some_and(pairing::Attempt::pending)
            || self.pairings.shield_prompt.upgrade().is_some()
            || self.capture.active()
        {
            return Err(Problem::conflict(
                "Finish the current control or pairing first.",
            ));
        }
        Ok(())
    }

    pub(super) fn begin_card(&mut self, guard: &DisplayLock, title: &str) {
        controls::takeover();
        self.controls.fetch_add(1, Ordering::AcqRel);
        self.control_browser = None;
        self.cursor.authorized();
        self.password
            .update(guard, None, &self.settings.saved, now());
        self.card.show(guard, title);
    }

    pub(super) fn dismiss_card(&mut self) {
        let guard = DisplayLock::take();
        self.card.hide(&guard);
        self.password
            .update(&guard, self.dial.login_slot(), &self.settings.saved, now());
        self.cursor.authorized();
        self.pending.refresh = true;
    }

    fn propose(
        &mut self,
        window: Window,
        request: String,
        revision: String,
        changes: String,
        restore: bool,
        edit: Box<Edit>,
    ) -> Answer {
        self.idle()?;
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
        let code = format!("{:06}", u32::from_ne_bytes(random::bytes()) % 1_000_000);
        self.begin_card(
            &guard,
            if restore {
                "Restore backup?"
            } else {
                "Save changes?"
            },
        );
        let detail = if restore {
            format!("Replace {changes}. Volume will be disabled.")
        } else {
            editor::summary(self.settings.wheel(), &edit.next.wheel, &changes)
        };
        self.card
            .label(&guard, -85, 20, if restore { &changes } else { &detail });
        self.card.label(
            &guard,
            -34,
            20,
            if restore {
                "Volume will be disabled"
            } else {
                "Match the code in Webmin"
            },
        );
        self.card.label(&guard, 24, 32, &code);
        self.card
            .choice(&guard, if restore { "Restore" } else { "Save" });
        let proposal = Proposal {
            request,
            ticket,
            window,
            revision,
            changes,
            detail,
            edit: Some(edit),
            state: "waiting",
            code,
        };
        let data = proposal.report();
        self.proposal = Some(proposal);
        Ok(data)
    }

    fn activate(&mut self, edit: Edit) -> Result<()> {
        let roles = edit.next.model.plan.roles != self.settings.installed.model.plan.roles;
        self.settings.install(edit, Default::default())?;
        self.settings.changed();
        if roles {
            self.pairings.enrollment = None;
            self.bind(Endpoint::Assistant);
            self.observe(now());
            if self.settings.assistant_files(true).is_err() {
                self.settings.warning =
                    "Settings saved. Check the Home Assistant file on USB.".into();
            }
        }
        self.configure().map_err(|e| e.message)
    }

    fn resolve(&mut self, approve: bool) {
        let Some(mut proposal) = self.proposal.take() else {
            return;
        };
        if let Some(edit) = proposal.edit.take() {
            let valid = self
                .pairings
                .review
                .finish(
                    now(),
                    proposal.ticket.id,
                    Origin::Browser(proposal.window),
                    self.editor_generation,
                )
                .is_some();
            self.dismiss_card();
            proposal.state = if !approve
                || !valid
                || self.draft_version() != proposal.revision
                || self.idle().is_err()
            {
                "cancelled"
            } else if self.activate(*edit).is_ok() {
                "saved"
            } else {
                "failed"
            };
        }
        self.proposal = Some(proposal);
    }

    pub(super) fn clear_proposal(&mut self) {
        self.resolve(false);
        self.proposal = None;
    }

    pub(super) fn card_input(&mut self, web: &mut inbox::Listener) -> bool {
        let menu =
            self.password.deadline() != 0 && self.password.take_access(&DisplayLock::take(), now());
        if menu && !self.card.visible() {
            self.open_access();
        }
        if !self.card.visible() {
            return false;
        }
        let pressed = self.card.take(&DisplayLock::take());
        #[cfg(feature = "emulator")]
        if self.infrared.active() {
            self.ir_input(pressed, controls::steps());
            return true;
        }
        controls::steps();
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if self.player.as_ref().is_some_and(player::Panel::active) {
            self.player_input(pressed);
            return true;
        }
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if self.bluetooth.active() {
            self.bluetooth_input(pressed);
            return true;
        }
        #[cfg(any(feature = "board", feature = "network-trial"))]
        if self.phone.is_some() {
            self.phone_input(web, pressed);
            return true;
        }
        #[cfg(any(feature = "board", feature = "update-trial"))]
        if self.firmware_input(pressed) {
            return true;
        }
        if self.access.is_some() {
            self.access_input(web, pressed);
            return true;
        }
        if let Some(p) = self.proposal.as_ref().filter(|p| p.edit.is_some())
            && (pressed.is_some() || now() >= p.ticket.deadline)
        {
            self.resolve(pressed == Some(1));
        }
        true
    }

    fn status(&mut self, user: BrowserId, request: &str, cancel: bool) -> Answer {
        let owner = self.window(user, Access::Status)?;
        let p = self
            .proposal
            .as_ref()
            .filter(|p| p.window == owner && p.request == request)
            .ok_or_else(|| Problem::conflict("No matching review. Check the saved settings."))?;
        if cancel || now() >= p.ticket.deadline {
            self.resolve(false);
        }
        Ok(self.proposal.as_ref().unwrap().report())
    }
}

impl Client {
    pub(super) fn configuration(&self, user: BrowserId, form: Json) -> Answer<Payload> {
        let action = form["action"].text();
        let request = form["request"].string();
        if matches!(action, "status" | "cancel") {
            let cancel = action == "cancel";
            return self
                .call(move |r| r.status(user, &request, cancel))
                .map(Payload::Data);
        }
        let name = form["section"].text();
        let restore = name == "restore";
        let review = action == "review";
        let render = action == "preview" && matches!(name, "display" | "scenes");
        let (window, base, revision, draft) = self.call(move |r| {
            let window = r.window(user, Access::Current)?;
            Ok((
                window,
                r.settings.installed.clone(),
                r.draft_version(),
                render.then(|| PageDraft::new(&r.dial)),
            ))
        })?;
        let key = format!("{revision}-{}", window.id);
        if action == "open" {
            let data = match name {
                "backup" => editor::backup(&base),
                "restore" => Json::Null,
                _ => editor::document(&base.wheel, name)?,
            };
            return Ok(Payload::Data(json!({"revision":key,"data":data})));
        }
        if form["revision"] != key {
            return Err(Problem::conflict(STALE));
        }
        if !matches!(name, "display" | "scenes" | "room" | "restore")
            || !matches!(action, "preview" | "review")
        {
            return Err("Choose an editor or a backup file.".into());
        }
        let text = form["draft"].as_str().ok_or("Missing settings draft.")?;
        let edit = Box::new(editor::prepare(&base, name, text, window.id)?);
        let changes = files::changes(&base.wheel, &edit.next.wheel, window.id, window.id)?;
        if edit.next.model.plan.roles != base.model.plan.roles {
            puck_profiles::account::Account::load(&Nvs, &edit.next.model.plan.roles).map_err(
                |_| "Check switch assignments in Home Assistant before changing these roles.",
            )?;
        }
        if edit.next.wheel["remotes"] != base.wheel["remotes"] {
            let wheel = edit.next.wheel.clone();
            let inputs = self.call(move |r| Ok(r.settings.artwork(&wheel["remotes"])?))?;
            Settings::prepare(
                &edit.next.wheel["remotes"],
                &inputs,
                &Default::default(),
                None,
            )
            .map_err(|_| "Check the remote profiles, buttons and artwork on this puck.")?;
        }
        if review {
            if changes.is_empty() {
                return Err("No changes to save.".into());
            }
            if !(12..=64).contains(&request.len())
                || !request.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                return Err("Missing review number.".into());
            }
            return self
                .call(move |r| {
                    r.check_draft(window, &revision)?;
                    r.propose(window, request, revision, changes, restore, edit)
                })
                .map(Payload::Data);
        }
        let reply = if let Some(draft) = draft {
            Payload::Pages(draft.configuration(&edit.next.model, &Metrics, DisplayLock::take)?)
        } else {
            Payload::Data(json!({"changes":changes}))
        };
        self.call(move |r| r.check_draft(window, &revision))?;
        Ok(reply)
    }
}
