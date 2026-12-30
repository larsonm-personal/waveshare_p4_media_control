//! Public descriptions of a scene observation. A report is read-only.
//! In particular a visible match is not permission for the next write.
//! Only the controller's own read windows can establish that.
use super::{MAX_AGE, Power, Readings};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum SourceNote {
    #[default]
    Omit,
    Unknown,
    Matched,
    Different,
    App,
}

impl SourceNote {
    fn compare(expected: &str, observed: &str, app: bool) -> Self {
        if expected.is_empty() {
            Self::Omit
        } else if app {
            Self::App
        } else if observed.is_empty() {
            Self::Unknown
        } else if observed == expected {
            Self::Matched
        } else {
            Self::Different
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub input: SourceNote,
    pub port: SourceNote,
}

impl Readings<'_> {
    /// The previously confirmed selection has already been withdrawn by
    /// the lifecycle owner. Only the affected field is used for its notice.
    pub fn change_evidence(&self, app: bool) -> Evidence {
        fn kind(actual: &str, app: bool) -> SourceNote {
            if app {
                SourceNote::App
            } else if actual.is_empty() {
                SourceNote::Unknown
            } else {
                SourceNote::Different
            }
        }
        Evidence {
            input: kind(self.input, false),
            port: kind(self.tv_port, app),
        }
    }

    /// An old TV source can outlive a standby and wake. Report an app
    /// distinctly from an unknown port, but only on this power cycle.
    pub fn evidence(&self, app: bool, now: u64) -> Evidence {
        let receiver = self.receiver.value == Power::On && self.input_time.fresh(now, MAX_AGE);
        let tv = self.tv.value == Power::On
            && self.tv_time.stable >= self.tv.time.stable
            && self.tv_time.fresh(now, MAX_AGE);
        Evidence {
            input: SourceNote::compare(
                self.target_input,
                if receiver { self.input } else { "" },
                false,
            ),
            port: SourceNote::compare(
                self.target_port,
                if tv { self.tv_port } else { "" },
                tv && app,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Observed, Sample};

    #[test]
    fn report_omits_unrequested_sources_and_expires_without_exposing_names() {
        let time = Sample {
            started: Some(80),
            stable: 93,
        };
        let on = Observed {
            value: Power::On,
            time,
        };
        let mut seen = Readings {
            receiver: on,
            tv: on,
            input: "custom input",
            input_time: time,
            tv_port: "HDMI_2",
            tv_time: time,
            target_input: "custom input",
            target_port: "HDMI_1",
        };
        let expected = Evidence {
            input: SourceNote::Matched,
            port: SourceNote::Different,
        };
        assert_eq!(seen.evidence(false, 79 + MAX_AGE), expected);
        assert_eq!(
            seen.evidence(false, 80 + MAX_AGE),
            Evidence {
                input: SourceNote::Unknown,
                port: SourceNote::Unknown
            }
        );
        seen.tv_port = "";
        assert_eq!(seen.evidence(true, 100).port, SourceNote::App);
        assert_eq!(seen.evidence(false, 100).port, SourceNote::Unknown);
        seen.tv.time.stable = 94;
        assert_eq!(seen.evidence(true, 100).port, SourceNote::Unknown);
        seen.receiver.value = Power::Off;
        assert_eq!(seen.evidence(false, 100).input, SourceNote::Unknown);
        seen.target_input = "";
        seen.target_port = "";
        assert_eq!(seen.evidence(true, 100), Evidence::default());
        assert_eq!(
            seen.change_evidence(true),
            Evidence {
                input: SourceNote::Different,
                port: SourceNote::App
            }
        );
        assert_eq!(seen.change_evidence(false).port, SourceNote::Unknown);
    }
}
