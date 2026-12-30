//! Live dial, Webmin projections and replay of recorded room inputs.
//! The owner supplies observations and time, then dispatches effects.
//! Rendering to an LVGL widget is optional. No transport or SDK calls.
#![forbid(unsafe_code)]

pub mod live;
#[cfg(feature = "recording")]
pub mod recording;
#[cfg(all(feature = "recording", feature = "graphics"))]
pub mod replay;
pub mod view;

mod prelude {
    pub use json_values::{Json, JsonExt, json};
    pub use serde::Serialize;
    pub type Result<T> = std::result::Result<T, String>;
}
