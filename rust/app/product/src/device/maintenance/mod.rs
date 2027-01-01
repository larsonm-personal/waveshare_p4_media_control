//! The worker publishes a view after closing its peripherals. The
//! display only sends explicit actions from the currently visible page.
#[cfg(test)]
mod tests;
mod view;
use crate::prelude::*;
use puck_config::setup::Action;
use puck_profiles::account::Proposal;
use puck_storage::drive::Change;
use puck_update::{Identity, Review, Source};
use std::sync::{
    Arc, Mutex,
    atomic::{
        AtomicBool, AtomicU32,
        Ordering::{Acquire, Release},
    },
};
pub use view::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    Boot,
    Menu,
    Armed,
    Receiving,
    Copied,
    Reading,
    Review,
    Installing,
    Failed,
    Reboot,
    #[default]
    Room,
    Opening,
    Login,
    SigningIn,
    Closing,
    WifiReview,
    Saving,
    Mounting,
    WheelReview,
    Applying,
    Restarting,
    LoadingSettings,
    CheckingSettings,
    Stopping,
    Live,
}
impl Screen {
    pub fn name(self) -> &'static str {
        use Screen::*;
        match self {
            Boot => "boot",
            Menu => "menu",
            Armed => "armed",
            Receiving => "receiving",
            Copied => "copied",
            Reading => "reading",
            Review => "review",
            Installing => "installing",
            Failed => "failed",
            Reboot => "reboot",
            Room => "room",
            Opening => "opening",
            Login => "login",
            SigningIn => "signingIn",
            Closing => "closing",
            WifiReview => "wifiReview",
            Saving => "saving",
            Mounting => "mounting",
            WheelReview => "wheelReview",
            Applying => "applying",
            Restarting => "restarting",
            LoadingSettings => "loadingSettings",
            CheckingSettings => "checkingSettings",
            Stopping => "stopping",
            Live => "live",
        }
    }
    pub fn checking(self) -> bool {
        matches!(self, Self::Review | Self::WifiReview | Self::WheelReview)
    }
}
#[derive(Default, Clone)]
pub struct Login {
    pub endpoint: String,
    pub fingerprint: String,
    pub progress: LoginProgress,
    pub control: bool,
}

/// The panel copies just these counters on countdown and retry ticks.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct LoginProgress {
    pub remaining: u32,
    pub retry: u32,
    pub status: u32,
}
#[derive(Clone)]
pub enum Changes {
    Wifi {
        current: String,
        proposed: String,
        time_server: Option<std::net::Ipv4Addr>,
        encrypted: bool,
    },
    Account {
        origin: String,
        links: Vec<String>,
    },
    Forget,
    Settings(String),
}
impl Changes {
    pub fn new(change: &Change, current: &str) -> Option<Self> {
        match change {
            Change::Wifi(next) => Some(Self::Wifi {
                current: current.into(),
                proposed: next.network.clone(),
                time_server: next.time_server,
                encrypted: next.encrypted,
            }),
            Change::Account(Proposal::Forget) => Some(Self::Forget),
            Change::Account(Proposal::Assign(selected)) => {
                let links: BTreeMap<_, _> = selected.links().collect();
                Some(Self::Account {
                    origin: selected.origin().into(),
                    links: links
                        .into_iter()
                        .map(|(role, id)| format!("{role} = {id}"))
                        .collect(),
                })
            }
            Change::Wheel { summary, .. } => Some(Self::Settings(summary.clone())),
            Change::Unchanged => None,
        }
    }
    pub fn screen(&self) -> Screen {
        if matches!(self, Self::Wifi { .. }) {
            Screen::WifiReview
        } else {
            Screen::WheelReview
        }
    }
}
#[derive(Clone)]
pub struct State {
    pub screen: Screen,
    pub source: Source,
    pub busy: bool,
    pub lease: Option<Source>,
    pub failure: String,
    pub review: Option<Arc<Review>>,
    pub edits: Option<Arc<Changes>>,
    pub login: Login,
}
impl Default for State {
    fn default() -> Self {
        Self {
            screen: Screen::Room,
            source: Source::Lan,
            busy: false,
            lease: None,
            failure: String::new(),
            review: None,
            edits: None,
            login: Login::default(),
        }
    }
}
#[derive(Default)]
pub struct Session {
    state: Mutex<State>,
    cancel: AtomicBool,
    percent: AtomicU32,
}
impl Session {
    pub fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    pub fn screen(&self) -> Screen {
        self.state().screen
    }
    pub fn show(&self, screen: Screen) {
        self.state().screen = screen;
    }
    pub fn owns(&self, source: Source) -> bool {
        self.state().lease == Some(source)
    }
    pub fn enter(&self, source: Source) -> Result<()> {
        let mut state = self.state();
        if state.busy || state.screen != Screen::Menu || state.lease.is_some() {
            return Err("Busy".into());
        }
        *state = State {
            source,
            lease: Some(source),
            screen: Screen::Armed,
            ..Default::default()
        };
        Ok(())
    }
    pub fn start(&self, activity: Screen) -> Result<()> {
        let mut state = self.state();
        if state.busy || state.lease != Some(state.source) {
            return Err("Busy".into());
        }
        self.cancel.store(false, Release);
        self.percent.store(0, Release);
        state.busy = true;
        state.screen = activity;
        state.failure.clear();
        Ok(())
    }
    pub fn cancel(&self) {
        if self.screen() != Screen::Installing {
            self.cancel.store(true, Release);
        }
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Acquire)
    }
    pub fn percent(&self) -> u32 {
        self.percent.load(Acquire)
    }
    pub fn progress(&self, n: usize, total: usize) -> Result<()> {
        if self.cancelled() {
            return Err("Transfer cancelled".into());
        }
        let pc = n
            .saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100) as u32;
        if pc / 5 != self.percent() / 5 {
            println!("OTA progress {pc}");
            #[cfg(target_os = "espidf")]
            std::thread::yield_now();
        }
        self.percent.store(pc, Release);
        Ok(())
    }
    pub fn finish(&self, outcome: Result<Screen>, close: impl FnOnce()) {
        let outcome = if self.cancelled() && !matches!(outcome, Ok(Screen::Room | Screen::Reboot)) {
            Err("Transfer cancelled".into())
        } else {
            outcome
        };
        let next = outcome.as_ref().copied().unwrap_or(Screen::Failed);
        let release = matches!(next, Screen::Failed | Screen::Menu | Screen::Room);
        if release {
            close();
        }
        let mut state = self.state();
        if release {
            state.lease = None;
            state.review = None;
            state.edits = None;
            state.login = Login::default();
        }
        if let Err(e) = outcome {
            state.failure = e;
        }
        state.busy = false;
        state.screen = next;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Start(Source),
    Lan(Action),
    Stop(Option<&'static str>),
    Install,
    Apply,
    Restart,
}
#[derive(Default)]
pub struct Panel {
    pub shown: Screen,
    pub details: bool,
    pub since: u64,
    pub dirty: bool,
}
impl Panel {
    pub fn turn(&mut self, steps: i32) {
        if steps != 0
            && matches!(self.shown, Screen::Review | Screen::Login)
            && self.details != (steps > 0)
        {
            self.details = steps > 0;
            self.dirty = true;
        }
    }
    pub fn press(
        &mut self,
        session: &Session,
        action: Action,
        now: u64,
        connected: bool,
    ) -> Option<Command> {
        let mut s = session.state();
        if self.shown != s.screen {
            return None;
        }
        // LVGL can have a click waiting when the display task wakes at
        // the deadline. Evaluate the same limits as an idle frame first.
        if let Some(command) = self.automatic(&s, now, connected) {
            return Some(command);
        }
        match action {
            Action::Lan | Action::Share | Action::Control => Some(Command::Lan(action)),
            Action::Usb | Action::Drive if self.shown == Screen::Menu => {
                Some(Command::Start(if action == Action::Usb {
                    Source::Usb
                } else {
                    Source::Drive
                }))
            }
            Action::Cancel
                if matches!(s.screen, Screen::Armed | Screen::Login) && s.source == Source::Lan =>
            {
                Some(Command::Lan(action))
            }
            Action::Cancel => Some(Command::Stop(None)),
            Action::Approve
                if s.screen == Screen::Review && !self.details && s.review.is_some() =>
            {
                Some(Command::Install)
            }
            Action::Approve
                if matches!(s.screen, Screen::WifiReview | Screen::WheelReview)
                    && s.edits.is_some() =>
            {
                Some(Command::Apply)
            }
            Action::Details => {
                self.details = !self.details;
                self.dirty = true;
                None
            }
            Action::Back => {
                s.screen = Screen::Menu;
                None
            }
            Action::Room => {
                s.screen = Screen::Room;
                None
            }
            _ => None,
        }
    }
    pub fn tick(&mut self, s: &State, now: u64, connected: bool) -> Option<Command> {
        if s.screen != self.shown {
            self.shown = s.screen;
            self.details = false;
            self.since = now;
            self.dirty = true;
        }
        self.automatic(s, now, connected)
    }
    fn automatic(&self, s: &State, now: u64, connected: bool) -> Option<Command> {
        let elapsed = now.saturating_sub(self.since);
        if matches!(s.screen, Screen::Reboot | Screen::Restarting) && elapsed > 600 {
            return Some(Command::Restart);
        }
        if s.screen == Screen::Review && s.source == Source::Usb && !connected {
            return Some(Command::Stop(Some("Disconnected")));
        }
        if elapsed >= 120_000
            && (s.screen.checking()
                || matches!(s.screen, Screen::Reading | Screen::Receiving)
                || s.screen == Screen::Armed && s.source == Source::Usb)
        {
            return Some(Command::Stop(Some("Review expired")));
        }
        None
    }
}
#[cfg(all(target_os = "espidf", any(feature = "board", feature = "ota")))]
pub mod worker;
