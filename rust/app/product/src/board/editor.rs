//! Validate public edits on the HTTP task. Recheck the private generation
//! and current permission on the controller immediately before activation.
use super::*;
use crate::{
    config::{Edit, editor},
    display::PageDraft,
    lvgl::Metrics,
};
use inbox::Client;

const STALE: &str = "Reopen Edit buttons.";
const BAD: &str = "Check the page actions and exits. Saved buttons are unchanged.";
const CHANGED: &str = "The receiver or limit changed. Try again.";
impl Room {
    fn draft_version(&self) -> String {
        format!(
            "{}-{}-{}",
            self.settings.revision(),
            self.settings.generation,
            self.editor_generation
        )
    }
    pub(super) fn button_form(&self) -> Answer {
        let _display = DisplayLock::take();
        let devices = obj!("denon"=>self.settings.saved.has("denon"),"shield"=>self.settings.saved.has("shield"));
        let mut doc = self.dial.button_form(self.settings.wheel(), &devices);
        doc.set("revision", self.draft_version());
        Ok(doc)
    }
    pub(super) fn volume_limit(&self) -> Json {
        if !self.settings.saved.has("denon") {
            return Json::Null;
        }
        let receiver = self.settings.saved.get("denon");
        json!({"host":receiver["host"],"model":receiver["model"],"db":self.settings.wheel()["volume_ceiling_db"]})
    }
}
impl Client {
    pub(super) fn buttons(&self, user: String, form: Json) -> Answer {
        let revision = form["revision"].string();
        let expected = revision.clone();
        let preview = form["action"] == "preview";
        let (base, generation, draft) = self.call(move |r| {
            r.authorize_browser(user, "buttons", &Json::Null, true)?;
            if expected != r.draft_version() {
                return Err(Problem::conflict(STALE));
            }
            let draft = preview.then(|| {
                let _display = DisplayLock::take();
                PageDraft::new(&r.dial)
            });
            Ok((r.settings.installed.clone(), r.editor_generation, draft))
        })?;
        let text = form["draft"]
            .as_str()
            .filter(|v| v.len() <= 16384 && (preview || form["action"] == "apply"))
            .ok_or("Check the page definition.")?;
        let mut span = timing::Span::new("editor");
        let mut result = Json::object();
        let edit = if let Some(preview) = draft {
            result = preview
                .evaluate(&base, text, generation, |measure| {
                    let _display = DisplayLock::take();
                    measure(&Metrics);
                })
                .map_err(|_| BAD)?;
            if result.is_null() {
                return Err(BAD.into());
            }
            None
        } else {
            Some(Edit::pages(&base, text, generation, generation).map_err(|_| BAD)?)
        };
        span.finish();
        self.call(move |r| {
            let mut span = timing::Span::new("publish");
            span.acquired();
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
    pub(super) fn limit(&self, user: String, mut form: Json) -> Answer<crate::admin::web::Payload> {
        let previous = form["previous"].take();
        let (browser, base, revision, window) = self.call(move |r| {
            let browser = r.authorize_browser(user, "volume-limit", &Json::Null, true)?;
            if !browser.setup {
                return Err(Problem::new(
                    "Confirm the Webmin password to change equipment.",
                    403,
                ));
            }
            if !editor::matches_receiver(&r.volume_limit(), &previous) {
                return Err(Problem::conflict(CHANGED));
            }
            Ok((
                browser,
                r.settings.installed.clone(),
                r.draft_version(),
                r.window.id,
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
        let response = self.call(move |r| {
            let mut span = timing::Span::new("publish");
            span.acquired();
            if r.in_setup() {
                return Err(Problem::conflict("Finish setup on the puck."));
            }
            if r.window.id != window
                || r.setup_owner != browser.id
                || now() >= r.window.deadline
                || r.draft_version() != revision
                || r.settings.installed.wheel != base.wheel
            {
                return Err(Problem::conflict(CHANGED));
            }
            if let Some(edit) = edit {
                // Withdraw permission before flash work. A receiver preflight
                // can finish while this task installs the new ceiling.
                r.devices["denon"]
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
        response.finish()
    }
}
