//! Each task creates and owns its client, including sockets and any
//! outstanding pairing prompt. The room can revoke a queued operation.
//! Polling never holds the room or LVGL lock.
mod discovery;
mod links;
#[cfg(feature = "network-trial")]
use super::recovery::MeasuredAvr as Avr;
use super::{Nvs, WAKE};
use crate::{
    device::timing,
    platform::task::{self, Wake},
    prelude::*,
};
#[cfg(not(feature = "network-trial"))]
use drivers::Avr;
pub(super) use links::Links;
pub(super) use puck_equipment::*;
pub(super) use puck_profiles::{Endpoint, Pairing, Subscription};
use std::sync::Arc;

impl Notifications for Wake {
    fn wake_worker(&self) {
        self.signal();
    }
    fn wake_room(&self) {
        WAKE.signal();
    }
    fn send_started(&self) {
        timing::mark("worker", 0);
    }
    fn send_completed(&self) {
        timing::mark("complete", 0);
    }
}
pub struct Link {
    pub worker: Arc<Worker<Wake>>,
    pub sample: Sample,
    pub subscription: Subscription,
    pub live: bool,
}

impl Link {
    fn start(id: Endpoint) -> Result<Self> {
        use Endpoint::*;
        match id {
            Denon => Self::spawn("Denon", || Box::<Avr>::default()),
            Shield => Self::spawn("Shield", || Box::new(drivers::Shield::new(Nvs))),
            Tv => Self::spawn("LG", || Box::new(drivers::Television::new(Nvs))),
            Cast => Self::spawn("Cast", || Box::<drivers::Cast>::default()),
            Discovery => Self::spawn("Discover", || Box::new(discovery::Search)),
            Assistant => Self::spawn("HA", || Box::new(drivers::Assistant::new(Nvs))),
        }
    }

    pub fn heos() -> Result<Self> {
        Self::spawn("HEOS", || Box::<drivers::Heos>::default())
    }

    fn spawn(
        name: &'static str,
        create: impl FnOnce() -> Box<dyn Driver> + Send + 'static,
    ) -> Result<Self> {
        let worker = Arc::new(Worker::new(Wake::new()));
        let active = Arc::clone(&worker);
        task::start(name, 24576, 2, move || {
            let mut driver = create();
            Self::run(&active, driver.as_mut());
        })?;
        Ok(Self {
            worker,
            sample: Sample::default(),
            subscription: Subscription::Offline,
            live: false,
        })
    }

    fn run(active: &Worker<Wake>, driver: &mut dyn Driver) -> ! {
        // SAFETY: each driver has its own permanent task. This loop never
        // exits, including when the device is unlinked or its socket fails.
        unsafe { active.notify.bind() };
        let mut runner = Runner::default();
        loop {
            if let Some(delay) = runner.step(active, driver, now) {
                active
                    .notify
                    .wait(if delay == 0 { u32::MAX } else { delay });
            }
        }
    }
    pub fn linked(&self) -> bool {
        !matches!(self.subscription, Subscription::Offline)
    }
    pub fn configure(&mut self, subscription: Subscription, watch: bool) {
        self.worker.configure(if watch {
            subscription.clone()
        } else {
            Subscription::Offline
        });
        self.sample = Sample::default();
        self.subscription = subscription;
        self.live = false;
    }
}
