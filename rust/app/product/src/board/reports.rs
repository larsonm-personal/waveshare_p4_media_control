//! The display owner prepares off-screen labels. Published snapshots and
//! the history are projected without a display lock by the HTTPS task.
use super::*;
use crate::lvgl::Metrics;
use puck_controller::view::{EncodedCommands, Payload, Reply};
use puck_panel::{Presenter, ViewerFrame};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn finish(reply: Reply) -> Answer<Payload> {
    Ok(reply.finish_with(|frame| {
        let _span = timing::Span::new("commands");
        EncodedCommands::new(frame)
    })?)
}

fn capture(presenter: &mut Presenter) -> Option<Arc<ViewerFrame>> {
    // Only a new set of off-screen labels needs LVGL. Ordinary frames
    // and a scrolling list with unchanged labels are already fitted.
    if !presenter.reuse_viewer() {
        let _display = DisplayLock::take();
        presenter.prepare_viewer(&Metrics);
    }
    presenter.capture_viewer()
}

impl Room {
    pub(super) fn trace(&mut self, effects: &live::Effects) {
        if effects.scene_sample.is_some()
            || effects.scene_change.is_some()
            || effects.scene_action.is_some()
        {
            let _span = timing::Span::new("history");
            self.history.record(effects, now());
        }
    }
    pub(super) fn history_reply(&self) -> Reply {
        let _span = timing::Span::new("historyRead");
        self.history.reply()
    }
    pub(super) fn reply(&mut self, data: Json) -> Answer<Reply> {
        Ok(self.snapshots.response(data, self.cursor.view(), || {
            capture(&mut self.dial.presenter)
        })?)
    }
    pub(super) fn dial_reply(&mut self, browser: &Browser, seen: Option<u64>) -> Answer<Reply> {
        Ok(self.snapshots.dial(
            &self.frame,
            self.cursor.view(),
            seen,
            browser.window.is_some(),
            || self.settings.positions.snapshot(),
            || capture(&mut self.dial.presenter),
        )?)
    }
    pub(super) fn public_frame(&mut self) -> Json {
        self.snapshots.public_frame(&self.frame, self.cursor.view())
    }
    fn dial_header(&mut self) -> Json {
        let mut header = self.public_frame();
        header.set("paint", self.cursor.view().picture);
        header["handsets"] = json!(self.settings.positions.snapshot().as_ref());
        header
    }
    pub(super) fn dashboard(&mut self, browser: &Browser) -> Json {
        let (mut connected, mut checked, mut addresses) =
            (Json::object(), Json::object(), Json::object());
        let t = now();
        for id in Endpoint::PAIRABLE {
            let name = id.key();
            let link = self.devices.get(id).filter(|d| d.linked());
            connected.set(name, link.is_some());
            if let Some(d) = link {
                if browser.window.is_some() {
                    addresses.set(name, d.subscription.address());
                }
                if d.sample.sampled != 0 {
                    checked.set(
                        name,
                        seconds().saturating_sub(t.saturating_sub(d.sample.sampled) / 1000),
                    );
                }
            }
        }
        let mut view = self.dial_header();
        view["output"] = json!(self.output);
        view.set("hasSceneHistory", !self.history.is_empty());
        view["colors"] = self.settings.wheel()["display"]["theme"]
            .get("colors")
            .cloned()
            .unwrap_or_else(Json::object);
        let mut result = json!({
            "watch":{"active":self.watch},
            "cast":{"active":self.casting,"message":self.cast_message},
            "pairing":browser.window.is_some(),
            "message":self.message,
            "remoteError":self.settings.warning
        });
        result["readings"] = self.reports.public();
        if self.blocked_http {
            result["readings"]["home_assistant"] = json!({
                "error": "Saved HTTP access blocked. Return to the approved Wi-Fi and subnet or review the server and enter a token."
            });
        }
        result["connected"] = connected;
        result["checked"] = checked;
        result["dial"] = view;
        if self.capture.active() {
            result["denonRecording"] = self.capture.status(browser.id);
        }
        if browser.window.is_some() {
            let origin = addresses["home_assistant"].text();
            result["profile"]["ha"] =
                json!({"origin":origin,"enrolled":self.blocked_http || !origin.is_empty()});
            result["savedAddresses"] = addresses;
            result["pairingSeconds"] = json!({"tv":120,"shield":90,"home_assistant":300});
            result["volumeLimit"] = self.volume_limit();
            let mut roles = Json::object();
            for role in self.settings.installed.model.switches() {
                roles.set(&role.id, role.label.as_str());
            }
            result["roles"] = roles;
        }
        result
    }
}
