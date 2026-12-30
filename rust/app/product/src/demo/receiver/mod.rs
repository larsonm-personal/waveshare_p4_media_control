//! Board display exercises sharing the P4 loopback service.
use super::*;
use crate::receiver::{fixture, loopback::Loopback};
#[cfg(feature = "step")]
use crate::{
    platform::task,
    receiver::loopback::{Request, Response},
};
#[cfg(feature = "loopback")]
use media_clients::denon::Receiver;
#[cfg(feature = "step")]
use media_clients::denon::sample;
use puck_policy::model::{Face, Key};
#[cfg(feature = "loopback")]
mod monitor;
#[cfg(feature = "loopback")]
pub use monitor::ReadOnly;
#[cfg(feature = "step")]
mod step;
#[cfg(feature = "step")]
pub use step::OneStep;
