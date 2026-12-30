//! Keep bounded scene evidence on the controller. The web task owns a
//! snapshot of the records before doing any JSON serialization.
use super::snapshots::Reply;
use crate::{live, prelude::*};
use std::{collections::VecDeque, sync::Arc};

const CAPACITY: usize = 96;

#[derive(Clone)]
enum Event {
    Sample(Arc<live::SceneSample>),
    Change(live::SceneChange),
    // Retain only the public description, never the device request.
    Action(Arc<Json>),
}

#[derive(Clone, Default)]
pub struct History {
    records: VecDeque<(u64, Event)>,
    dropped: u32,
}

impl History {
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
    pub fn len(&self) -> usize {
        self.records.len()
    }
    pub fn record(&mut self, effects: &live::Effects, ms: u64) {
        let mut append = |event| {
            if self.records.len() == CAPACITY {
                self.records.pop_front();
                self.dropped = self.dropped.saturating_add(1);
            }
            self.records.push_back((ms, event));
        };
        if let Some(sample) = &effects.scene_sample {
            append(Event::Sample(sample.clone()));
        }
        if let Some(change) = &effects.scene_change {
            append(Event::Change(change.clone()));
        }
        if let Some(order) = &effects.scene_action {
            append(Event::Action(Arc::new(order.describe())));
        }
    }

    pub fn reply(&self) -> Reply {
        Reply::history(self.clone())
    }

    pub(super) fn project(self) -> Json {
        let mut events = Vec::with_capacity(self.records.len());
        for (ms, record) in self.records {
            let (event, data) = match record {
                Event::Sample(s) => ("scene_sample", s.write()),
                Event::Change(s) => ("scene_change", s.write()),
                Event::Action(data) => ("scene_action", Arc::unwrap_or_clone(data)),
            };
            let mut row = json!({"ms":ms, "event":event});
            row["data"] = data;
            events.push(row);
        }
        let mut result = json!({"dropped":self.dropped});
        result["events"] = Json::Array(events);
        result
    }
}
