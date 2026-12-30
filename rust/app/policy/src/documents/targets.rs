//! Resolve the public initial scene, equipment goals and page references.
//! Protocol-specific input aliases and value conversions stay in Denon.
use super::{Kind, ResultDoc, Value, Writer};
use crate::{
    bindings,
    scene::{AudioSetting, Power},
};
use puck_dial::model::Scene;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub receiver: Power,
    pub tv: Power,
    pub playback: Scene,
    pub initial: bool,
}

fn power(value: Value<'_>) -> Option<Power> {
    match value.text()? {
        "leave" => Some(Power::Unknown),
        "off" => Some(Power::Off),
        "on" => Some(Power::On),
        _ => None,
    }
}

impl Writer<'_> {
    fn audio_fields(&mut self, values: Value<'_>, i: usize) -> ResultDoc {
        if values.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at scenes[{i}].audio")));
        }
        for (key, value) in values.members() {
            if !AudioSetting::ALL.iter().any(|setting| setting.key() == key) {
                return Err(self.invalid(format_args!("Unknown setting in scenes[{i}].audio")));
            }
            if value.text().is_none() {
                return Err(self.invalid(format_args!("Invalid scenes[{i}].audio.{key}")));
            }
        }
        Ok(())
    }
    fn goal_row(&mut self, item: Value<'_>, i: usize, initial: bool) -> ResultDoc<Goal> {
        let receiver = item
            .get("receiver")
            .and_then(power)
            .ok_or_else(|| self.invalid(format_args!("Invalid scenes[{i}].receiver")))?;
        let tv = item
            .get("tv")
            .and_then(power)
            .ok_or_else(|| self.invalid(format_args!("Invalid scenes[{i}].tv")))?;
        if let Some(input) = item.get("input")
            && !input
                .text()
                .is_some_and(|s| s.len() <= 64 && bindings::caption(s))
        {
            return Err(self.invalid(format_args!("Invalid scenes[{i}].input")));
        }
        let playback = item
            .get("playback")
            .and_then(Value::text)
            .and_then(Scene::from_playback)
            .ok_or_else(|| self.invalid(format_args!("Invalid scenes[{i}].playback")))?;
        let audio = item.get("audio");
        if let Some(values) = audio {
            self.audio_fields(values, i)?;
        }
        if receiver != Power::On
            && (item.get("input").is_some() || audio.is_some_and(|obj| obj.count() > 0))
        {
            return Err(self.invalid(format_args!(
                "scenes[{i}].receiver must be on for input or audio settings"
            )));
        }
        Ok(Goal {
            receiver,
            tv,
            playback,
            initial,
        })
    }
    pub fn scene_targets(&mut self, doc: Value<'_>) -> ResultDoc<Vec<Goal>> {
        self.used = 0;
        self.fields(doc, &["scenes", "initial"])?;
        let Some(list) = doc
            .get("scenes")
            .filter(|s| s.kind() == Kind::Array && (1..=4).contains(&s.count()))
        else {
            return Err(self.invalid(format_args!("Expected one to four scenes.")));
        };
        let current = match doc.get("initial") {
            None => 1,
            Some(v) if v.text() == Some("off") => 0,
            Some(v) => v
                .text()
                .and_then(|s| {
                    list.elements()
                        .position(|item| item.get("id").and_then(Value::text) == Some(s))
                })
                .map(|i| i + 1)
                .ok_or_else(|| {
                    self.invalid(format_args!(
                        "Unknown scene ID. Use off or an ID from scenes."
                    ))
                })?,
        };
        let mut goals = Vec::with_capacity(list.count());
        for (i, item) in list.elements().enumerate() {
            goals.push(self.goal_row(item, i, current == i + 1)?);
        }
        Ok(goals)
    }
}
