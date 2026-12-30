//! Public page content shared by USB, Webmin and local settings. The
//! field list also supplies the typed layout reader and writer.
use super::{Kind, ResultDoc, Value, Writer};
use core::fmt;
use puck_dial::gestures::RADIUS;

use super::assets::ROLES;
use puck_dial::model::{At, ListLayout, PageContent};
pub enum ContentField<'a> {
    Readout(At),
    Caption(&'a str),
}

// A validation-only caller supplies no destination. Installation passes a
// private layout. Only a fully validated layout is published by project_pages.
type Slot<T> = (&'static str, fn(&mut PageContent) -> &mut T);

struct Group<'a> {
    page: &'a str,
    name: &'a str,
    fields: Value<'a>,
}

impl Group<'_> {
    fn unexpected(&self, writer: &mut Writer<'_>) -> super::Failure {
        writer.invalid(format_args!(
            "Unexpected field at pages.{}.{}",
            self.page, self.name
        ))
    }

    fn read<'a, T>(
        &self,
        writer: &mut Writer<'a>,
        mut layout: Option<&mut PageContent>,
        slots: &[Slot<T>],
        decode: fn(&mut Writer<'a>, Value<'_>, fmt::Arguments<'_>, Option<&mut T>) -> ResultDoc,
    ) -> ResultDoc {
        for (name, value) in self.fields.members() {
            let Some(&(_, slot)) = slots.iter().find(|(key, _)| *key == name) else {
                return Err(self.unexpected(writer));
            };
            let path = format_args!("pages.{}.{}.{name}", self.page, self.name);
            decode(writer, value, path, layout.as_deref_mut().map(slot))?;
        }
        Ok(())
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
        pub fn visit(
            content: &PageContent,
            mut emit: impl FnMut(&'static str, &'static str, &'static str, ContentField<'_>),
        ) {
            $($(emit(
                stringify!($page), stringify!($group), stringify!($name),
                field!($group, content.$page.$($part.)?$name),
            );)*)*
        }

        impl Group<'_> {
            fn apply(&self, writer: &mut Writer<'_>, layout: Option<&mut PageContent>) -> ResultDoc {
                if self.fields.kind() != Kind::Object {
                    return Err(self.unexpected(writer));
                }
                match (self.page, self.name) {
                    $((stringify!($page), stringify!($group)) => self.read(
                        writer,
                        layout,
                        &[$((stringify!($name), |c| &mut c.$page.$($part.)?$name)),*],
                        Writer::$group,
                    ),)*
                    _ if self.fields.count() == 0 => Ok(()),
                    _ => Err(self.unexpected(writer)),
                }
            }
        }
    };
}

schema! {
    home readouts { source, volume, progress, percent, time, audio, video, notice }
    home captions { muted, play, pause }
    settings captions {
        screen, sleep, playback, volume, audio, video, pairing, network, shortcuts, switches, ir,
        browse, save, restore
    }
    network readouts {
        heading, wifi, signal, checking, ssid, ip, top_rule, off, hint, instructions, webmin,
        login, bottom_rule, build
    }
    network captions {
        title, wireless, waiting, disconnected, no_address, address, disabled, open, sign_in,
        back
    }
    favorites readouts { heading, notice }
    favorites captions { title, back }
    receiver readouts {
        source, volume, progress, percent, time, audio, detail, notice, video, badge
    }
    receiver captions { muted, status }
    observer readouts {
        [readout] source, [readout] volume, [readout] progress, [readout] percent,
        [readout] time, [readout] audio, [readout] detail, [readout] notice, [readout] video,
        [readout] badge, observer, format, header, mode
    }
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

impl Writer<'_> {
    fn caption<'a>(&mut self, value: Value<'a>, path: fmt::Arguments<'_>) -> ResultDoc<&'a str> {
        let Some(s) = value.text() else {
            return Err(self.invalid(format_args!("Expected text at {path}")));
        };
        if s.trim_matches(' ').is_empty()
            || s.len() > 28
            || !s.bytes().all(|b| (32..=126).contains(&b))
        {
            return Err(self.invalid(format_args!("Use 1-28 printable characters at {path}")));
        }
        Ok(s)
    }

    fn captions(
        &mut self,
        value: Value<'_>,
        path: fmt::Arguments<'_>,
        slot: Option<&mut String>,
    ) -> ResultDoc {
        let text = self.caption(value, path)?;
        if let Some(slot) = slot {
            text.clone_into(slot);
        }
        Ok(())
    }

    pub(super) fn list_labels(
        &mut self,
        list: Value<'_>,
        page: fmt::Arguments<'_>,
        mut layout: Option<&mut ListLayout>,
    ) -> ResultDoc {
        if list.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at {page}.list")));
        }
        for name in ["title", "exit_label"] {
            let Some(value) = list.get(name) else {
                continue;
            };
            // An empty label follows the currently open menu.
            let text = if value.text() == Some("") {
                ""
            } else {
                self.caption(value, format_args!("{page}.list.{name}"))?
            };
            if let Some(out) = &mut layout {
                let slot = if name == "title" {
                    &mut out.title
                } else {
                    &mut out.exit_label
                };
                text.clone_into(slot);
            }
        }
        Ok(())
    }

    fn readouts(
        &mut self,
        v: Value<'_>,
        path: fmt::Arguments<'_>,
        slot: Option<&mut At>,
    ) -> ResultDoc {
        if v.kind() == Kind::False {
            if let Some(at) = slot {
                at.2 = 0;
            }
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
        if let Some(slot) = slot {
            *slot = At(x, y, width);
        }
        Ok(())
    }

    fn timeouts(
        &mut self,
        values: Value<'_>,
        name: &str,
        maximum: i32,
        mut target: Option<&mut Vec<i32>>,
    ) -> ResultDoc {
        if values.kind() != Kind::Array || values.count() == 0 {
            return Err(self.invalid(format_args!(
                "Expected a nonempty list at pages.settings.{name}"
            )));
        }
        if let Some(out) = &mut target {
            out.clear();
            out.reserve(values.count());
        }
        let mut previous = 0;
        for (i, value) in values.elements().enumerate() {
            let Some(n) = value
                .integer()
                .and_then(|n| i32::try_from(n).ok())
                .filter(|&v| v > previous && v <= maximum)
            else {
                return Err(self.invalid(format_args!(
                    "Use increasing whole numbers from 1 to {maximum} at pages.settings.{name}[{i}]"
                )));
            };
            if let Some(out) = &mut target {
                out.push(n);
            }
            previous = n;
        }
        Ok(())
    }

    fn role_labels(&mut self, roles: Value<'_>, mut layout: Option<&mut PageContent>) -> ResultDoc {
        if roles.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages.handsets.roles")));
        }
        for (name, role) in roles.members() {
            let index = ROLES.iter().position(|&role| role == name);
            let (Some(index), Some(label), Some(icon), 2) =
                (index, role.get("label"), role.get("icon"), role.count())
            else {
                return Err(self.invalid(format_args!(
                    "Expected a handset label and icon at pages.handsets.roles.{name}"
                )));
            };
            let Some(icon @ ("volume" | "image" | "video" | "play")) = icon.text() else {
                return Err(self.invalid(format_args!(
                    "Unknown icon at pages.handsets.roles.{name}.icon"
                )));
            };
            let text = self.caption(label, format_args!("pages.handsets.roles.{name}.label"))?;
            if let Some(out) = &mut layout {
                let target = &mut out.handsets.roles[index];
                text.clone_into(&mut target.label);
                icon.clone_into(&mut target.icon);
            }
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
                if !self.content_field(page, group, fields, None)? {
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
        layout: Option<&mut PageContent>,
    ) -> ResultDoc<bool> {
        match (page, group) {
            ("handsets", "roles") => self.role_labels(fields, layout)?,
            ("settings", "screen_seconds") => self.timeouts(
                fields,
                group,
                3600,
                layout.map(|c| &mut c.settings.screen_seconds),
            )?,
            ("settings", "sleep_minutes") => self.timeouts(
                fields,
                group,
                1440,
                layout.map(|c| &mut c.settings.sleep_minutes),
            )?,
            ("settings", "list") => self.list_labels(
                fields,
                format_args!("pages.settings"),
                layout.map(|c| &mut c.settings.list),
            )?,
            (_, "captions" | "readouts") => {
                Group {
                    page,
                    name: group,
                    fields,
                }
                .apply(self, layout)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
