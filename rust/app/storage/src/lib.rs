//! Settings, asset installation and approval. The caller owns the flash,
//! key store and mounted file system. This crate cannot create a display,
//! change a boot partition or activate an unreviewed USB edit.
#![forbid(unsafe_code)]

pub mod drive;
pub mod handsets;
pub mod records;
pub mod wheel;

mod prelude {
    pub use json_values::{Json, JsonExt, json};
    pub use puck_config::Result;
    pub use std::collections::BTreeSet;
}
