//! Project the shared panel into browser commands and editable previews.
use puck_panel::*;
mod commands;
pub use commands::{commands, frame_commands};
mod history;
pub use history::History;
mod snapshots;
pub use snapshots::{Payload, Reply, Snapshots};
mod response;
pub use response::{DialBody, EncodedCommands, PreviewBody};
mod vectors;
pub use vectors::*;
#[cfg(feature = "layout-check")]
pub mod exercise;
#[cfg(test)]
mod readers;
