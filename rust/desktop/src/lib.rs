//! Desktop-only launchers and monitors. Configuration parsing, rendering,
//! gestures and equipment policies come from the same crates as firmware.
use json_values::{Json, JsonExt, json};

type Result<T> = std::result::Result<T, String>;
use puck_dial::model::{Key, Settings};
use puck_sim::dashboard::*;
pub mod launch;
pub use launch::{Launch, Mode, PlayerKind};
mod controls;
pub mod observation;
pub mod recording;
pub mod views;
pub use controls::{Stroke, Tap, Tool};
pub mod app;
pub mod device;
pub mod infrared;
mod room;
pub use app::App;
pub use device::monitor::Pipe;
#[cfg(feature = "graphics")]
pub mod panel;
