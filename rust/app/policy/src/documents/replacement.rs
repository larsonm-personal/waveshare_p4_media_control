//! Public review groups and the individual files to update on the device.
use super::*;
use bounded_json::quoted;

pub const EDITABLE: [(&str, Section); 4] = [
    ("display", Section::Display),
    ("pages", Section::Pages),
    ("scenes", Section::Scenes),
    ("room", Section::Room),
];

fn equal_number(a: &str, b: &str) -> bool {
    use Numeric::*;
    if a == b {
        return true;
    }
    match (numeric(a), numeric(b)) {
        (Some(Integer(0)), Some(Unsigned(0))) | (Some(Unsigned(0)), Some(Integer(0))) => true,
        (Some(Real(a)), Some(Unsigned(b))) | (Some(Unsigned(b)), Some(Real(a))) => {
            a >= 0. && a < u64::MAX as f64 && a as u64 == b && a == b as f64
        }
        (Some(Real(a)), Some(Integer(b))) | (Some(Integer(b)), Some(Real(a))) => {
            a >= i64::MIN as f64 && a as i64 == b && a == b as f64
        }
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

// Descent is capped by the public parser's depth limit. Both input
// documents usually come from an ordered host map. Only pay for lookup
// when someone has reordered members in a draft.
fn same(a: Value<'_>, b: Value<'_>) -> bool {
    if a.kind() != b.kind() || a.count() != b.count() {
        return false;
    }
    match a.kind() {
        Kind::Number => equal_number(
            a.number().unwrap_or_default(),
            b.number().unwrap_or_default(),
        ),
        Kind::String => a.text() == b.text(),
        Kind::Object => a
            .members()
            .zip(b.members())
            .all(|((key, old), (other, next))| {
                if key == other {
                    same(old, next)
                } else {
                    b.get(key).is_some_and(|v| same(old, v))
                }
            }),
        Kind::Array => a
            .elements()
            .zip(b.elements())
            .all(|(old, next)| same(old, next)),
        _ => true,
    }
}

fn room_changed(base: Value<'_>, edit: Value<'_>) -> bool {
    ROOM.iter()
        .any(|key| !unchanged(base.get(key), edit.get(key)))
}

impl Writer<'_> {
    pub(super) fn whole(&mut self, wheel: Value<'_>) -> ResultDoc {
        self.room(wheel, true)?;
        if wheel.get("pages").is_none_or(|x| x.kind() != Kind::Object)
            || wheel.get("scenes").is_none_or(|x| x.kind() != Kind::Array)
        {
            return Err(self.invalid(format_args!("Missing pages or scenes.")));
        }
        Ok(())
    }

    /// Report the four user-facing groups in display order. The room
    /// contains several top-level keys. Only the other groups are nested.
    pub fn changed_sections(
        &mut self,
        base: Value<'_>,
        edit: Value<'_>,
    ) -> ResultDoc<Vec<&'static str>> {
        self.used = 0;
        self.whole(base)?;
        self.whole(edit)?;
        let mut names = Vec::new();
        for (key, section) in EDITABLE {
            let changed = if section == Section::Room {
                room_changed(base, edit)
            } else {
                !unchanged(base.get(key), edit.get(key))
            };
            if changed {
                names.push(key);
            }
        }
        Ok(names)
    }

    fn merge(
        &mut self,
        base: Value<'_>,
        edit: Value<'_>,
        part: Section,
        name: &str,
    ) -> fmt::Result {
        self.write_char('{')?;
        let mut comma = false;
        let mut member = |key: &str, value: Value<'_>| {
            if comma {
                self.write_char(',')?;
            }
            comma = true;
            quoted(self, key)?;
            self.write_char(':')?;
            value.write_json(self, false)
        };
        for (key, old) in base.members() {
            if part == Section::Room && ROOM.contains(&key) {
                continue;
            }
            member(key, if key == name { edit } else { old })?;
        }
        if part == Section::Room {
            for (key, value) in edit.members() {
                member(key, value)?;
            }
        }
        self.write_char('}')
    }

    /// Merge one section into the public wheel. The installer normalizes
    /// and checks the resulting wheel before comparing it to its base.
    pub fn replace(&mut self, part: Section, base: Value<'_>, edit: Value<'_>) -> ResultDoc {
        self.used = 0;
        self.whole(base)?;
        let name = match part {
            Section::Room => {
                self.room(edit, false)?;
                "room"
            }
            Section::Display => {
                self.display(edit, true)?;
                "display"
            }
            Section::Pages => "pages",
            Section::Scenes => "scenes",
            _ => return Err(self.invalid(format_args!("Unknown settings section"))),
        };
        if self.merge(base, edit, part, name).is_err() || self.used > MAX_RECORD {
            self.used = 0;
            if self.buf.len() < MAX_RECORD {
                return Err(Failure::Capacity);
            }
            return Err(self.fail(Failure::Length, format_args!("Wheel too large.")));
        }
        Ok(())
    }
}

fn file_slot(key: &str, location: Location) -> ResultDoc<usize> {
    FILES
        .iter()
        .position(|f| f.key == key && f.location == location)
        .ok_or(Failure::Unknown)
}

pub(super) fn slots(wheel: Value<'_>) -> ResultDoc<[Option<Value<'_>>; FILE_COUNT]> {
    let mut files = [None; FILE_COUNT];
    for (key, value) in wheel.members() {
        match key {
            "pages" => {
                for (page, child) in value.members() {
                    if page != "menus" {
                        files[file_slot(page, Location::Page)?] = Some(child);
                        continue;
                    }
                    if child.kind() != Kind::Array {
                        return Err(Failure::Shape);
                    }
                    for item in child.elements() {
                        let name = item
                            .get("source")
                            .and_then(Value::text)
                            .ok_or(Failure::Shape)?;
                        let slot = file_slot(name, Location::Menu)?;
                        if files[slot].replace(item).is_some() {
                            return Err(Failure::Shape);
                        }
                    }
                }
            }
            "scenes" | "display" => files[file_slot(key, Location::Root)?] = Some(value),
            _ => (),
        }
    }
    Ok(files)
}

fn unchanged(old: Option<Value<'_>>, new: Option<Value<'_>>) -> bool {
    match (old, new) {
        (Some(a), Some(b)) => same(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Only a scene change or a room change beyond the volume ceiling
/// invalidates the active bank. Page and display changes can be applied live.
pub struct Publication<'a> {
    pub reload: bool,
    pub(super) changed: [bool; FILE_COUNT],
    pub(super) parts: [Option<Value<'a>>; FILE_COUNT],
    pub(super) wheel: Value<'a>,
}

impl Writer<'_> {
    pub fn publication<'a>(
        &mut self,
        base: Value<'_>,
        edit: Value<'a>,
    ) -> ResultDoc<Publication<'a>> {
        self.used = 0;
        self.whole(base)?;
        self.whole(edit)?;
        let old = slots(base)?;
        let parts = slots(edit)?;
        let mut changed = [false; FILE_COUNT];
        let mut reload = false;
        for (i, (before, after)) in old.into_iter().zip(parts.iter().copied()).enumerate() {
            if !unchanged(before, after) {
                changed[i] = true;
                reload |= FILES[i].location == Location::Root && FILES[i].key == "scenes";
            }
        }
        for key in ROOM {
            if !unchanged(base.get(key), edit.get(key)) {
                changed[file_slot("room", Location::Root)?] = true;
                if *key != "volume_ceiling_db" {
                    reload = true;
                    break;
                }
            }
        }
        Ok(Publication {
            reload,
            changed,
            parts,
            wheel: edit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &[u8] =
        br#"{"version":4,"display":{},"pages":{"a":1,"b":2},"scenes":[0,1],"demo":{}}"#;
    fn attempt(part: Section, edit: &[u8], out: &mut [u8]) -> ResultDoc<usize> {
        let (mut a, mut b) = ([0u8; 512], [0u8; 512]);
        let (mut sa, mut sb) = ([[0; 4]; 128], [[0; 4]; 128]);
        let base = read(BASE, false, &mut a, &mut sa).unwrap();
        let next = read(edit, true, &mut b, &mut sb).unwrap();
        let mut writer = Writer::new(out);
        match writer.replace(part, base, next) {
            Ok(()) => Ok(writer.written().len()),
            Err(e) => {
                if e == Failure::Capacity {
                    assert!(writer.written().is_empty());
                }
                Err(e)
            }
        }
    }
    fn plan(edit: &[u8]) -> ResultDoc<(Vec<&'static str>, bool)> {
        let (mut a, mut b) = ([0u8; 512], [0u8; 512]);
        let (mut sa, mut sb) = ([[0; 4]; 128], [[0; 4]; 128]);
        let old = read(
            br#"{
            "version": 4,
            "display": {},
            "pages": {"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[]},
            "scenes": []
        }"#,
            false,
            &mut a,
            &mut sa,
        )
        .unwrap();
        let new = read(edit, false, &mut b, &mut sb).unwrap();
        let publication = Writer::new(&mut [0; 512]).publication(old, new)?;
        let mut names = Vec::new();
        for (changed, file) in publication.changed.into_iter().zip(FILES.iter()) {
            if changed {
                names.push(file.name);
            }
        }
        Ok((names, publication.reload))
    }
    #[test]
    fn public_file_identity_and_reload_scope() {
        assert_eq!(
            plan(
                br#"{
            "pages": {"menus":[{"source":"shortcuts"}],"scenes":{},"shortcuts":[]},
            "scenes": [],
            "display": {},
            "version": 4
        }"#
            ),
            Ok((vec![], false))
        );
        assert_eq!(
            plan(
                br#"{
            "version": 4,
            "display": {},
            "pages": {"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[]},
            "scenes": [],
            "volume_ceiling_db": -39.5
        }"#
            ),
            Ok((vec!["room.jsonc"], false))
        );
        assert_eq!(
            plan(
                br#"{
            "version": 4,
            "display": {},
            "pages": {"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[]},
            "scenes": [],
            "remotes": {}
        }"#
            ),
            Ok((vec!["room.jsonc"], true))
        );
        assert_eq!(
            plan(
                br#"{
            "version": 4,
            "display": {},
            "pages": {"scenes":{"x":1},"menus":[{"source":"shortcuts","a":1}],"shortcuts":[]},
            "scenes": []
        }"#
            ),
            Ok((
                vec!["pages/scenes.jsonc", "pages/menu_shortcuts.jsonc"],
                false
            ))
        );
        assert_eq!(
            plan(
                br#"{
            "version": 4,
            "display": {},
            "pages": {"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[0]},
            "scenes": [0]
        }"#
            ),
            Ok((vec!["scenes.jsonc", "pages/shortcuts.jsonc"], true))
        );
        assert_eq!(
            plan(
                br#"{
            "version": 4,
            "display": {},
            "pages": {"menus":[{"source":"shortcuts"},{"source":"shortcuts"}]},
            "scenes": []
        }"#
            ),
            Err(Failure::Shape)
        );
        assert_eq!(
            plan(
                br#"{
            "version": 4,
            "display": {},
            "pages": {"other":{}},
            "scenes": []
        }"#
            ),
            Err(Failure::Unknown)
        );
        assert!(
            plan(br#"{"version":4,"display":{},"pages":{},"scenes":[],"volume_ceiling_db":-39.2}"#)
                .is_err()
        );
    }
    #[test]
    fn review_object_order_numbers_and_sequences() {
        let (mut a, mut b) = ([0u8; 512], [0u8; 512]);
        let (mut sa, mut sb) = ([[0; 4]; 128], [[0; 4]; 128]);
        let base = read(BASE, false, &mut a, &mut sa).unwrap();
        let mut out = [0; 512];
        let mut writer = Writer::new(&mut out);
        let same =
            br#"{"scenes":[0,1],"display":{},"version":4,"demo":{},"pages":{"b":2,"\u0061":1.0}}"#;
        let reordered = read(same, true, &mut b, &mut sb).unwrap();
        assert!(writer.changed_sections(base, reordered).unwrap().is_empty());
        let other = br#"{"scenes":[1,0],"display":{},"version":4,"pages":{"b":2,"a":1}}"#;
        let edit = read(other, false, &mut b, &mut sb).unwrap();
        assert_eq!(
            writer.changed_sections(base, edit).unwrap(),
            ["scenes", "room"]
        );
        assert!(writer.written().is_empty());
        assert!(!equal_number("9007199254740993", "9007199254740992.0"));
        assert!(equal_number("-0", "0"));
    }
    #[test]
    fn exact_public_proposal_or_no_output() {
        let mut out = [0; 512];
        let expected = br#"{"display":{},"pages":{"a":1,"b":2},"scenes":[0,1],"version":4}"#;
        let edit = br#"{"version":4}"#;
        assert_eq!(
            attempt(Section::Room, edit, &mut out[..expected.len()]),
            Ok(expected.len())
        );
        assert_eq!(&out[..expected.len()], expected);
        assert_eq!(
            attempt(Section::Room, edit, &mut out[..expected.len() - 1]),
            Err(Failure::Capacity)
        );
        for unapproved in [
            br#"{"version":4,"setup":{}}"#.as_slice(),
            br#"{"version":4,"wifi":{}}"#,
            br#"{"version":4,"pages":{}}"#,
        ] {
            assert_eq!(
                attempt(Section::Room, unapproved, &mut out),
                Err(Failure::Unknown)
            );
        }
        assert_eq!(attempt(Section::Value, edit, &mut out), Err(Failure::Shape));
    }
}
