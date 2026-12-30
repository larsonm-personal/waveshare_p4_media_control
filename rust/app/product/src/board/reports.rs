//! Capture immutable data on the room owner. The web task can then encode
//! the response while the screen moves on to the next frame.
use super::*;
use crate::{
    admin::web::Payload,
    display::{EncodedCommands, ViewerFrame},
    lvgl::Metrics,
};
use std::{
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone)]
pub enum Event {
    Sample(Arc<live::SceneSample>),
    Change(live::SceneChange),
    Action(Arc<Json>),
}
pub struct Picture {
    revision: u64,
    frame: Arc<ViewerFrame>,
    encoded: OnceLock<EncodedCommands>,
}
pub enum Page {
    Dashboard(Json),
    Dial {
        view: policy::View,
        controls: Arc<Json>,
        handsets: Arc<live::HandsetViews>,
        pairing: bool,
    },
}

pub enum Reply {
    Data(Json),
    Frame {
        data: Page,
        picture: Arc<Picture>,
        previous: Option<Arc<Picture>>,
    },
    History {
        records: VecDeque<(u64, Event)>,
        dropped: u32,
    },
}
impl Reply {
    // Runs on the HTTP task. The display can publish a new frame during
    // projection, JSON construction, and destruction of the old snapshot.
    pub fn finish(self) -> Answer<Payload> {
        match self {
            Self::Data(data) => Ok(Payload::Data(data)),
            Self::Frame {
                data,
                picture,
                previous,
            } => {
                drop(previous);
                let commands = picture.encoded.get_or_init(|| {
                    let _span = timing::Span::new("commands");
                    EncodedCommands::new(&picture.frame)
                });
                let body = match data {
                    Page::Dashboard(data) => commands.response(data)?,
                    Page::Dial {
                        view,
                        controls,
                        handsets,
                        pairing,
                    } => commands.dial(&controls, view, handsets.as_ref(), pairing)?,
                };
                Ok(Payload::Dial(body))
            }
            Self::History { records, dropped } => {
                let mut events = Vec::with_capacity(records.len());
                for (ms, record) in records {
                    let (event, data) = match record {
                        Event::Sample(s) => ("scene_sample", s.write()),
                        Event::Change(s) => ("scene_change", s.write()),
                        Event::Action(data) => ("scene_action", Arc::unwrap_or_clone(data)),
                    };
                    let mut row = json!({"ms":ms, "event":event});
                    row["data"] = data;
                    events.push(row);
                }
                let mut result = json!({"dropped":dropped});
                result["events"] = Json::Array(events);
                Ok(Payload::Data(result))
            }
        }
    }
}
impl Room {
    pub(super) fn trace(&mut self, effects: &live::Effects) {
        let mut append = |event| {
            let _span = timing::Span::new("history");
            if self.history.len() == 96 {
                self.history.pop_front();
                self.dropped = self.dropped.saturating_add(1);
            }
            self.history.push_back((now(), event));
        };
        if let Some(s) = &effects.scene_sample {
            append(Event::Sample(s.clone()));
        }
        if let Some(s) = &effects.scene_change {
            append(Event::Change(s.clone()));
        }
        if let Some(order) = &effects.scene_action {
            append(Event::Action(Arc::new(order.describe())));
        }
    }
    pub(super) fn history_reply(&self) -> Reply {
        let _span = timing::Span::new("historyRead");
        Reply::History {
            records: self.history.clone(),
            dropped: self.dropped,
        }
    }
    pub(super) fn reply(&mut self, data: Json) -> Answer<Reply> {
        if !data["dial"].contains("paint") {
            return Ok(Reply::Data(data));
        }
        self.frame_reply(Page::Dashboard(data))
    }

    pub(super) fn dial_reply(&mut self, browser: &Browser, tag: &str) -> Answer<Reply> {
        let view = self.cursor.view();
        if view.matches_serial(tag) {
            return Ok(Reply::Data(Json::Null));
        }
        let page = Page::Dial {
            view,
            controls: Arc::clone(self.public_controls()),
            handsets: self.settings.positions.snapshot(),
            pairing: browser.setup,
        };
        self.frame_reply(page)
    }

    fn frame_reply(&mut self, data: Page) -> Answer<Reply> {
        let revision = self.cursor.view().picture;
        if let Some(cached) = &self.prepared
            && cached.revision == revision
        {
            return Ok(Reply::Frame {
                data,
                picture: Arc::clone(cached),
                previous: None,
            });
        }
        let frame = {
            let _display = DisplayLock::take();
            let mut presenter = self.dial.presenter.borrow_mut();
            presenter.prepare_viewer(&Metrics);
            presenter.capture_viewer().ok_or("No current picture.")?
        };
        let picture = Arc::new(Picture {
            revision,
            frame,
            encoded: OnceLock::new(),
        });
        let previous = self.prepared.replace(Arc::clone(&picture));
        Ok(Reply::Frame {
            data,
            picture,
            previous,
        })
    }

    fn public_controls(&mut self) -> &Arc<Json> {
        self.web_controls.get_or_insert_with(|| {
            let mut header = Json::object();
            self.frame.write(&mut header, true);
            Arc::new(header)
        })
    }
    pub(super) fn public_frame(&mut self) -> Json {
        let mut header = self.public_controls().as_ref().clone();
        let view = self.cursor.view();
        header.set("version", view.controls.to_string());
        header.set("serial", view.serial);
        header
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
        for name in ["denon", "tv", "shield", "home_assistant"] {
            let link = self.devices.get(name).filter(|d| d.linked());
            connected.set(name, link.is_some());
            if let Some(d) = link {
                if browser.setup {
                    addresses.set(
                        name,
                        d.config["host"]
                            .as_str()
                            .unwrap_or(d.config["origin"].text()),
                    );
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
            "readings":self.readings,
            "watch":{"active":self.watch},
            "cast":{"active":self.casting,"message":self.cast_message},
            "pairing":browser.setup,
            "message":self.message,
            "remoteError":self.settings.warning
        });
        result["connected"] = connected;
        result["checked"] = checked;
        result["dial"] = view;
        if self.capture.active() {
            result["denonRecording"] = self.capture.status(&browser.id);
        }
        if browser.setup {
            let origin = addresses["home_assistant"].text();
            result["profile"]["ha"] = json!({"origin":origin,"enrolled":!origin.is_empty()});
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
