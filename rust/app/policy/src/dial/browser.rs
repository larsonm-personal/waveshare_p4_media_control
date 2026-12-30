//! The same bounded syntax for browser requests and native replay.
use crate::gestures::RADIUS;
use confirmed_volume::MAX_CHANGE;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Turn(i32),
    Tap([i32; 4]),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Syntax,
    Outside,
}

pub fn parse(text: &str) -> Result<Gesture, Invalid> {
    use Invalid::*;
    if text.len() > 64 || !text.is_ascii() || text.ends_with(|c: char| c.is_ascii_whitespace()) {
        return Err(Syntax);
    }
    let mut parts = text.split_ascii_whitespace();
    let read = |token: Option<&str>| token.and_then(|v| v.parse::<i32>().ok());
    let result = match parts.next() {
        Some("turn") => {
            let steps = read(parts.next()).ok_or(Syntax)?;
            if steps == 0 || !(-MAX_CHANGE..=MAX_CHANGE).contains(&steps) {
                return Err(Syntax);
            }
            Gesture::Turn(steps)
        }
        Some("touch") => {
            let mut tap = [0; 4];
            for coord in &mut tap {
                *coord = read(parts.next())
                    .filter(|n| (0..2 * RADIUS).contains(n))
                    .ok_or(Outside)?;
            }
            Gesture::Tap(tap)
        }
        _ => return Err(Syntax),
    };
    if parts.next().is_some() {
        return Err(Syntax);
    }
    Ok(result)
}

use crate::{
    bindings::Device,
    menu::Tab,
    model::Key,
    shortcuts::{Modifiers, Trigger},
};
use bounded_json::{Kind, Options, Value};

/// One action can never supply device readings, worker confirmations,
/// credentials, a clock value or a decision about its own authorization.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Gesture(Gesture),
    Page(Tab),
    TvKey(&'static str),
    ShieldKey(&'static str),
    Handset {
        role: Device,
        revision: u32,
        x: f64,
        y: f64,
    },
    Guide(bool),
    Follow(bool),
    Shortcut(Trigger),
    Usage(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Submission {
    pub version: u32,
    pub action: Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    Invalid,
    Stale,
    Reopen,
    Outside,
}

fn serial(value: Option<Value<'_>>) -> Option<u32> {
    let digits = value?.text()?;
    if (digits.len() > 1 && digits.starts_with('0'))
        || !digits.bytes().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

fn coordinate(value: Option<Value<'_>>) -> Result<f64, Reject> {
    value
        .and_then(Value::real)
        .filter(|n| (0.0..=65535.0).contains(n))
        .ok_or(Reject::Invalid)
}

pub const REQUEST_LIMIT: usize = 1024;
const WEB_KEYS: &[&str] = &[
    "up", "down", "left", "right", "select", "back", "home", "toggle", "settings",
];
fn web_page(name: &str) -> Option<Tab> {
    Some(match name {
        "home" => Tab::Home,
        "favorites" => Tab::Favorites,
        "network" => Tab::Network,
        "pairing" => Tab::Pairing,
        "settings" => Tab::Settings,
        "scenes" => Tab::Scenes,
        "shortcuts" => Tab::Shortcuts,
        "keypad" => Tab::Keypad,
        _ => return None,
    })
}

/// The largest command has five fields. Reject nested values, duplicate
/// keys and extra fields even when part of the object is a legal action.
pub fn submit(bytes: &[u8]) -> Result<Submission, Reject> {
    let invalid = Reject::Invalid;
    if bytes.len() > REQUEST_LIMIT {
        return Err(invalid);
    }
    let mut data = [0; 256];
    let mut slots = [[0; 4]; 11];
    let form = bounded_json::parse(
        bytes,
        &mut data,
        &mut slots,
        Options {
            comments: false,
            max_depth: 1,
        },
    )
    .map_err(|_| invalid)?;
    if form.kind() != Kind::Object {
        return Err(invalid);
    }
    let version = serial(form.get("version")).ok_or(Reject::Stale)?;
    let text = |key| form.get(key).and_then(Value::text).ok_or(invalid);
    let flag = |key| form.get(key).and_then(Value::as_bool).ok_or(invalid);
    let role = |key| {
        let role = text(key)?;
        Device::ALL
            .into_iter()
            .find(|d| d.role() == role)
            .ok_or(invalid)
    };
    let has = |key| form.get(key).is_some();
    let action = match form.count() {
        2 if has("page") => Action::Page(web_page(text("page")?).ok_or(invalid)?),
        2 if has("gesture") => {
            Action::Gesture(parse(text("gesture")?).map_err(|reason| match reason {
                Invalid::Outside => Reject::Outside,
                Invalid::Syntax => invalid,
            })?)
        }
        2 if has("guide") => Action::Guide(flag("guide")?),
        2 if has("follow") => Action::Follow(flag("follow")?),
        3 if has("remote") => {
            let key = text("key")?;
            let command = WEB_KEYS
                .iter()
                .copied()
                .find(|&name| name == key)
                .ok_or(invalid)?;
            match role("remote")? {
                Device::Tv => Action::TvKey(command),
                Device::Shield => Action::ShieldKey(command),
                _ => return Err(invalid),
            }
        }
        4 | 5 if has("handset") => {
            let revision = serial(form.get("revision")).ok_or(Reject::Reopen)?;
            Action::Handset {
                role: role("handset")?,
                revision,
                x: coordinate(form.get("x"))?,
                y: coordinate(form.get("y"))?,
            }
        }
        2 | 4 if has("usage") => {
            let usage = form
                .get("usage")
                .and_then(Value::integer)
                .and_then(|n| u8::try_from(n).ok())
                .ok_or(invalid)?;
            if form.count() == 2 && Key::usage(usage.into()) != Key::None {
                Action::Usage(usage)
            } else if form.count() == 4 {
                let ctrl = match text("modifier")? {
                    "ctrl" => true,
                    "alt" => false,
                    _ => return Err(invalid),
                };
                let modifiers = Modifiers::from_keys(ctrl, flag("shift")?);
                Action::Shortcut(Trigger::new(usage, modifiers).ok_or(invalid)?)
            } else {
                return Err(invalid);
            }
        }
        _ => return Err(invalid),
    };
    Ok(Submission { version, action })
}
