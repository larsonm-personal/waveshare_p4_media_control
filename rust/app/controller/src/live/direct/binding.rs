//! Turn a selected control and the latest equipment readings into a policy
//! target. Keep receiver source identity until that target is retired.
use super::EquipmentControl;
use avr_control::{Command, Compression};
use puck_config::Equipment;
use puck_policy::direct::{Observation, Sample, Target};
use puck_room::{
    ButtonLabel, ButtonState, Log, Power, ReceiverSource, Selected, on, valid_reading,
};

pub(super) enum Binding {
    Receiver {
        level: Compression,
        previous: Option<ReceiverSource>,
    },
    Outlet {
        role: String,
        slot: usize,
        on: bool,
    },
}

impl Binding {
    pub(super) fn label(&self) -> ButtonLabel<'_> {
        match self {
            Self::Receiver { level, .. } => ButtonLabel::Compression(*level),
            Self::Outlet {
                role, on: value, ..
            } => ButtonLabel::Outlet(role, on(*value)),
        }
    }

    pub(super) fn receiver(&self) -> bool {
        matches!(self, Self::Receiver { .. })
    }

    pub(super) fn target(&self) -> Target {
        match self {
            // The policy only needs to tell two compression choices apart.
            Self::Receiver { level, .. } => Target::Compression(*level as u32),
            Self::Outlet { slot, on, .. } => Target::Outlet {
                slot: *slot as u32,
                on: *on,
            },
        }
    }

    pub(super) fn stopped(&self, now: u64, log: &mut Log, why: &str) {
        let how = if self.receiver() {
            "cancelled"
        } else {
            "stopped"
        };
        log.line(now, format!("{} {how}. {why}", self.label()));
    }
}

pub(super) enum Candidate {
    None,
    Lighting(String),
    Button(Binding),
}

impl From<Option<Selected>> for Candidate {
    fn from(selected: Option<Selected>) -> Self {
        let Some(Selected { slot, action }) = selected else {
            return Self::None;
        };
        match action {
            Equipment::Choose => Self::None,
            Equipment::Lighting(scene) => Self::Lighting(scene),
            Equipment::Compression(level) => Self::Button(Binding::Receiver {
                level,
                previous: None,
            }),
            Equipment::Accessory { target, on } => Self::Button(Binding::Outlet {
                role: target,
                slot,
                on,
            }),
        }
    }
}

fn compared(matches: bool) -> Sample {
    if matches {
        Sample::Matches
    } else {
        Sample::Different
    }
}

impl EquipmentControl {
    pub(super) fn sample(
        &self,
        binding: &Binding,
        state: &ButtonState<'_>,
        now: u64,
    ) -> (Observation, &'static str) {
        match binding {
            Binding::Outlet {
                slot, on: desired, ..
            } => {
                let seen = state.seen.outlet(*slot);
                let sample = match seen.at(now) {
                    Power::Unknown => Sample::Missing,
                    actual => compared(actual == on(*desired)),
                };
                (
                    Observation {
                        source: self.assistant,
                        started: seen.time.started.unwrap_or(0),
                        sample,
                    },
                    "",
                )
            }
            Binding::Receiver { level, previous } => {
                let started = self.signal_at.unwrap_or(now);
                let mut why = "";
                let sample = match state.receiver {
                    None => Sample::Missing,
                    Some(r) if started > now || r.signal.is_none() || !valid_reading(r) => {
                        Sample::Missing
                    }
                    Some(r) if previous.as_ref().is_some_and(|source| !source.matches(r)) => {
                        Sample::Changed
                    }
                    Some(r) => {
                        if let Some(reason) = r.compression_block(Some(*level)) {
                            why = reason;
                            Sample::Blocked
                        } else {
                            r.matches(Command::Compression(*level))
                                .map_or(Sample::Missing, compared)
                        }
                    }
                };
                (
                    Observation {
                        source: self.generation,
                        started,
                        sample,
                    },
                    why,
                )
            }
        }
    }
}
