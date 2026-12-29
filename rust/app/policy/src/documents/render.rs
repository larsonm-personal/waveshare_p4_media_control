use super::{FILES, Failure, MAX_FILE, ResultDoc, Value, Writer};
use core::fmt::{self, Write};

pub const FILE_COUNT: usize = FILES.len();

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
        value.write_json(self, pretty)?;
        self.write_char('\n')
    }

    /// Native callers supply public values in key order. Keep the exact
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
        if entry.name.starts_with("pages/")
            && self.body(file, value, templates, false).is_ok()
            && self.used <= MAX_FILE
        {
            return Ok(());
        }
        Err(self.fail(Failure::Length, format_args!("Settings file too large.")))
    }
}
