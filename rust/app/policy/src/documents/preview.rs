//! Bounded preview schedule. A frame ID is scoped to one isolated draft.
//! The owner snapshots capabilities once and projects each job immediately.
use super::{
    Failure, JOB_FAVORITES, JOB_HANDSETS, JOB_HOME, JOB_KEYPAD, JOB_NETWORK, JOB_SCENES,
    JOB_SETTINGS, JOB_VIEWER, Kind, ResultDoc, Value, Writer, switches::id,
};

pub const JOB_BYTES: usize = 24;
// Base Home, four per-scene Homes, Favorites, Scenes, Keypad, ten
// four-row windows, Network and the two optional handset views.
pub const MAX_JOBS: usize = 21;

impl Writer<'_> {
    fn job(&mut self, kind: u32, source: u32, row: u32) -> ResultDoc {
        let slot = self.used / JOB_BYTES;
        if slot >= MAX_JOBS || self.buf.len() - self.used < JOB_BYTES {
            self.used = 0;
            return Err(Failure::Capacity);
        }
        self.buf[self.used..self.used + 8].copy_from_slice(&(slot as u64 + 1).to_ne_bytes());
        self.used += 8;
        for word in [slot as u32, kind, source, row] {
            self.buf[self.used..self.used + 4].copy_from_slice(&word.to_ne_bytes());
            self.used += 4;
        }
        Ok(())
    }
    pub fn preview(&mut self, doc: Value<'_>) -> ResultDoc {
        self.used = 0;
        self.fields(doc, &["homes", "settings", "handsets"])?;
        let Some(homes) = doc
            .get("homes")
            .filter(|v| v.kind() == Kind::Array && v.count() <= 4)
        else {
            return Err(self.invalid(format_args!("Invalid Home variants")));
        };
        let Some(rows) = doc
            .get("settings")
            .and_then(Value::integer)
            .filter(|n| (0..=13).contains(n))
        else {
            return Err(self.invalid(format_args!("Invalid Settings row count")));
        };
        let Some(handsets) = doc
            .get("handsets")
            .filter(|v| matches!(v.kind(), Kind::True | Kind::False))
        else {
            return Err(self.invalid(format_args!("Missing handset capability")));
        };
        self.job(JOB_HOME, 0, 0)?;
        for (i, home) in homes.elements().enumerate() {
            if !home.text().is_some_and(|s| id(s) && s != "off")
                || homes
                    .elements()
                    .take(i)
                    .any(|earlier| earlier.text() == home.text())
            {
                return Err(self.invalid(format_args!("Invalid Home variant at {i}")));
            }
            self.job(JOB_HOME, i as u32 + 1, 0)?;
        }
        for page in [JOB_FAVORITES, JOB_SCENES, JOB_KEYPAD] {
            self.job(page, 0, 0)?;
        }
        for row in 0..=(rows as u32).saturating_sub(4) {
            self.job(JOB_SETTINGS, 0, row)?;
        }
        self.job(JOB_NETWORK, 0, 0)?;
        if handsets.kind() == Kind::True {
            self.job(JOB_HANDSETS, 0, 0)?;
            self.job(JOB_VIEWER, 0, 0)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(text: &[u8], output: &mut [u8]) -> ResultDoc<usize> {
        let mut bytes = [0u8; 512];
        let mut slots = [[0; 4]; 256];
        let v = super::super::read(text, false, &mut bytes, &mut slots).unwrap();
        let mut w = Writer::new(output);
        let result = w.preview(v);
        if result == Err(Failure::Capacity) {
            assert!(w.written().is_empty())
        }
        result.map(|_| w.written().len() / JOB_BYTES)
    }
    #[test]
    fn last_window_and_private_capacity() {
        let max = br#"{"homes":["cd","tv","phone","disc"],"settings":13,"handsets":true}"#;
        let mut out = [0; MAX_JOBS * JOB_BYTES];
        assert_eq!(run(max, &mut out), Ok(MAX_JOBS));
        let words = |job: usize, index: usize| {
            let pos = job * JOB_BYTES + index * 4;
            u32::from_ne_bytes(out[pos..pos + 4].try_into().unwrap())
        };
        for i in 0..MAX_JOBS {
            assert_eq!(words(i, 2), i as u32);
            assert_eq!(
                u64::from_ne_bytes(out[i * JOB_BYTES..i * JOB_BYTES + 8].try_into().unwrap()),
                i as u64 + 1
            );
        }
        assert_eq!((words(4, 3), words(4, 4)), (JOB_HOME, 4));
        assert_eq!((words(17, 3), words(17, 5)), (JOB_SETTINGS, 9));
        assert_eq!(words(20, 3), JOB_VIEWER);
        assert_eq!(run(max, &mut out[1..]), Err(Failure::Capacity));
        assert_eq!(
            run(br#"{"homes":[],"settings":0,"handsets":false}"#, &mut out),
            Ok(6)
        );
        for bad in [
            br#"{"homes":["a","a"],"settings":3,"handsets":true}"#.as_slice(),
            br#"{"homes":["off"],"settings":3,"handsets":true}"#,
            br#"{"homes":[],"settings":14,"handsets":true}"#,
            br#"{"homes":[],"settings":0,"handsets":false,"password":"x"}"#,
        ] {
            assert!(run(bad, &mut out).is_err())
        }
    }
}
