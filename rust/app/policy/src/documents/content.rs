//! Public page content shared by USB, Webmin and local settings. The
//! field list also supplies the typed layout reader and writer.
use super::{Kind, ResultDoc, Value, Writer};
use crate::gestures::RADIUS;
use core::fmt;

use super::assets::ROLES;
use crate::model::{At, PageContent};
pub enum ContentField<'a> {
    Readout(At),
    Caption(&'a str),
}

fn readouts(slot: &mut At, value: Value<'_>) {
    if value.kind() == Kind::False {
        slot.2 = 0;
    } else {
        let mut raw = value.elements();
        let [x, y, w] =
            std::array::from_fn(|_| raw.next().and_then(Value::integer).unwrap_or_default() as i32);
        *slot = At(x, y, w);
    }
}

fn captions(slot: &mut String, value: Value<'_>) {
    *slot = value.text().unwrap_or_default().into();
}

fn replace_fields<T>(
    fields: Value<'_>,
    slots: &mut [(&str, &mut T)],
    update: fn(&mut T, Value<'_>),
) {
    for (name, slot) in slots {
        if let Some(value) = fields.get(name) {
            update(slot, value);
        }
    }
}

macro_rules! field {
    (readouts, $value:expr) => {
        ContentField::Readout($value)
    };
    (captions, $value:expr) => {
        ContentField::Caption(&$value)
    };
}

// Validation, group edits and read-only export share these field names.
// An optional bracketed component keeps nested layout names off the wire.
macro_rules! schema {
    ($( $page:ident $group:ident { $($( [$part:ident] )? $name:ident),* } )*) => {
        const CONTENT: &[(&str, &str, &[&str])] = &[
            $((stringify!($page), stringify!($group), &[$(stringify!($name)),*])),*
        ];

        pub fn visit(
            content: &PageContent,
            mut emit: impl FnMut(&'static str, &'static str, &'static str, ContentField<'_>),
        ) {
            $($(emit(
                stringify!($page), stringify!($group), stringify!($name),
                field!($group, content.$page.$($part.)?$name),
            );)*)*
        }

        fn apply_group(content: &mut PageContent, page: &str, group: &str, fields: Value<'_>) {
            match (page, group) {
                $((stringify!($page), stringify!($group)) => {
                    replace_fields(fields, &mut [
                        $((stringify!($name), &mut content.$page.$($part.)?$name)),*
                    ], $group);
                })*
                _ => {}
            }
        }
    };
}

schema! {
    home readouts { source, volume, progress, percent, time, audio, video, notice }
    home captions { muted, play, pause }
    settings captions { screen, sleep, playback, volume, audio, video, pairing, network, shortcuts, switches, ir, browse, save, restore }
    network readouts { heading, wifi, signal, checking, ssid, ip, top_rule, off, hint, instructions, webmin, login, bottom_rule, build }
    network captions { title, wireless, waiting, disconnected, no_address, address, disabled, open, sign_in, back }
    favorites readouts { heading, notice }
    favorites captions { title, back }
    receiver readouts { source, volume, progress, percent, time, audio, detail, notice, video, badge }
    receiver captions { muted, status }
    observer readouts { [readout] source, [readout] volume, [readout] progress, [readout] percent, [readout] time, [readout] audio, [readout] detail, [readout] notice, [readout] video, [readout] badge, observer, format, header, mode }
    observer captions { [readout] muted, [readout] status }
    playback readouts { observer, source, percent, time, detail, audio, video, badge }
    playback captions { status, unavailable }
    step readouts { source, volume, audio, detail, zone }
    step captions { muted, status }
    remote readouts { heading, source, notice }
    remote captions { title }
    handset readouts { title }
    handset captions { back }
    handsets captions { back, missing }
}

pub(super) fn apply(c: &mut PageContent, page: &str, group: &str, fields: Value<'_>) {
    match (page, group) {
        ("handsets", "roles") => {
            for (i, &role) in ROLES.iter().enumerate() {
                if let Some(v) = fields.get(role) {
                    c.handsets.roles[i].label = v
                        .get("label")
                        .and_then(Value::text)
                        .unwrap_or_default()
                        .into();
                    c.handsets.roles[i].icon = v
                        .get("icon")
                        .and_then(Value::text)
                        .unwrap_or_default()
                        .into();
                }
            }
        }
        ("settings", "screen_seconds" | "sleep_minutes") => {
            let choices = fields
                .elements()
                .filter_map(Value::integer)
                .map(|n| n as i32)
                .collect();
            if group == "screen_seconds" {
                c.settings.screen_seconds = choices;
            } else {
                c.settings.sleep_minutes = choices;
            }
        }
        _ => apply_group(c, page, group, fields),
    }
}

impl Writer<'_> {
    fn caption(&mut self, value: Value<'_>, path: fmt::Arguments<'_>) -> ResultDoc {
        let Some(s) = value.text() else {
            return Err(self.invalid(format_args!("Expected text at {path}")));
        };
        if s.trim_matches(' ').is_empty()
            || s.len() > 28
            || !s.bytes().all(|b| (32..=126).contains(&b))
        {
            return Err(self.invalid(format_args!("Use 1-28 printable characters at {path}")));
        }
        Ok(())
    }
    pub(super) fn list_labels(&mut self, list: Value<'_>, page: fmt::Arguments<'_>) -> ResultDoc {
        if list.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at {page}.list")));
        }
        for name in ["title", "exit_label"] {
            if let Some(text) = list.get(name)
                && text.text() != Some("")
            {
                self.caption(text, format_args!("{page}.list.{name}"))?;
            }
        }
        Ok(())
    }
    fn readout(&mut self, v: Value<'_>, path: fmt::Arguments<'_>) -> ResultDoc {
        if v.kind() == Kind::False {
            return Ok(());
        }
        let mut dims = [0; 3];
        let bad = |w: &mut Self| w.invalid(format_args!("Use [x, y, width] or false at {path}"));
        if v.kind() != Kind::Array || v.count() != 3 {
            return Err(bad(self));
        }
        for (n, raw) in dims.iter_mut().zip(v.elements()) {
            *n = raw
                .integer()
                .and_then(|m| i32::try_from(m).ok())
                .filter(|v| (-RADIUS..=2 * RADIUS).contains(v))
                .ok_or_else(|| bad(self))?;
        }
        let [x, y, width] = dims;
        if width < 16 || 2 * x.abs() + width > 2 * RADIUS || x * x + y * y >= RADIUS * RADIUS {
            return Err(self.invalid(format_args!("Readout outside dial at {path}")));
        }
        Ok(())
    }
    fn timeouts(&mut self, values: Value<'_>, name: &str, maximum: i64) -> ResultDoc {
        if values.kind() != Kind::Array || values.count() == 0 {
            return Err(self.invalid(format_args!(
                "Expected a nonempty list at pages.settings.{name}"
            )));
        }
        let mut previous = 0;
        for (i, value) in values.elements().enumerate() {
            let Some(n) = value.integer().filter(|&v| v > previous && v <= maximum) else {
                return Err(self.invalid(format_args!(
                    "Use increasing whole numbers from 1 to {maximum} at pages.settings.{name}[{i}]"
                )));
            };
            previous = n;
        }
        Ok(())
    }
    fn role_labels(&mut self, roles: Value<'_>) -> ResultDoc {
        if roles.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages.handsets.roles")));
        }
        for (name, role) in roles.members() {
            let valid = ROLES.contains(&name)
                && role.kind() == Kind::Object
                && role.count() == 2
                && role.get("icon").is_some();
            let Some(label) = role.get("label").filter(|_| valid) else {
                return Err(self.invalid(format_args!(
                    "Expected a handset label and icon at pages.handsets.roles.{name}"
                )));
            };
            if !matches!(
                role.get("icon").and_then(Value::text),
                Some("volume" | "image" | "video" | "play")
            ) {
                return Err(self.invalid(format_args!(
                    "Unknown icon at pages.handsets.roles.{name}.icon"
                )));
            }
            self.caption(label, format_args!("pages.handsets.roles.{name}.label"))?;
        }
        Ok(())
    }
    pub(super) fn content(&mut self, doc: Value<'_>) -> ResultDoc {
        if doc.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages")));
        }
        for (page, values) in doc.members() {
            if values.kind() != Kind::Object {
                return Err(self.invalid(format_args!("Expected an object at pages.{page}")));
            }
            for (group, fields) in values.members() {
                if !self.content_field(page, group, fields)? {
                    return Err(
                        self.invalid(format_args!("Unexpected field at pages.{page}.{group}"))
                    );
                }
            }
        }
        Ok(())
    }
    pub(super) fn content_field(
        &mut self,
        page: &str,
        group: &str,
        fields: Value<'_>,
    ) -> ResultDoc<bool> {
        match (page, group) {
            ("handsets", "roles") => self.role_labels(fields)?,
            ("settings", "screen_seconds") => self.timeouts(fields, group, 3600)?,
            ("settings", "sleep_minutes") => self.timeouts(fields, group, 1440)?,
            ("settings", "list") => self.list_labels(fields, format_args!("pages.settings"))?,
            (_, "captions" | "readouts") => {
                let names = CONTENT
                    .iter()
                    .find(|(p, g, _)| page == *p && group == *g)
                    .map_or(&[][..], |(_, _, names)| *names);
                if fields.kind() != Kind::Object
                    || fields.members().any(|(name, _)| !names.contains(&name))
                {
                    return Err(
                        self.invalid(format_args!("Unexpected field at pages.{page}.{group}"))
                    );
                }
                for (name, value) in fields.members() {
                    let path = format_args!("pages.{page}.{group}.{name}");
                    if group == "readouts" {
                        self.readout(value, path)?
                    } else {
                        self.caption(value, path)?
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
