//! Validate public edits on the HTTP task. Recheck the private generation
//! and current permission on the controller immediately before activation.
use super::*;
use crate::lvgl::Metrics;
use inbox::Client;
use puck_config::{Edit, editor};
use puck_controller::view::PageDraft;
use puck_controller::view::Payload;
use webmin::Access;

const STALE: &str = "Reopen Edit buttons.";
const BAD: &str = "Check the page actions and exits. Saved buttons are unchanged.";
const CHANGED: &str = "The receiver or limit changed. Try again.";
impl Room {
    pub(super) fn draft_version(&self) -> String {
        format!(
            "{}-{}-{}",
            self.settings.revision(),
            self.settings.generation,
            self.editor_generation
        )
    }
    pub(super) fn button_form(&self) -> Answer {
        let paired = editor::Paired {
            denon: self.settings.saved.paired(Endpoint::Denon),
            shield: self.settings.saved.paired(Endpoint::Shield),
        };
        let mut doc = self.dial.button_form(self.settings.wheel(), paired);
        doc.set("revision", self.draft_version());
        Ok(doc)
    }
    /// A restore or a replacement can produce the same address and
    /// settings. Review changes in the current unlocked setup window.
    pub(super) fn setup_revision(&self, window_id: u64) -> String {
        format!("{}-{window_id}", self.draft_version())
    }

    pub(super) fn volume_limit(&self, window_id: u64) -> Json {
        let Some((host, model)) = self.settings.saved.receiver() else {
            return Json::Null;
        };
        let revision = self.setup_revision(window_id);
        json!({"host": host, "model": model, "db": self.settings.wheel()["volume_ceiling_db"], "revision": revision})
    }
}
impl Client {
    pub(super) fn buttons(&self, user: BrowserId, form: Json) -> Answer<Payload> {
        let revision = form["revision"].string();
        let expected = revision.clone();
        let preview = form["action"] == "preview";
        let (base, generation, draft) = self.call(move |r| {
            r.authorize_browser(user, Access::Current)?;
            if expected != r.draft_version() {
                return Err(Problem::conflict(STALE));
            }
            let draft = preview.then(|| PageDraft::new(&r.dial));
            Ok((r.settings.installed.clone(), r.editor_generation, draft))
        })?;
        let text = form["draft"]
            .as_str()
            .filter(|v| v.len() <= 16384 && (preview || form["action"] == "apply"))
            .ok_or("Check the page definition.")?;
        let mut span = timing::Span::new("editor");
        let (result, edit) = if let Some(preview) = draft {
            let body = preview
                .evaluate(&base, text, generation, &Metrics, DisplayLock::take)
                .map_err(|_| BAD)?;
            (Payload::Pages(body), None)
        } else {
            let edit = Edit::pages(&base, text, generation, generation).map_err(|_| BAD)?;
            (Payload::Data(Json::object()), Some(edit))
        };
        span.finish();
        self.call_named("publish", move |r| {
            r.authorize_browser(user, Access::Current)?;
            if r.in_setup() {
                return Err(Problem::conflict("Finish setup on the puck."));
            }
            if revision != r.draft_version() || base.wheel != r.settings.installed.wheel {
                return Err(Problem::conflict(STALE));
            }
            if let Some(edit) = edit {
                r.settings.install(edit, Default::default())?;
                r.settings.changed();
                r.configure()?;
            }
            Ok(())
        })?;
        Ok(result)
    }
    pub(super) fn limit(&self, user: BrowserId, mut form: Json) -> Answer<Payload> {
        let previous = form["previous"].take();
        let (browser, base, revision, window) = self.call(move |r| {
            let browser = r.authorize_browser(user, Access::Current)?;
            let Some(window) = browser.window else {
                return Err(Problem::new(
                    "Confirm the Webmin password to change equipment.",
                    403,
                ));
            };
            if !editor::matches_receiver(&r.volume_limit(window.id), &previous) {
                return Err(Problem::conflict(CHANGED));
            }
            Ok((
                browser,
                r.settings.installed.clone(),
                r.draft_version(),
                window,
            ))
        })?;
        let db = form.get("db").ok_or("Choose a volume limit.")?;
        let edit = if editor::same_ceiling(db, &base.wheel["volume_ceiling_db"]) {
            None
        } else {
            let _span = timing::Span::new("encodeWheel");
            let mut wheel = (*base.wheel).clone();
            wheel["volume_ceiling_db"] = db.clone();
            Some(Edit::new(&base, &wheel)?)
        };
        let response = self.call_named("publish", move |r| {
            r.authorize_browser(user, Access::Current)?;
            if r.in_setup() {
                return Err(Problem::conflict("Finish setup on the puck."));
            }
            if !r.pairings.review.permits(now(), window)
                || r.draft_version() != revision
                || r.settings.installed.wheel != base.wheel
            {
                return Err(Problem::conflict(CHANGED));
            }
            if let Some(edit) = edit {
                // Withdraw permission before flash work. A receiver preflight
                // can finish while this task installs the new ceiling.
                r.devices
                    .get(Endpoint::Denon)
                    .ok_or_else(|| Problem::conflict(CHANGED))?
                    .worker
                    .revoke(Cancellation::Level(r.dial.volume.session.operation()));
                r.dial.cancel_level(now());
                r.pending.receipts.level = live::Outcome::None;
                r.level_evidence = Default::default();
                r.settings.install(edit, Default::default())?;
                r.dial.adopt(r.settings.installed.model.clone());
                r.controls.fetch_add(1, Ordering::AcqRel);
                r.cursor.authorized();
                r.advance(
                    Update {
                        refresh: true,
                        ..Update::page(Tab::Home)
                    },
                    0,
                    None,
                )?;
            }
            let data = r.dashboard(&browser);
            r.reply(data)
        })?;
        reports::finish(response)
    }
}
