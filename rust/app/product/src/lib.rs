//! Product code shared by the P4 images and the desktop executables.
// The ESP-EMU UART carries IP fragments and diagnostics on the same
// cable. Serialize complete lines with the SDK's stdio lock, including
// the messages issued by HTTP handlers, drivers and network workers.
#[cfg(target_os = "espidf")]
macro_rules! println {
    ($($args:tt)*) => {
        $crate::platform::console(format_args!($($args)*))
    }
}
pub mod config;
#[cfg(not(target_os = "espidf"))]
pub mod desktop;
pub mod device;
pub mod display;
pub mod equipment;
pub mod live;
#[cfg(feature = "graphics")]
pub mod lvgl;
#[cfg(target_os = "espidf")]
pub mod platform;
pub mod private;
pub mod room;
pub mod sim;

pub mod prelude {
    pub use media_clients::lan::now;
    pub use media_clients::{obj, prelude::*, value::json};
    pub use serde::{Deserialize, Serialize};
    pub type Result<T> = std::result::Result<T, String>;
}
pub mod admin;
#[cfg(all(target_os = "espidf", any(feature = "board", feature = "live")))]
pub mod board;

#[cfg(all(target_os = "espidf", any(feature = "board", feature = "live")))]
#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    println!("Starting live room.");
    if let Err(message) = board::run() {
        platform::startup_failed(&message);
    }
}
#[cfg(all(
    target_os = "espidf",
    any(
        feature = "demo",
        feature = "hid-demo",
        feature = "loopback",
        feature = "step",
        feature = "ota"
    )
))]
mod demo;
pub mod receiver;
#[cfg(all(
    feature = "graphics",
    feature = "fixtures",
    any(
        not(target_os = "espidf"),
        feature = "ram-room",
        feature = "ram-receiver"
    )
))]
pub mod samples;
#[cfg(all(target_os = "espidf", feature = "ota"))]
mod trial;
