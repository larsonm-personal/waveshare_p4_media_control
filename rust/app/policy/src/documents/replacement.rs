//! Four units of review. The caller supplies a public base with no setup
//! records or bank keys. Only the host can choose to retain a proposal.
use super::*;
use bounded_json::quoted;

fn bit(key: &str) -> u32 {
    match key {
        "display" => CHANGE_DISPLAY,
        "pages" => CHANGE_PAGES,
        "scenes" => CHANGE_SCENES,
        _ => CHANGE_ROOM,
    }
}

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

fn changes(old: Value<'_>, next: Value<'_>, mask: u32) -> u32 {
    let mut changed = 0;
    for (key, v) in old.members() {
        let group = bit(key);
        if mask & group != 0 && changed & group == 0 && !next.get(key).is_some_and(|n| same(v, n)) {
            changed |= group;
        }
    }
    for (key, _) in next.members() {
        let group = bit(key);
        if mask & group != 0 && changed & group == 0 && old.get(key).is_none() {
            changed |= group;
        }
    }
    changed
}

impl Writer<'_> {
    fn whole(&mut self, wheel: Value<'_>) -> ResultDoc {
        self.room(wheel, true)?;
        if wheel.get("pages").is_none_or(|x| x.kind() != Kind::Object)
            || wheel.get("scenes").is_none_or(|x| x.kind() != Kind::Array)
        {
            return Err(self.invalid(format_args!("Missing pages or scenes.")));
        }
        Ok(())
    }
    fn merge(&mut self, base: Value<'_>, edit: Value<'_>, section: u32) -> fmt::Result {
        self.write_char('{')?;
        let mut comma = false;
        for (key, old) in base
            .members()
            .filter(|(k, _)| section != CHANGE_ROOM || bit(k) != CHANGE_ROOM)
            .chain(edit.members().filter(|_| section == CHANGE_ROOM))
        {
            if comma {
                self.write_char(',')?;
            }
            comma = true;
            quoted(self, key)?;
            self.write_char(':')?;
            let value = if section != CHANGE_ROOM && bit(key) == section {
                edit
            } else {
                old
            };
            value.write_json(self, false)?;
        }
        self.write_char('}')
    }

    /// Emit a complete replacement for one edited section. Once default
    /// expansion and linked checks finish, compare the exact normalized
    /// wheel with the same base. A whole-wheel review needs only the mask.
    pub fn replace(&mut self, part: Section, base: Value<'_>, edit: Value<'_>) -> ResultDoc<u32> {
        self.used = 0;
        self.whole(base)?;
        let (group, key) = match part {
            Section::Wheel => {
                self.whole(edit)?;
                return Ok(changes(base, edit, u32::MAX));
            }
            Section::Room => {
                self.room(edit, false)?;
                (CHANGE_ROOM, "")
            }
            Section::Display => {
                self.display(edit, true)?;
                (CHANGE_DISPLAY, "display")
            }
            Section::Pages => (CHANGE_PAGES, "pages"),
            Section::Scenes => (CHANGE_SCENES, "scenes"),
            _ => return Err(self.invalid(format_args!("Unknown settings section"))),
        };
        if self.merge(base, edit, group).is_err() || self.used > MAX_RECORD {
            self.used = 0;
            if self.buf.len() < MAX_RECORD {
                return Err(Failure::Capacity);
            }
            return Err(self.fail(Failure::Length, format_args!("Wheel too large.")));
        }
        if group == CHANGE_ROOM {
            Ok(changes(base, edit, group))
        } else if base.get(key).is_some_and(|v| same(v, edit)) {
            Ok(0)
        } else {
            Ok(group)
        }
    }
}

// A live edit starts with two complete, normalized public wheels. The
// lower bits name exactly the independent files to export. Only fields
// unrelated to installed assets, roles and setup can reuse an active bank.
const _: () = assert!(FILE_COUNT < u32::BITS as usize && RELOAD == 1 << 31);

fn file_slot(key: &str, pages: bool, menu: bool) -> ResultDoc<usize> {
    FILES
        .iter()
        .position(|f| {
            f.key == key
                && f.name.starts_with("pages/") == pages
                && f.name.starts_with("pages/menu_") == menu
        })
        .ok_or(Failure::Unknown)
}

fn slots(wheel: Value<'_>) -> ResultDoc<[Option<Value<'_>>; FILE_COUNT]> {
    let mut files = [None; FILE_COUNT];
    for (key, value) in wheel.members() {
        match key {
            "pages" => {
                for (page, child) in value.members() {
                    if page != "menus" {
                        files[file_slot(page, true, false)?] = Some(child);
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
                        let slot = file_slot(name, true, true)?;
                        if files[slot].replace(item).is_some() {
                            return Err(Failure::Shape);
                        }
                    }
                }
            }
            "scenes" | "display" => files[file_slot(key, false, false)?] = Some(value),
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

impl Writer<'_> {
    pub fn publication(&mut self, base: Value<'_>, edit: Value<'_>) -> ResultDoc<u32> {
        self.used = 0;
        self.whole(base)?;
        self.whole(edit)?;
        let mut mask = 0;
        let (old, next) = (slots(base)?, slots(edit)?);
        for (idx, (a, b)) in old.into_iter().zip(next).enumerate() {
            if !unchanged(a, b) {
                mask |= 1 << idx;
                if FILES[idx].name == "scenes.jsonc" {
                    mask |= RELOAD;
                }
            }
        }
        for key in ROOM {
            if !unchanged(base.get(key), edit.get(key)) {
                mask |= 1 << file_slot("room", false, false)?;
                if *key != "volume_ceiling_db" {
                    mask |= RELOAD;
                    break;
                }
            }
        }
        Ok(mask)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &[u8] =
        br#"{"version":4,"display":{},"pages":{"a":1,"b":2},"scenes":[0,1],"demo":{}}"#;
    fn attempt(part: Section, edit: &[u8], out: &mut [u8]) -> ResultDoc<(u32, usize)> {
        let (mut a, mut b) = ([0u8; 512], [0u8; 512]);
        let (mut sa, mut sb) = ([[0; 4]; 128], [[0; 4]; 128]);
        let base = read(BASE, false, &mut a, &mut sa).unwrap();
        let next = read(edit, true, &mut b, &mut sb).unwrap();
        let mut writer = Writer::new(out);
        match writer.replace(part, base, next) {
            Ok(mask) => Ok((mask, writer.written().len())),
            Err(e) => {
                if e == Failure::Capacity {
                    assert!(writer.written().is_empty());
                }
                Err(e)
            }
        }
    }
    fn plan(edit: &[u8]) -> ResultDoc<u32> {
        let (mut a, mut b) = ([0u8; 512], [0u8; 512]);
        let (mut sa, mut sb) = ([[0; 4]; 128], [[0; 4]; 128]);
        let old = read(br#"{"version":4,"display":{},"pages":{"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[]},"scenes":[]}"#,false,&mut a,&mut sa).unwrap();
        let new = read(edit, false, &mut b, &mut sb).unwrap();
        Writer::new(&mut [0; 512]).publication(old, new)
    }
    #[test]
    fn public_file_identity_and_reload_scope() {
        let slot = |name: &str| 1u32 << FILES.iter().position(|f| f.name == name).unwrap();
        let room = slot("room.jsonc");
        assert_eq!(plan(br#"{"pages":{"menus":[{"source":"shortcuts"}],"scenes":{},"shortcuts":[]},"scenes":[],"display":{},"version":4}"#),Ok(0));
        assert_eq!(plan(br#"{"version":4,"display":{},"pages":{"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[]},"scenes":[],"volume_ceiling_db":-39.5}"#),Ok(room));
        assert_eq!(plan(br#"{"version":4,"display":{},"pages":{"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[]},"scenes":[],"remotes":{}}"#),Ok(room | RELOAD));
        assert_eq!(plan(br#"{"version":4,"display":{},"pages":{"scenes":{"x":1},"menus":[{"source":"shortcuts","a":1}],"shortcuts":[]},"scenes":[]}"#),
          Ok(slot("pages/scenes.jsonc")|slot("pages/menu_shortcuts.jsonc")));
        assert_eq!(plan(br#"{"version":4,"display":{},"pages":{"scenes":{},"menus":[{"source":"shortcuts"}],"shortcuts":[0]},"scenes":[0]}"#),
          Ok(slot("pages/shortcuts.jsonc")|slot("scenes.jsonc")|RELOAD));
        assert_eq!(plan(br#"{"version":4,"display":{},"pages":{"menus":[{"source":"shortcuts"},{"source":"shortcuts"}]},"scenes":[]}"#),Err(Failure::Shape));
        assert_eq!(
            plan(br#"{"version":4,"display":{},"pages":{"other":{}},"scenes":[]}"#),
            Err(Failure::Unknown)
        );
        assert!(
            plan(br#"{"version":4,"display":{},"pages":{},"scenes":[],"volume_ceiling_db":-39.2}"#)
                .is_err()
        );
    }
    #[test]
    fn review_object_order_numbers_and_sequences() {
        let mut out = [0; 512];
        assert_eq!(
            attempt(
                Section::Wheel,
                br#"{"scenes":[0,1],"display":{},"version":4,"demo":{},"pages":{"b":2,"a":1.0}}"#,
                &mut out
            ),
            Ok((0, 0))
        );
        assert_eq!(
            attempt(
                Section::Wheel,
                br#"{"scenes":[1,0],"display":{},"version":4,"pages":{"b":2,"a":1}}"#,
                &mut out
            ),
            Ok((CHANGE_SCENES | CHANGE_ROOM, 0))
        );
        assert_eq!(
            attempt(Section::Pages, br#"{"b":2,/* test */"\u0061":1}"#, &mut out)
                .unwrap()
                .0,
            0
        );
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
            Ok((CHANGE_ROOM, expected.len()))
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
