//! Installed room, observation and execution. The demonstration and the
//! device worker own separate transports and use this same controller.
#![forbid(unsafe_code)]
mod audio;
pub mod device;
mod observed;
mod preview;
mod run;
pub use audio::*;
pub use observed::*;
pub use preview::*;
pub use puck_policy::scene::{
    AudioSetting, Command, Decision, Device, OutletCommand, Phase, Power, Progress, Reason,
    Receipt, Status,
};
pub use run::*;
use std::collections::VecDeque;

#[derive(Default, Debug, Clone)]
pub struct Log {
    pub lines: VecDeque<(u64, String)>,
}
impl Log {
    pub fn line(&mut self, now: u64, text: impl Into<String>) {
        if self.lines.len() == 128 {
            self.lines.pop_front();
        }
        self.lines.push_back((now, text.into()));
    }
    pub fn drain(&mut self) -> impl Iterator<Item = (u64, String)> + '_ {
        self.lines.drain(..)
    }
}

mod manual;
pub use manual::*;
impl Log {
    pub fn volume(&mut self, now: u64, before: f64, after: f64, channel: &str) {
        if before == after {
            self.line(
                now,
                format!("Volume limit at {after:.1} dB. No command sent."),
            );
        } else {
            self.line(
                now,
                format!(
                    "Sent Denon volume {:+.1} dB to {after:.1} dB via {channel}",
                    after - before
                ),
            );
        }
    }
    pub fn mute(&mut self, now: u64, muted: bool, channel: &str) {
        self.line(
            now,
            format!("Sent Denon mute {} via {channel}", power(on(muted))),
        );
    }
    pub fn media(
        &mut self,
        now: u64,
        player: puck_dial::model::Scene,
        key: puck_dial::model::Key,
        channel: &str,
    ) {
        use puck_dial::model::Key::*;
        let action = match key {
            Play => "Play/Pause",
            PlayOnly => "Play",
            PauseOnly => "Pause",
            Previous => "Previous",
            Next => "Next",
            NavUp => "Up",
            NavDown => "Down",
            NavLeft => "Left",
            NavRight => "Right",
            Select => "OK",
            NavHome | Home => "Home",
            NavBack | Back => "Back",
            _ => return,
        };
        self.line(
            now,
            format!("Sent {action} to {} via {channel}", player.name()),
        );
    }
}
mod buttons;
pub use buttons::*;
pub mod outlets;
pub mod shortcuts;
