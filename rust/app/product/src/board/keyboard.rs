//! One private text edit from an authenticated browser. Use the same
//! control version, local takeover, receiver preflight and one-shot player
//! reservation as the dial. Receipts contain no field contents.
use super::*;
use player_clients::android;
use puck_dial::model::Scene;
use puck_profiles::Secret;

pub(super) struct Receipt {
    pub browser: BrowserId,
    version: u32,
    at: u64,
    state: &'static str,
}

impl Receipt {
    pub fn finish(&mut self, version: u32, status: live::Outcome) {
        if self.version == version {
            self.state = match status {
                live::Outcome::Sent => "submitted",
                live::Outcome::Uncertain => "uncertain",
                _ => "blocked",
            };
        }
    }

    fn report(&self, t: u64) -> Json {
        let state = if self.state == "pending" && t.saturating_sub(self.at) >= 2000 {
            "uncertain"
        } else {
            self.state
        };
        json!({"id":self.version.to_string(),"state":state})
    }
}

impl Room {
    fn keyboard(&self) -> Option<&android::Reading> {
        let route = &self.dial.players.navigation;
        if !self.watch
            || self.cursor.run() != 0
            || self.frame.dark
            || !matches!(self.frame.page, "home" | "keypad")
            || self.dial.players.expired
            || self.dial.players.source.app
            || route.active != Scene::Shield
            || route.mismatch
            || route.commands & puck_policy::routing::PLAYBACK == 0
        {
            return None;
        }
        self.reports.shield_keyboard()
    }

    pub(super) fn keyboard_report(&self, id: BrowserId, t: u64, report: &mut Json) {
        if let Some(player) = self.keyboard() {
            report["textTarget"] = json!({
                "version":self.cursor.view().controls.to_string(),
                "revision":player.text_revision.to_string(),
                "app":player.app,
            });
        }
        if let Some(receipt) = &self.text_receipt
            && receipt.browser == id
            && t.saturating_sub(receipt.at) < 30_000
        {
            report["textReceipt"] = receipt.report(t);
        }
    }

    pub(super) fn type_text(
        &mut self,
        browser: BrowserId,
        version: u32,
        revision: u32,
        text: Secret<String>,
    ) -> Answer {
        const CHANGED: &str = "The destination changed. Check the Shield field again.";
        if !android::valid_text(&text) {
            return Err("Enter a short line of text.".into());
        }
        if self.keyboard().is_none_or(|r| r.text_revision != revision) {
            return Err(Problem::conflict(CHANGED));
        }
        // Drain the local controls and consume this version exactly once,
        // including if the following receiver check will block the edit.
        let owner = self
            .advance_owned(Update::default(), 0, Some((browser, version)))?
            .ok_or_else(|| Problem::conflict(CHANGED))?;
        if self.keyboard().is_none_or(|r| r.text_revision != revision) {
            return Err(Problem::conflict(CHANGED));
        }
        self.text_receipt = Some(Receipt {
            browser,
            version,
            at: now(),
            state: "pending",
        });
        self.queue_text(owner, version, revision, text);
        Ok(json!({"textReceipt":self.text_receipt.as_ref().unwrap().report(now())}))
    }
}
