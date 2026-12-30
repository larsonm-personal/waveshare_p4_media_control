//! Board display exercises sharing the P4 loopback service.
use super::*;
#[cfg(feature = "loopback")]
use crate::receiver::fixture;
use crate::receiver::loopback::Loopback;
#[cfg(feature = "step")]
use crate::{
    platform::task,
    receiver::loopback::{Request, Response},
};
#[cfg(feature = "loopback")]
use denon_client::Receiver;
#[cfg(feature = "step")]
use denon_client::sample;
use puck_dial::model::{Face, Key};
#[cfg(feature = "loopback")]
mod monitor;
#[cfg(feature = "loopback")]
pub use monitor::ReadOnly;
#[cfg(feature = "step")]
mod step;
#[cfg(feature = "step")]
pub use step::OneStep;
