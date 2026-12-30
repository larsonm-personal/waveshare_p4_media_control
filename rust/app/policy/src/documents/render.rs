use super::{
    FILES, Failure, Location, MAX_FILE, Publication, ROOM, ResultDoc, Value, Writer,
    replacement::slots,
};
use core::fmt::{self, Write};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Templates,
    Current,
    Verify,
}

fn input<'a>(index: usize, wheel: Value<'a>, part: Option<Value<'a>>) -> ResultDoc<Value<'a>> {
    if FILES[index].is_room() {
        Ok(wheel)
    } else {
        part.ok_or(Failure::Shape)
    }
}

impl Writer<'_> {
    fn body(
        &mut self,
        file: usize,
        value: Value<'_>,
        templates: bool,
        pretty: bool,
    ) -> fmt::Result {
        self.used = 0;
        let entry = &FILES[file];
        if templates {
            writeln!(self, "// Factory settings. Copy to {} to edit.", entry.name)?;
        } else {
            self.write_str(
                "// Current settings. Save, eject, then confirm changes on the puck.\n",
            )?;
        }
        self.write_str(entry.help)?;
        if entry.is_room() {
            value.write_object(self, pretty, |key| ROOM.contains(&key))?;
        } else {
            value.write_json(self, pretty)?;
        }
        self.write_char('\n')
    }

    /// Callers supply public values in key order. Keep the exact
    /// template headers and compact only an oversized page.
    pub fn render(&mut self, file: usize, value: Value<'_>, templates: bool) -> ResultDoc {
        let Some(entry) = FILES.get(file) else {
            return Err(self.fail(Failure::Unknown, format_args!("Unknown settings file.")));
        };
        if self.buf.len() < MAX_FILE {
            return Err(Failure::Capacity);
        }
        if self.body(file, value, templates, true).is_ok() && self.used <= MAX_FILE {
            return Ok(());
        }
        if entry.location != Location::Root
            && self.body(file, value, templates, false).is_ok()
            && self.used <= MAX_FILE
        {
            return Ok(());
        }
        Err(self.fail(Failure::Length, format_args!("Settings file too large.")))
    }

    fn text(&self) -> ResultDoc<String> {
        Ok(std::str::from_utf8(self.written())
            .map_err(|_| Failure::Shape)?
            .to_owned())
    }

    /// A full export validates every file and reuses one file of scratch.
    pub fn files(&mut self, wheel: Value<'_>, export: Export) -> ResultDoc<Vec<String>> {
        self.used = 0;
        self.whole(wheel)?;
        let parts = slots(wheel)?;
        let mut result = Vec::new();
        for (i, part) in parts.into_iter().enumerate() {
            let value = input(i, wheel, part)?;
            self.render(i, value, export == Export::Templates)?;
            if export != Export::Verify {
                result.push(self.text()?);
            }
        }
        self.used = 0;
        Ok(result)
    }

    /// An installed base has already passed a full export. Check that
    /// every slot still exists and only format the files the owner writes.
    pub fn updates(&mut self, plan: &Publication<'_>) -> ResultDoc<BTreeMap<&'static str, String>> {
        let mut writes = BTreeMap::new();
        for (i, part) in plan.parts.iter().copied().enumerate() {
            let value = input(i, plan.wheel, part)?;
            if plan.changed[i] {
                self.render(i, value, false)?;
                writes.insert(FILES[i].name, self.text()?);
            }
        }
        self.used = 0;
        Ok(writes)
    }
}
