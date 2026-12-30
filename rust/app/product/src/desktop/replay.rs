//! Shared host fixture. Decode the real browser submission inside each
//! measured turn, after preloading files and serializing its input.
use crate::{
    config::{self, Installed, handsets},
    live::*,
    lvgl::{Metrics, Widget},
    prelude::*,
};
use puck_policy::{
    dial::{browser, pairing::Effect},
    model::Row,
};
use std::sync::Arc;
pub fn sample(role: &str, id: &str, key: &str) -> Option<Handset> {
    let profile = match role {
        "tv" => "lg-ai-mr26ga-us",
        "shield" => "shield-2019",
        "receiver" => "denon-rc1262",
        _ => return None,
    };
    let doc = json!({"version":1,"id":profile,"name":"Sample","device":role,"revision":1,
        "image":{"file":"face.svg","width":100,"height":180,"source":"Test","sha256":"0".repeat(64)},
        "buttons":[{"id":id,"label":"OK","polygon":[[35,80],[65,80],[65,110],[35,110]],"action":{"action":"remote.key","key":key}}]});
    let profile = handsets::parse(&doc).unwrap();
    Some(Handset {
        profile,
        current: None,
        svg: Arc::new(|| Some("<svg/>".into())),
    })
}
pub struct Turn<'a> {
    body: Vec<u8>,
    pub installed: Option<Installed>,
    pairing: Option<PairReport>,
    pub facts: Facts<'a>,
    pub pressed: Origin,
}
impl<'a> Turn<'a> {
    pub fn new(data: &'a Json) -> Self {
        let pairing = data.get("pairing").map(|reply| {
            if reply.contains("matches") {
                PairReport::Matches(
                    reply["matches"]
                        .entries()
                        .iter()
                        .map(|item| Row {
                            id: item["id"].string(),
                            ..Row::new(item["label"].text(), item["note"].text(), true)
                        })
                        .collect(),
                )
            } else if reply["saved"].enabled() {
                PairReport::Saved
            } else {
                PairReport::Failed(reply["error"].string())
            }
        });
        let installed = data.get("wheel").map(|wheel| Installed {
            wheel: Arc::new(wheel.clone()),
            model: Arc::new(config::Config::parse(wheel).unwrap()),
        });
        let mut request =
            config::wheel::select(data, &["page", "gesture", "usage", "modifier", "shift"]);
        let body = if request.fields().next().is_some() {
            request.set("version", "1");
            serde_json::to_vec(&request).unwrap()
        } else {
            Vec::new()
        };
        Self {
            facts: Facts {
                now: data["now"].as_u64().unwrap_or(0),
                readings: data.get("readings"),
                api: data.get("api_keys"),
                role: data["panel_role"].text(),
                ..Default::default()
            },
            installed,
            body,
            pairing,
            pressed: Default::default(),
        }
    }
    pub fn run(
        &mut self,
        d: &mut Dial,
        widget: &mut Widget,
        local: Option<&mut Publication>,
    ) -> Json {
        if !self.body.is_empty() {
            self.facts.input = Some(
                browser::submit(&self.body)
                    .expect("invalid replay input")
                    .action,
            );
        }
        d.collect(widget);
        let facts = Facts {
            pairing: self.pairing.as_ref(),
            received: std::mem::take(&mut self.facts.received),
            ..self.facts
        };
        let (frame, mut work) = d
            .update(&facts, false, self.installed.as_ref(), Some(&Metrics))
            .expect("checked frame");
        self.facts.received = facts.received;
        d.publish(widget);
        self.pressed = std::mem::take(&mut work.origin);
        let mut result = describe(work);
        if let Some(out) = local {
            *out = frame;
        } else {
            if result.is_null() {
                result = Json::object();
            }
            frame.write(&mut result, false);
            let mut presenter = d.presenter.borrow_mut();
            presenter.prepare_viewer(&Metrics);
            result["commands"] = crate::display::commands(&presenter).expect("published frame");
        }
        result
    }
}
pub fn describe(work: Effects) -> Json {
    let mut result = Json::Null;
    if let Some(trace) = work.scene_sample {
        result["scene_sample"] = trace.write();
    }
    if let Some(change) = work.scene_change {
        result["scene_change"] = change.write();
    }
    if work.disconnected {
        result["scene_disconnected"] = true.into();
    }
    if let Some(position) = work.position {
        result["remote_view"] = position.write();
    }
    if let Some(settings) = work.settings {
        if let Some(display) = settings.display {
            result["display"] = config::settings::write(&display);
        }
        if let Some(keys) = &settings.shortcuts {
            result["shortcuts"] = config::shortcuts(keys);
        }
    }
    if let Some(action) = work.action {
        result["action"] = action.describe();
    }
    if let Some(action) = work.scene_action {
        result["scene_action"] = action.describe();
    }
    if work.pair.effect != Effect::None {
        let pair = work.pair;
        let op = match pair.effect {
            Effect::Cancel => "cancel",
            Effect::Find => "find",
            Effect::Connect => "connect",
            _ => "form",
        };
        result["pair"] = json!({"op":op});
        if pair.effect != Effect::Cancel {
            result["pair"]["device"] = pair.device.into();
        }
        if pair.effect == Effect::Connect {
            result["pair"]["id"] = pair.id.into();
        }
    }
    if work.restore {
        result["restore"] = true.into();
    }
    if work.stop_turns {
        result["stop_turns"] = true.into();
    }
    if let Some(t) = work.check {
        result["check_ms"] = t.into();
    }
    if !work.handset.is_empty() {
        result["handset_press"] = work.handset.into();
    }
    if !work.output.is_empty() {
        result["output"] = work.output.into();
    }
    if !work.feedback.is_empty() {
        result["feedback"] = work.feedback.into();
    }
    result
}
