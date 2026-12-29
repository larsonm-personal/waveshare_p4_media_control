//! Public wheel metadata and display policy. Metadata never grants
//! permission to use a device. Privileged settings are not wheel fields.
use super::{COLORS, Failure, Kind, ROOM, ResultDoc, Value, Writer};
const DISPLAY: &[&str] = &[
    "dark_after_seconds",
    "deep_sleep_after_minutes",
    "elapsed_time",
    "volume_ring",
    "show_audio",
    "show_video",
    "remote_min_button_px",
    "theme",
];

fn half_db(v: Value<'_>, low: f64) -> Option<i16> {
    let n = v.real()? * 2.0;
    if (low..=0.0).contains(&n) && n == (n as i16) as f64 {
        Some(n as i16)
    } else {
        None
    }
}

impl Writer<'_> {
    fn object(&mut self, v: Value<'_>, path: &str) -> ResultDoc {
        if v.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at {path}")));
        }
        Ok(())
    }
    fn bounded(&mut self, v: Value<'_>, key: &str, low: i64, high: i64) -> ResultDoc<i64> {
        v.get(key)
            .and_then(Value::integer)
            .filter(|x| (low..=high).contains(x))
            .ok_or_else(|| self.invalid(format_args!("Invalid config value for {key}")))
    }
    pub(super) fn theme(&mut self, obj: Value<'_>) -> ResultDoc {
        self.object(obj, "display.theme")?;
        for (k, v) in obj.members() {
            match k {
                "colors" => {
                    self.object(v, "display.theme.colors")?;
                    for (key, value) in v.members() {
                        if !COLORS.contains(&key) {
                            return Err(self.fail(
                                Failure::Unknown,
                                format_args!("Unknown color in display.theme.colors"),
                            ));
                        }
                        if !value.text().is_some_and(|s| {
                            s.len() == 7
                                && s.starts_with('#')
                                && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                        }) {
                            return Err(self.invalid(format_args!(
                                "Expected #RRGGBB at display.theme.colors.{key}"
                            )));
                        }
                    }
                }
                "fonts" => {
                    self.object(v, "display.theme.fonts")?;
                    for (key, value) in v.members() {
                        let px = value.integer();
                        let expected = match key {
                            "label" if !matches!(px, Some(16 | 18 | 20)) => "16, 18 or 20",
                            "scene" if !matches!(px, Some(18 | 20 | 22 | 24)) => "18, 20, 22 or 24",
                            "readout" if !matches!(px, Some(36 | 48)) => "36 or 48",
                            "label" | "scene" | "readout" => continue,
                            _ => {
                                return Err(self.fail(
                                    Failure::Unknown,
                                    format_args!("Unknown font role in display.theme.fonts"),
                                ));
                            }
                        };
                        return Err(self.invalid(format_args!(
                            "Expected {expected} at display.theme.fonts.{key}"
                        )));
                    }
                }
                "button_radius" | "progress_height" => {
                    let (lo, hi) = if k == "button_radius" {
                        (0, 27)
                    } else {
                        (2, 10)
                    };
                    if !v.integer().is_some_and(|x| (lo..=hi).contains(&x)) {
                        return Err(self.invalid(format_args!(
                            "Expected {lo} to {hi} pixels at display.theme.{k}"
                        )));
                    }
                }
                _ => {
                    return Err(self.fail(
                        Failure::Unknown,
                        format_args!("Unknown style in display.theme"),
                    ));
                }
            }
        }
        Ok(())
    }
    pub(super) fn display(&mut self, obj: Value<'_>, public: bool) -> ResultDoc {
        if public {
            self.fields(obj, DISPLAY)?;
        } else if obj.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at display.")));
        }
        if obj.get("player_buttons").is_some() || obj.get("scene_buttons").is_some() {
            return Err(self.invalid(format_args!("Use pages for button assignments.")));
        }
        for key in ["elapsed_time", "volume_ring", "show_audio", "show_video"] {
            if obj.get(key).is_some_and(|x| x.as_bool().is_none()) {
                return Err(self.invalid(format_args!("Expected true or false at display.{key}")));
            }
        }
        if obj.get("remote_min_button_px").is_some() {
            self.bounded(obj, "remote_min_button_px", 1, 466)?;
        }
        if let Some(theme) = obj.get("theme") {
            self.theme(theme)?;
        }
        if public {
            self.timers(obj)?;
        }
        Ok(())
    }
    pub(super) fn timers(&mut self, obj: Value<'_>) -> ResultDoc {
        if obj.count() != 0 {
            let dark = self.bounded(obj, "dark_after_seconds", 1, 3600)?;
            let sleep = self.bounded(obj, "deep_sleep_after_minutes", 1, 1440)?;
            if dark > sleep * 60 {
                return Err(self.invalid(format_args!("Deep sleep precedes screen timeout.")));
            }
        }
        Ok(())
    }
    fn volume(&mut self, obj: Value<'_>) -> ResultDoc {
        self.object(obj, "demo.volume")?;
        let (mut min, mut max) = (-160, 0);
        for (key, value) in obj.members() {
            let dest = match key {
                "min_db" => &mut min,
                "max_db" => &mut max,
                _ => {
                    return Err(self.fail(
                        Failure::Unknown,
                        format_args!("Unknown setting in demo.volume"),
                    ));
                }
            };
            if value.kind() != Kind::Number {
                return Err(self.invalid(format_args!("Expected a number at demo.volume.{key}")));
            }
            *dest = half_db(value, -160.).ok_or_else(|| {
                self.invalid(format_args!(
                    "Expected -80 to 0 in 0.5 dB steps at demo.volume.{key}"
                ))
            })?;
        }
        if min >= max {
            return Err(self.invalid(format_args!("demo.volume.min_db must be below max_db")));
        }
        Ok(())
    }
    pub(super) fn room(&mut self, obj: Value<'_>, combined: bool) -> ResultDoc {
        if !combined {
            self.fields(obj, ROOM)?;
        } else {
            self.object(obj, "wheel")?;
            if obj
                .members()
                .any(|(k, _)| !ROOM.contains(&k) && !matches!(k, "display" | "pages" | "scenes"))
            {
                return Err(self.fail(Failure::Unknown, format_args!("Unknown setting.")));
            }
        }
        self.limits(obj)?;
        if combined {
            let display = obj
                .get("display")
                .ok_or_else(|| self.invalid(format_args!("Missing display.")))?;
            self.display(display, true)?;
        }
        Ok(())
    }
    pub(super) fn version(&mut self, obj: Value<'_>) -> ResultDoc {
        if obj.get("version").and_then(Value::integer) != Some(4) {
            return Err(self.fail(Failure::Version, format_args!("Expected wheel version 4.")));
        }
        Ok(())
    }
    pub(super) fn limits(&mut self, obj: Value<'_>) -> ResultDoc {
        self.version(obj)?;
        if let Some(demo) = obj.get("demo") {
            self.fields(demo, &["initial_scene", "volume"])?;
            if let Some(volume) = demo.get("volume") {
                self.volume(volume)?;
            }
        }
        if let Some(worker) = obj.get("scene_worker") {
            self.fields(worker, &["max_attempts", "timeout_ms"])?;
            if worker.get("max_attempts").is_some() {
                self.bounded(worker, "max_attempts", 1, 20)?;
            }
            if worker.get("timeout_ms").is_some() {
                self.bounded(worker, "timeout_ms", 125, 60000)?;
            }
        }
        if let Some(value) = obj
            .get("volume_ceiling_db")
            .filter(|v| v.kind() != Kind::Null)
        {
            if value.kind() != Kind::Number {
                return Err(self.invalid(format_args!(
                    "Expected a number or null at volume_ceiling_db."
                )));
            }
            if half_db(value, -159.).is_none() {
                return Err(self.invalid(format_args!(
                    "Expected -79.5 to 0 in 0.5 dB steps at volume_ceiling_db."
                )));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Failure, Section, Writer, read};

    #[test]
    fn local_and_public_wheels_share_the_version_gate() {
        let mut output = [0; 128];
        let mut writer = Writer::new(&mut output);
        for part in [
            Section::Room,
            Section::Limits,
            Section::Wheel,
            Section::Switches,
        ] {
            for json in [
                "{}",
                r#"{"version":1}"#,
                r#"{"version":2}"#,
                r#"{"version":3}"#,
                r#"{"version":4.0}"#,
                r#"{"version":"4"}"#,
                r#"{"version":5}"#,
            ] {
                let mut decoded = [0; 32];
                let mut index = [[0; 4]; 8];
                let value = read(json.as_bytes(), false, &mut decoded, &mut index).unwrap();
                assert_eq!(writer.check(part, value), Err(Failure::Version));
            }
        }
    }
}
