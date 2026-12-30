//! Values shared by an equipment worker and the controller that issued a
//! command. Drivers keep all network handles. A receipt can describe an
//! uncertain write, independently of any later observations.
mod order;
mod readings;
pub mod volume;
pub use order::{Emission, Order, Origin, Outcome, PlayerCommand};
pub use readings::{CastMedia, DeviceKeys, Readings, ShieldReading, TvReading, cast_inactive};

#[cfg(feature = "reports")]
mod recorder;
#[cfg(feature = "reports")]
mod report;
#[cfg(feature = "reports")]
pub use recorder::Recorder;
#[cfg(feature = "reports")]
pub use report::{public_reading, read_signal};
