use crate::prelude::*;
use puck_config::files::LocalEdit;
use puck_policy::{
    dial::pairing,
    direct::{Answer, LightingResult, Reply},
};
pub use puck_room::device::{Emission, Order, Origin, Outcome, PlayerCommand};
use std::sync::Arc;

/// A readback that found no change can refresh the dial without
/// authorizing a write or claiming that a button press was delivered.
#[derive(Default, Clone, Copy)]
pub struct ButtonResults {
    direct: Option<Reply<Outcome>>,
    pub(super) lighting: Option<Reply<LightingResult>>,
    pub retry: bool,
}

impl ButtonResults {
    pub fn record_direct(&mut self, operation: u64, status: Outcome) {
        self.direct = (status != Outcome::None).then_some(Reply::new(operation, status));
    }

    pub fn record_light(&mut self, operation: u64, status: Outcome) {
        let result = match status {
            Outcome::None => None,
            Outcome::Accepted => Some(LightingResult::Accepted),
            Outcome::Refused => Some(LightingResult::Refused),
            _ => Some(LightingResult::Uncertain),
        };
        self.lighting = result.map(|result| Reply::new(operation, result));
    }

    pub fn has_direct_result(&self) -> bool {
        self.direct.is_some()
    }

    pub(super) fn answer(&self) -> Option<Reply<Answer>> {
        let reply = self.direct?;
        let answer = match reply.result {
            Outcome::None | Outcome::Unchanged => return None,
            Outcome::Sent | Outcome::Confirmed => Answer::Sent,
            Outcome::Uncertain => Answer::Uncertain,
            Outcome::Checked => Answer::Checked,
            _ => Answer::Refused,
        };
        Some(Reply::new(reply.operation, answer))
    }
}

#[derive(Default, Clone)]
pub struct Receipts {
    pub key: Option<(u32, Outcome)>,
    pub player_key: Origin,
    pub handset_key: Origin,
    pub handset: String,
    pub buttons: ButtonResults,
    pub level: Outcome,
    pub player: Outcome,
}
impl Receipts {
    pub fn empty(&self) -> bool {
        self.key.is_none()
            && self.level == Outcome::None
            && self.player == Outcome::None
            && !self.buttons.has_direct_result()
            && self.buttons.lighting.is_none()
            && self.handset.is_empty()
            && !self.buttons.retry
    }
}
#[derive(Default, Clone)]
pub struct PairChoice {
    pub effect: pairing::Effect,
    pub device: &'static str,
    pub id: String,
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Position {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}
impl Position {
    pub fn write(self) -> Json {
        json!({"scale":self.scale,"x":self.x,"y":self.y})
    }
}

#[derive(Default)]
pub struct Effects {
    pub bluetooth: Option<puck_dial::model::Scene>,
    pub action: Option<Order>,
    pub scene_action: Option<Order>,
    pub check: Option<u64>,
    pub origin: Origin,
    pub pair: PairChoice,
    pub handset: String,
    pub feedback: String,
    pub output: Vec<String>,
    pub restore: bool,
    pub stop_turns: bool,
    pub settings: Option<Box<LocalEdit>>,
    pub scene_sample: Option<Arc<super::SceneSample>>,
    pub scene_change: Option<super::SceneChange>,
    pub position: Option<Position>,
    pub disconnected: bool,
}
impl Effects {
    pub fn edit(&mut self) -> &mut LocalEdit {
        self.settings.get_or_insert_with(Box::default)
    }
    pub fn empty(&self) -> bool {
        self.pair.effect == pairing::Effect::None
            && self.bluetooth.is_none()
            && self.action.is_none()
            && self.scene_action.is_none()
            && !self.restore
            && !self.stop_turns
            && self.check.is_none()
            && self.handset.is_empty()
            && self.feedback.is_empty()
            && self.output.is_empty()
            && self.settings.is_none()
            && self.scene_sample.is_none()
            && self.scene_change.is_none()
            && self.position.is_none()
            && !self.disconnected
    }
}
