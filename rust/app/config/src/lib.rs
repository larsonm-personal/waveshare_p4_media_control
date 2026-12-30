//! Compile, validate, edit and export the puck's public room documents.
#![forbid(unsafe_code)]

pub type Result<T> = std::result::Result<T, String>;
mod prelude {
    pub use crate::Result;
    pub use json_values::{Json, JsonExt, json};
    pub use serde::Serialize;
    pub use std::{
        collections::{BTreeMap, BTreeSet},
        mem,
    };
}

use crate::prelude::*;
mod audio;
pub mod editor;
pub mod files;
mod properties;
pub mod roles;
pub mod settings;
pub mod setup;
pub mod wheel;
pub use audio::{AudioTargets, CodecRule};
pub use files::{Edit, Installed, LocalEdit};
pub use wheel::{Config, SceneTarget};
pub mod buttons;
pub mod pages;
pub mod validation;
pub use buttons::*;
pub use pages::Pages;

/// Private files can include credentials and learned IR codes. Read them
/// here and send only explicitly selected fields to the public compiler.
pub fn local(input: impl AsRef<[u8]>, comments: bool) -> Result<Json> {
    use bounded_json::{Options, Problem};
    use zeroize::Zeroizing;
    let raw = input.as_ref();
    if raw.len() > 4 * 1024 * 1024 {
        return Err("Settings too large.".into());
    }
    let mut bytes = Zeroizing::new(vec![0; raw.len()]);
    let mut slots = vec![[0; 4]; bounded_json::slot_capacity(raw)];
    let root = bounded_json::parse(
        raw,
        &mut bytes,
        &mut slots,
        Options {
            comments,
            ..Default::default()
        },
    )
    .map_err(|err| match err.problem {
        Problem::Duplicate => "Duplicate JSON key in settings.",
        Problem::Depth => "Settings nested too deeply.",
        _ => "Invalid settings JSON",
    })?;
    json_values::owned(root).ok_or_else(|| "Invalid settings JSON".into())
}
pub mod handsets;
