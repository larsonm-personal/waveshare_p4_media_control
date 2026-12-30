//! Client sessions and owned values shared by headless clients and both
//! device targets. No dependency on a room, UI, or private product policy.
#[macro_use]
pub mod value;
pub mod assistant;
pub mod denon;
pub mod http;
pub mod lan;
pub mod xml;
pub mod prelude {
    pub use crate::value::{Json, JsonExt};
    pub use core::mem;
    pub use std::collections::{BTreeMap, BTreeSet, VecDeque};
}
