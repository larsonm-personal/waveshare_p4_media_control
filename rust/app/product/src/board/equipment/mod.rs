//! Each task creates and owns its client, including sockets and any
//! outstanding pairing prompt. The room can revoke a queued operation.
//! Polling never holds the room or LVGL lock.
mod assistant;
mod denon;
mod discovery;
mod players;
use super::{Nvs, WAKE};
pub(super) use crate::equipment::*;
use crate::{
    device::timing,
    live::{Order, Outcome, volume},
    platform::task::{self, Wake},
    prelude::*,
};
use media_clients::denon::Reading;
use puck_policy::assistant::Observation;
use std::sync::Arc;

impl Notifications for Wake {
    fn wake_worker(&self) {
        self.signal();
    }
    fn wake_room(&self) {
        WAKE.signal();
    }
}
pub struct Link {
    pub worker: Arc<Worker<Wake>>,
    pub sample: Sample,
    pub config: Json,
    pub live: bool,
}
impl Link {
    pub fn start(name: &'static str, model: Arc<crate::config::Config>) -> Result<Self> {
        let worker = Arc::new(Worker::new(Wake::new()));
        let active = worker.clone();
        let task_name = match name {
            "discovery" => "Discover",
            "denon" => "Denon",
            "shield" => "Shield",
            "tv" => "LG",
            "cast" => "Cast",
            "heos" => "HEOS",
            "home_assistant" => "HA",
            _ => return Err("Unknown worker".into()),
        };
        task::start(task_name, 24576, 2, move || {
            let mut driver: Box<dyn Driver> = match name {
                "denon" => Box::<denon::Avr>::default(),
                "tv" => Box::<players::Television>::default(),
                "shield" => Box::<players::Shield>::default(),
                "cast" => Box::<players::Cast>::default(),
                "heos" => Box::<players::Heos>::default(),
                "discovery" => Box::new(discovery::Search),
                "home_assistant" => Box::new(assistant::Assistant::new(model)),
                _ => unreachable!(),
            };
            active.notify.bind();
            timing::watch_task();
            let mut runner = Runner::default();
            loop {
                if let Some(delay) = runner.step(&active, driver.as_mut(), now) {
                    active
                        .notify
                        .wait(if delay == 0 { u32::MAX } else { delay });
                }
            }
        })?;
        Ok(Self {
            worker,
            sample: Sample::default(),
            config: Json::object(),
            live: false,
        })
    }
    pub fn linked(&self) -> bool {
        self.config.fields().next().is_some()
    }
    pub fn configure(&mut self, config: Json, watch: bool) {
        self.worker.configure(if watch {
            config.clone()
        } else {
            Json::object()
        });
        self.sample = Sample::default();
        self.config = config;
    }
}
