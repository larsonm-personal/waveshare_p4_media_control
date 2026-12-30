//! Public settings. Never accepts a credential store, a device session
//! or a storage callback. The owner supplies all scratch memory.
use bounded_json::Options;
pub use bounded_json::{Error, Kind, Problem, Scratch, Slot, Value, record};
use core::fmt::{self, Write};
mod actions;
pub mod assets;
mod content;
mod controls;
mod files;
mod geometry;
pub use actions::{Binding, COMMANDS, Catalog, DEST, HOME, LEVELS, Role};
pub use content::{ContentField, visit};
pub use controls::{Control, FIELDS, HomeActions, PageActions, ROWS, SECTIONS};
pub mod preview;
pub mod profile;
mod properties;
pub use properties::{CodecCondition, PropertyEdits, SceneProperties, SwitchAlias};
mod render;
mod replacement;
mod settings;
pub mod setup;
mod shortcuts;
mod switches;
pub use targets::Goal;
mod targets;
pub use files::{FILE_COUNT, FILES, File, Location};
pub use render::Export;
pub use replacement::{EDITABLE, Publication};

pub const ROOM: &[&str] = &[
    "version",
    "properties",
    "switches",
    "lighting_scenes",
    "subscenes",
    "receiver_guard",
    "new_scene_defaults",
    "all_off",
    "scene_worker",
    "volume_ceiling_db",
    "remotes",
    "roku_ir",
    "demo",
];
pub const PLAN: &[&str] = &[
    "version",
    "switches",
    "lighting_scenes",
    "subscenes",
    "receiver_guard",
    "new_scene_defaults",
    "all_off",
    "scenes",
];
pub const COLORS: &[&str] = &[
    "text",
    "secondary",
    "accent",
    "warning",
    "background",
    "button",
    "highlight",
    "track",
    "on_accent",
    "border",
];
pub const MENUS: &[&str] = &puck_dial::model::MENU_NAMES;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Value,
    Wheel,
    Display,
    Pages,
    Scenes,
    Room,
    Theme,
    Options,
    Shortcuts,
    Switches,
    Properties,
    Fields,
    Limits,
    Timers,
    Content,
}
impl Section {
    pub fn limit(self) -> usize {
        match self {
            Self::Properties
            | Self::Fields
            | Self::Switches
            | Self::Content
            | Self::Wheel
            | Self::Scenes
            | Self::Pages
            | Self::Value => MAX_RECORD,
            _ => MAX_FILE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Shape,
    Unknown,
    Version,
    Capacity,
    Length,
}

impl From<fmt::Error> for Failure {
    fn from(_: fmt::Error) -> Self {
        Self::Capacity
    }
}

pub type ResultDoc<T = ()> = Result<T, Failure>;

/// Bounded text or diagnostic output. Only the initialized prefix is
/// exposed. A short write discards the whole result.
pub struct Writer<'a> {
    buf: &'a mut [u8],
    used: usize,
}
impl<'a> Writer<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, used: 0 }
    }
    pub fn written(&self) -> &[u8] {
        &self.buf[..self.used]
    }
    fn fail(&mut self, why: Failure, text: fmt::Arguments<'_>) -> Failure {
        self.used = 0;
        if self.write_fmt(text).is_err() {
            self.used = 0;
            Failure::Capacity
        } else {
            why
        }
    }
    fn invalid(&mut self, text: fmt::Arguments<'_>) -> Failure {
        self.fail(Failure::Shape, text)
    }
    fn fields(&mut self, obj: Value<'_>, allowed: &[&str]) -> ResultDoc {
        if obj.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected a settings object.")));
        }
        if obj.members().any(|(k, _)| !allowed.contains(&k)) {
            return Err(self.fail(Failure::Unknown, format_args!("Unknown setting.")));
        }
        Ok(())
    }
    pub fn check(&mut self, part: Section, obj: Value<'_>) -> ResultDoc {
        self.used = 0;
        match part {
            Section::Value => Ok(()),
            Section::Limits => self.limits(obj),
            Section::Timers => {
                self.display(obj, false)?;
                self.timers(obj)
            }
            Section::Switches => self.switch_plan(obj).map(drop),
            Section::Properties => self.scene_properties(obj).map(drop),
            Section::Fields => self.scene_fields(obj).map(drop),
            Section::Wheel => self.room(obj, true),
            Section::Room => self.room(obj, false),
            Section::Display | Section::Options => self.display(obj, part == Section::Display),
            Section::Theme => self.theme(obj),
            Section::Content => self.content(obj),
            Section::Shortcuts => self.shortcuts(obj, Catalog::default()).map(drop),
            Section::Pages => Err(self.invalid(format_args!("Missing page defaults."))),
            Section::Scenes => self.scene_targets(obj).map(drop),
        }
    }
}
impl Write for Writer<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > self.buf.len() - self.used {
            return Err(fmt::Error);
        }
        self.buf[self.used..self.used + s.len()].copy_from_slice(s.as_bytes());
        self.used += s.len();
        Ok(())
    }
}

pub const MAX_FILE: usize = 8192;
pub const MAX_RECORD: usize = 16384;
// Any two successive values need at least an opener, a separator or
// a closer. A sequence of openers also needs a matching set of closers.
pub const MAX_FIELDS: usize = MAX_RECORD / 2 + 1;

pub fn read<'a>(
    text: &[u8],
    comments: bool,
    decoded: &'a mut [u8],
    index: &'a mut [Slot],
) -> Result<Value<'a>, Error> {
    read_in(
        text,
        comments,
        Scratch {
            data: decoded,
            slots: index,
        },
    )
    .map(|(value, _)| value)
}

pub fn read_in<'a>(
    text: &[u8],
    comments: bool,
    scratch: Scratch<'a>,
) -> Result<(Value<'a>, Scratch<'a>), Error> {
    if text.len() > MAX_RECORD {
        return Err(Error {
            at: MAX_RECORD,
            problem: Problem::TooLong,
        });
    }
    scratch.parse(
        text,
        Options {
            comments,
            max_depth: 16,
        },
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Numeric {
    Integer(i64),
    Unsigned(u64),
    Real(f64),
}

/// Preserve signed, unsigned and real categories, including negative
/// integer zero. A large integer outside both integer domains is a real.
pub fn numeric(text: &str) -> Option<Numeric> {
    if text.starts_with('-') {
        if let Ok(i) = text.parse() {
            return Some(Numeric::Integer(i));
        }
    } else if let Ok(u) = text.parse() {
        return Some(Numeric::Unsigned(u));
    }
    text.parse::<f64>()
        .ok()
        .filter(|f| f.is_finite())
        .map(Numeric::Real)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_number_categories() {
        assert_eq!(numeric("-0"), Some(Numeric::Integer(0)));
        assert_eq!(
            numeric("-9223372036854775808"),
            Some(Numeric::Integer(i64::MIN))
        );
        assert_eq!(
            numeric("18446744073709551615"),
            Some(Numeric::Unsigned(u64::MAX))
        );
        assert_eq!(
            numeric("18446744073709551616"),
            Some(Numeric::Real(18446744073709551616.))
        );
        assert_eq!(numeric("3.0"), Some(Numeric::Real(3.)));
        assert_eq!(numeric("1e-1000"), Some(Numeric::Real(0.)));
        assert_eq!(numeric("1e1000"), None);
    }
    #[test]
    fn longest_dense_wheel() {
        let mut bytes = [b' '; MAX_RECORD];
        bytes[0] = b'[';
        for i in (1..MAX_RECORD - 2).step_by(2) {
            bytes[i] = b'0';
            bytes[i + 1] = b',';
        }
        bytes[MAX_RECORD - 2] = b']';
        let mut decoded = [0u8; MAX_RECORD];
        let mut index = [[0; 4]; MAX_FIELDS];
        let tree = read(&bytes, false, &mut decoded, &mut index).unwrap();
        assert_eq!(tree.count(), MAX_RECORD / 2 - 1);
        assert_eq!(tree.records(), MAX_RECORD / 2);
        assert_eq!(
            read(&[b' '; MAX_RECORD + 1], true, &mut decoded, &mut index)
                .unwrap_err()
                .problem,
            Problem::TooLong
        );
    }
}
