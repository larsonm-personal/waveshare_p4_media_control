//! A task owns each driver. The board supplies storage access at creation.
//! Opening a session is explicit and never happens on the room task.
mod assistant;
mod denon;
mod heos;
mod players;

pub use assistant::Assistant;
pub use denon::Avr;
pub use heos::Heos;
pub use players::{Cast, Shield, Television};
