//! A short operator-initiated trace of changes the puck actually saw.
//! Never keep an entire device response, custom input names or media titles.
use super::*;
use crate::prelude::*;

const RECORD_MS: u64 = 120_000;
const RETAIN_MS: u64 = 300_000;
const BASELINE: usize = 4;
const CHANGES: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMark {
    Dark,
    Stable,
    CaptionsVisible,
    NoCaptionsVisible,
}

impl ScreenMark {
    pub fn parse(action: &str) -> Option<Self> {
        match action {
            "dark" => Some(Self::Dark),
            "stable" => Some(Self::Stable),
            "captions_visible" => Some(Self::CaptionsVisible),
            "no_captions_visible" => Some(Self::NoCaptionsVisible),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Stable => "stable",
            Self::CaptionsVisible => "captions_visible",
            Self::NoCaptionsVisible => "no_captions_visible",
        }
    }
}

#[derive(PartialEq, Eq)]
enum Observation {
    Issue(&'static str),
    Power(Option<bool>),
    Tv {
        input: String,
        input_unresolved: bool,
        app: String,
        sound: String,
    },
    Receiver(String),
    Shield(String),
    Cast {
        active: Option<bool>,
        standby: Option<bool>,
        captions: Option<cast::Captions>,
    },
    Screen(ScreenMark),
}

struct Entry {
    at_ms: u64,
    device: &'static str,
    value: Observation,
}

pub struct RouteLog {
    start: u64,
    entries: Vec<Entry>,
    last: [Option<usize>; BASELINE],
    limited: bool,
}

fn field(value: &str) -> String {
    // Omit long values rather than exporting a misleading partial name.
    if value.len() <= 96 {
        value.to_owned()
    } else {
        String::new()
    }
}

fn observe<T>(state: &Status<T>, ready: impl FnOnce(&T) -> Observation) -> Observation {
    match state {
        Status::Missing => Observation::Issue("Waiting"),
        Status::Stale => Observation::Issue("Expired"),
        Status::Failed(_) => Observation::Issue("Unavailable"),
        Status::Ready(reading) => ready(reading),
    }
}

impl DeviceReports {
    fn route(&self, casting: bool) -> [(&'static str, Observation); BASELINE] {
        use Observation::*;
        let tv = observe(&self.tv, |r| {
            if r.on == Some(true) {
                Tv {
                    input: field(&r.input),
                    input_unresolved: r.input_unresolved,
                    app: field(&r.app),
                    sound: field(&r.sound),
                }
            } else {
                Power(r.on)
            }
        });
        let receiver = match &self.receiver {
            Displayed::Missing => Issue("Waiting"),
            Displayed::Stale => Issue("Expired"),
            Displayed::Unavailable => Issue("Unavailable"),
            Displayed::Current { sample, .. } if self.receiver.on() => {
                Receiver(field(&sample.reading.zone.input))
            }
            Displayed::Current { .. } => Power(Some(false)),
        };
        let shield = observe(&self.shield, |r| {
            if r.on == Some(true) {
                Shield(field(&r.app))
            } else {
                Power(r.on)
            }
        });
        let cast = if casting {
            observe(&self.cast, |r| Cast {
                active: r.active_input,
                standby: r.hdmi_standby,
                captions: cast_captions(r),
            })
        } else {
            Issue("Not watching")
        };
        [
            ("tv", tv),
            ("denon", receiver),
            ("shield", shield),
            ("cast", cast),
        ]
    }
}

impl RouteLog {
    pub fn start(now: u64, reports: &DeviceReports, casting: bool) -> Option<Self> {
        reports.tv.current()?.on?;
        let mut log = Self {
            start: now,
            last: [None; BASELINE],
            entries: Vec::new(),
            limited: false,
        };
        log.observe(now, reports, casting);
        Some(log)
    }

    pub fn id(&self) -> u64 {
        self.start
    }

    pub fn expires(&self) -> u64 {
        self.start.saturating_add(RETAIN_MS)
    }

    fn recording(&self, now: u64) -> bool {
        !self.limited && now < self.start.saturating_add(RECORD_MS)
    }

    fn push(&mut self, now: u64, device: &'static str, value: Observation) {
        self.entries.push(Entry {
            at_ms: now.saturating_sub(self.start),
            device,
            value,
        });
        self.limited = self.entries.len() == BASELINE + CHANGES;
    }

    pub fn observe(&mut self, now: u64, reports: &DeviceReports, casting: bool) {
        if !self.recording(now) {
            return;
        }
        for (index, (name, value)) in reports.route(casting).into_iter().enumerate() {
            if self.last[index].is_some_and(|i| self.entries[i].value == value) {
                continue;
            }
            self.last[index] = Some(self.entries.len());
            self.push(now, name, value);
            if self.limited {
                break;
            }
        }
    }

    pub fn mark(&mut self, now: u64, mark: ScreenMark) -> bool {
        if !self.recording(now) {
            return false;
        }
        self.push(now, "screen", Observation::Screen(mark));
        true
    }

    // The phone can miss standby and the disconnect between polls. Read
    // only the recorded prefix and never look back past unknown TV power.
    fn first_tv_gap(&self) -> Option<Json> {
        let mut previous = None;
        for entry in &self.entries {
            if entry.device != "tv" {
                continue;
            }
            previous = match &entry.value {
                Observation::Tv { .. } => Some(true),
                Observation::Power(on) => *on,
                Observation::Issue(issue @ ("Expired" | "Unavailable")) => {
                    let mut gap = json!({"at_ms": entry.at_ms, "issue": issue});
                    if let Some(on) = previous {
                        gap.set("previous_on", on);
                    }
                    return Some(gap);
                }
                _ => None,
            };
        }
        None
    }

    pub fn status(&self, now: u64) -> Json {
        let until = self.start.saturating_add(RECORD_MS);
        let mut status = json!({
            "id": self.start, "recording": self.recording(now),
            "seconds": until.saturating_sub(now).div_ceil(1000),
            "changes": self.entries.len() - BASELINE, "limited": self.limited
        });
        if let Some(gap) = self.first_tv_gap() {
            status["tv_gap"] = gap;
        }
        status
    }

    pub fn export(&self, now: u64) -> Json {
        let mut report = self.status(now);
        let elapsed = if self.limited {
            self.entries.last().map_or(0, |row| row.at_ms)
        } else {
            now.saturating_sub(self.start).min(RECORD_MS)
        };
        report.set("elapsed_ms", elapsed);
        report["events"] = Json::Array(self.entries.iter().map(Entry::public).collect());
        report
    }
}

impl Entry {
    fn public(&self) -> Json {
        use Observation::*;
        let mut row = json!({"device":self.device, "at_ms":self.at_ms});
        let indicator = |row: &mut Json, key: &str, value: &str| {
            if !value.is_empty() {
                row.set(key, value);
            }
        };
        match &self.value {
            Issue(issue) => row.set("issue", *issue),
            Power(on) => row["on"] = json!(on),
            Tv {
                input,
                input_unresolved,
                app,
                sound,
            } => {
                row.set("on", true);
                if *input_unresolved {
                    row.set("input_unresolved", true);
                } else {
                    indicator(&mut row, "input_id", input);
                }
                indicator(&mut row, "app_id", app);
                indicator(&mut row, "sound_output", sound);
            }
            Receiver(input) => {
                row.set("on", true);
                indicator(&mut row, "input", input);
            }
            Shield(app) => {
                row.set("on", true);
                indicator(&mut row, "app_id", app);
            }
            Cast {
                active,
                standby,
                captions,
            } => {
                public::caption_counts(&mut row, *captions);
                row["active_input"] = json!(active);
                row["hdmi_standby"] = json!(standby);
            }
            Screen(mark) => row.set("observed", mark.name()),
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tv(on: bool) -> Status<Arc<webos::Reading>> {
        Status::Ready(Arc::new(webos::Reading {
            model: "private-model".into(),
            app: "app-id".into(),
            input: "HDMI_1".into(),
            sound: "arc".into(),
            on: Some(on),
            ..Default::default()
        }))
    }

    #[test]
    fn brief_standby_survives_a_gap_but_a_gap_never_implies_standby() {
        let mut p = DeviceReports::default();
        assert!(RouteLog::start(0, &p, false).is_none());
        p.tv = tv(true);
        let mut log = RouteLog::start(1000, &p, false).unwrap();
        for _ in 0..10 {
            log.observe(1100, &p, false);
        }
        p.tv = tv(false);
        log.observe(1120, &p, false);
        p.tv = Status::Failed("private-error");
        log.observe(1140, &p, false);
        p.tv = Status::Stale;
        log.observe(1170, &p, false);
        p.tv = tv(true);
        log.observe(1210, &p, false);
        let gap = json!({"at_ms":140,"issue":"Unavailable","previous_on":false});
        assert_eq!(log.status(1220)["tv_gap"], gap);
        let summary = log.export(1360);
        assert_eq!(summary["tv_gap"], gap);
        assert_eq!(summary["changes"], 4);
        let rows = &summary["events"];
        assert_eq!(rows[0]["input_id"], "HDMI_1");
        assert_eq!(rows[4], json!({"device":"tv","at_ms":120,"on":false}));
        assert_eq!(
            rows[5],
            json!({"device":"tv","at_ms":140,"issue":"Unavailable"})
        );
        assert_eq!(rows[6]["issue"], "Expired");
        assert_eq!(rows[7]["on"], true);
        assert!(!summary.to_string().contains("private"));
    }

    #[test]
    fn tv_gap_ignores_other_devices_and_never_reaches_across_unknown_power() {
        for unknown in [false, true] {
            let mut reports = DeviceReports {
                tv: tv(true),
                ..Default::default()
            };
            let mut log = RouteLog::start(200, &reports, false).unwrap();
            reports.shield = Status::Failed("private");
            log.mark(201, ScreenMark::Dark);
            log.observe(202, &reports, false);
            assert!(!log.status(203).contains("tv_gap"));
            if unknown {
                reports.tv = Status::Ready(Arc::new(webos::Reading::default()));
                log.observe(204, &reports, false);
            }
            reports.tv = Status::Stale;
            log.observe(205, &reports, false);
            reports.tv = tv(false);
            log.observe(206, &reports, false);
            reports.tv = Status::Failed("private");
            log.observe(207, &reports, false);
            let gap = &log.export(208)["tv_gap"];
            assert_eq!(gap["issue"], "Expired");
            assert_eq!(gap["at_ms"], 5);
            if unknown {
                assert!(!gap.contains("previous_on"));
            } else {
                assert_eq!(gap["previous_on"], true);
            }
        }
    }

    #[test]
    fn caption_changes_stay_separate_from_screen_observations() {
        let reading = |selected, active| {
            Status::Ready(Arc::new(cast::Reading {
                active_input: Some(active),
                hdmi_standby: None,
                playback: Some(cast::Playback {
                    captions: Some(cast::Captions {
                        listed: 2,
                        selected,
                    }),
                    position_ms: None,
                    duration_ms: None,
                    state: "PLAYING",
                    live: false,
                    codecs: String::new(),
                }),
            }))
        };
        let mut reports = DeviceReports {
            tv: tv(true),
            cast: reading(None, true),
            ..Default::default()
        };
        let mut log = RouteLog::start(100, &reports, true).unwrap();
        for (at, count) in [(101, 0), (102, 1), (103, 1)] {
            reports.cast = reading(Some(count), true);
            log.observe(at, &reports, true);
        }
        assert!(log.mark(104, ScreenMark::parse("no_captions_visible").unwrap()));
        reports.cast = reading(Some(1), false);
        log.observe(105, &reports, true);
        assert!(log.mark(106, ScreenMark::parse("captions_visible").unwrap()));
        let rows = &log.export(110)["events"];
        assert_eq!(rows[3]["captions"], json!({"listed":2,"selected":null}));
        assert_eq!(rows[4]["captions"]["selected"], 0);
        assert_eq!(rows[5]["captions"]["selected"], 1);
        assert_eq!(rows[6]["observed"], "no_captions_visible");
        assert_eq!(rows[7]["active_input"], false);
        assert!(rows[7]["captions"].is_null());
        assert_eq!(rows[8]["observed"], "captions_visible");
    }

    #[test]
    fn cast_flags_are_independent_of_power_and_operator_marks() {
        let mut p = DeviceReports {
            tv: tv(true),
            ..Default::default()
        };
        let mut log = RouteLog::start(20, &p, false).unwrap();
        p.cast = Status::Ready(Arc::new(cast::Reading {
            active_input: Some(false),
            hdmi_standby: None,
            playback: None,
        }));
        log.observe(30, &p, true);
        assert!(log.mark(32, ScreenMark::Dark));
        p.cast = Status::Ready(Arc::new(cast::Reading {
            active_input: Some(true),
            hdmi_standby: Some(false),
            playback: None,
        }));
        log.observe(36, &p, true);
        log.observe(38, &p, false);
        let rows = &log.export(40)["events"];
        assert_eq!(rows[3]["issue"], "Not watching");
        assert_eq!(
            rows[4],
            json!({"device":"cast","at_ms":10,"active_input":false,"hdmi_standby":null})
        );
        assert_eq!(
            rows[5],
            json!({"device":"screen","at_ms":12,"observed":"dark"})
        );
        assert_eq!(rows[6]["hdmi_standby"], false);
        assert_eq!(rows[7]["issue"], "Not watching");
    }

    #[test]
    fn limits_freeze_the_prefix_and_are_explicit_in_the_export() {
        let p = DeviceReports {
            tv: tv(false),
            ..Default::default()
        };
        let mut log = RouteLog::start(50, &p, false).unwrap();
        assert_eq!(log.expires(), 300050);
        assert!(!log.mark(120050, ScreenMark::Stable));
        assert_eq!(log.status(120050)["recording"], false);
        assert_eq!(log.export(200000)["elapsed_ms"], 120000);
        let mut log = RouteLog::start(0, &p, false).unwrap();
        for i in 1..=CHANGES {
            assert!(log.mark(i as u64, ScreenMark::Dark));
        }
        assert!(!log.mark(55, ScreenMark::Stable));
        let interrupted = DeviceReports {
            tv: Status::Stale,
            ..Default::default()
        };
        log.observe(56, &interrupted, false);
        let result = log.export(80);
        assert!(!result.contains("tv_gap"));
        assert_eq!(result["limited"], true);
        assert_eq!(result["elapsed_ms"], 48);
        assert_eq!(
            result["events"].as_array().unwrap().len(),
            BASELINE + CHANGES
        );
    }
}
