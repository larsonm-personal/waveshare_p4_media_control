//! Desktop-only launchers and monitors. Configuration parsing, rendering,
//! gestures and equipment policies come from the same crates as firmware.
use puck_policy::model::{Key, Settings};
use puck_product::{desktop::dashboard::*, prelude::*};
pub mod launch;
pub use launch::{Launch, Mode, PlayerKind};
pub mod observation;
pub mod recording;
pub mod views;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    None,
    Quieter,
    Louder,
    ScrollUp,
    ScrollDown,
    Motion,
    Power,
    Dark,
    Advance,
    PlugTest,
    Retry,
    PrevSwitch,
    NextSwitch,
    Normal,
    Slow,
    Lost,
    Stale,
    Stuck,
    ClosePicker,
    Bluetooth,
    Lan,
    Phone,
    Shield,
    PairRequest,
    BadCode,
    ClickerTap,
    HoldKey,
    ClickerLink,
    PlayerLink,
    TestPlay,
    TestNext,
    TestPrevious,
    TestVolume,
    Input,
    Sound,
    Compression,
    DynamicVolume,
    Remote,
    Loss,
    Link,
    Standby,
    ArmStep,
    CancelStep,
}
pub mod app;
pub mod device;
pub mod infrared;
mod room;
pub use app::{App, Stroke, Tap};
pub use device::monitor::Pipe;
#[cfg(feature = "graphics")]
pub mod panel;
