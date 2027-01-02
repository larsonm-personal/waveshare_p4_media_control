//! Keep the live dial and the command checks on the same worker snapshots.
//! A freshness change can hide a source without modifying the worker's copy.
//! Only a dashboard request needs a public JSON document.
mod public;
mod routes;
use super::recovery::Health;
use super::{Endpoint, Sample, Snapshot, receiver::Displayed};
use Endpoint::{Assistant, Cast, Denon, Shield, Tv};
use player_clients::{android, cast, webos};
use puck_config::roles::Switch;
use puck_policy::{
    room::{Changes, Quality},
    scene::Power,
};
use puck_room::device::{CastMedia, DeviceKeys, Readings, ShieldReading, TvReading, cast_inactive};
pub use routes::{RouteLog, ScreenMark};
use std::sync::Arc;

#[derive(Default, PartialEq)]
enum Status<T> {
    #[default]
    Missing,
    Stale,
    Failed(&'static str),
    Ready(T),
}

impl<T> Status<T> {
    fn health(&self) -> Health {
        match self {
            Self::Missing => Health::Waiting,
            Self::Stale => Health::Stale,
            Self::Failed(_) => Health::Failed,
            Self::Ready(_) => Health::Reporting,
        }
    }

    fn current(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    fn source_changed(&self, next: &Self, same: impl FnOnce(&T, &T) -> bool) -> bool {
        match (self, next) {
            (Self::Ready(a), Self::Ready(b)) => !same(a, b),
            (Self::Failed(a), Self::Failed(b)) => a != b,
            (Self::Missing, Self::Missing) | (Self::Stale, Self::Stale) => false,
            _ => true,
        }
    }
}

fn visible<'a, T>(
    sample: Option<&'a Sample>,
    live: bool,
    select: impl FnOnce(&'a Snapshot) -> Option<T>,
) -> Status<T> {
    let Some(sample) = sample else {
        return Status::Missing;
    };
    if !live {
        return Status::Stale;
    }
    match &sample.snapshot {
        Snapshot::Failed(error) => Status::Failed(error),
        data => select(data).map_or(Status::Missing, Status::Ready),
    }
}

#[derive(Default, PartialEq)]
struct Outlets {
    degraded: bool,
    notice: Option<&'static str>,
    paused: bool,
    lighting: Option<Arc<[String]>>,
    switches: Vec<(String, Power)>,
}

#[derive(Default)]
pub struct DeviceReports {
    receiver: Displayed,
    tv: Status<Arc<webos::Reading>>,
    shield: Status<Arc<android::Reading>>,
    cast: Status<Arc<cast::Reading>>,
    assistant: Status<Outlets>,
    initialized: bool,
    changed: [bool; Endpoint::ALL.len()],
    pub keys: DeviceKeys<'static>,
}

pub fn availability(q: &Quality) -> [(Endpoint, bool); 5] {
    [
        (Denon, q.receiver),
        (Tv, q.tv),
        (Shield, q.shield),
        (Assistant, q.assistant),
        (Cast, q.cast),
    ]
}

impl DeviceReports {
    /// The existing projection already distinguishes a failed fresh
    /// sample from an expired one. Never copy a failure message to history.
    pub fn recovery_state(&self, id: Endpoint) -> (Health, bool) {
        let state = match id {
            Denon => match self.receiver {
                Displayed::Missing => Health::Waiting,
                Displayed::Stale => Health::Stale,
                Displayed::Unavailable => Health::Failed,
                Displayed::Current { .. } => Health::Reporting,
            },
            Tv => self.tv.health(),
            Shield => self.shield.health(),
            Cast => self.cast.health(),
            Assistant => match self.assistant.current() {
                Some(a) if a.degraded => Health::Degraded,
                _ => self.assistant.health(),
            },
            Endpoint::Discovery => Health::Waiting,
        };
        (state, self.changed[id as usize])
    }

    /// A Cast position step is the only visible update that may keep
    /// pending controls. A simultaneous key or source change takes priority.
    pub fn update<'a>(
        &mut self,
        quality: &Quality,
        roles: &[Switch],
        sample: impl Fn(Endpoint) -> Option<&'a Sample>,
    ) -> Changes {
        let current = |id| sample(id).filter(|s| s.sampled != 0);
        let mut changes = Changes {
            keys: !self.initialized,
            ..Changes::default()
        };
        self.initialized = true;
        self.changed.fill(false);
        let receiver = self
            .receiver
            .next(current(Denon), quality.receiver, quality.signal);
        self.update_receiver(receiver, &mut changes);
        let tv = visible(current(Tv), quality.tv, |s| match s {
            Snapshot::Tv(r) => Some(r.clone()),
            _ => None,
        });
        self.update_tv(tv, &mut changes);
        let shield = visible(current(Shield), quality.shield, |s| match s {
            Snapshot::Shield(r) => Some(r.clone()),
            _ => None,
        });
        self.update_shield(shield, &mut changes);
        self.update_assistant(current(Assistant), quality, roles, &mut changes);
        let cast = visible(current(Cast), quality.cast, |s| match s {
            Snapshot::Cast(r) => Some(r.clone()),
            _ => None,
        });
        if self.cast != cast {
            changes.clock_only =
                !changes.values && !changes.keys && position_only(&self.cast, &cast);
            changes.values = true;
            self.cast = cast;
        }
        changes
    }

    fn update_receiver(&mut self, next: Displayed, changes: &mut Changes) {
        const BUTTONS: &[&str] = &[
            "input",
            "volume_up",
            "volume_down",
            "mute",
            "compression",
            "menu",
        ];
        if self.receiver == next {
            return;
        }
        if next.on() != self.receiver.on() {
            self.keys.receiver.clear();
            if next.on() {
                self.keys.receiver.extend_from_slice(BUTTONS);
            }
            changes.keys = true;
        }
        self.changed[Denon as usize] =
            self.receiver
                .reading()
                .zip(next.reading())
                .is_some_and(|(a, b)| {
                    let (a, b) = (&a.zone, &b.zone);
                    a.power != b.power
                        || (!a.input.is_empty() && !b.input.is_empty() && a.input != b.input)
                        || a.db.zip(b.db).is_some_and(|(x, y)| x != y)
                        || a.muted.zip(b.muted).is_some_and(|(x, y)| x != y)
                });
        changes.source |= self.receiver.source_changed(&next);
        changes.values = true;
        self.receiver = next;
    }

    fn update_tv(&mut self, next: Status<Arc<webos::Reading>>, changes: &mut Changes) {
        if self.tv == next {
            return;
        }
        let old = self.tv.current();
        let new = next.current();
        // A renamed, unselected port changes the editor's input table,
        // but the available buttons and the live dashboard stay the same.
        if !self
            .keys
            .tv_inputs
            .iter()
            .eq(new.into_iter().flat_map(|r| r.inputs.keys()))
        {
            self.keys.tv_inputs.clear();
            if let Some(r) = new {
                self.keys.tv_inputs.extend(r.inputs.keys().cloned());
            }
            changes.keys = true;
        }
        if old.is_some_and(|r| r.buttons) != new.is_some_and(|r| r.buttons) {
            self.keys.tv.clear();
            if let Some(r) = new {
                self.keys.tv.extend(r.keys());
            }
            changes.keys = true;
        }
        let source = self.tv.source_changed(&next, |a, b| {
            a.on == b.on
                && (a.on != Some(true)
                    || (a.app == b.app
                        && a.input == b.input
                        && a.input_unresolved == b.input_unresolved))
        });
        changes.source |= source;
        changes.values |= source
            || old.zip(new).is_some_and(|(a, b)| {
                a.model != b.model
                    || a.power != b.power
                    || (a.on == Some(true)
                        && (a.sound != b.sound || a.inputs.get(&a.input) != b.inputs.get(&b.input)))
            });
        self.changed[Tv as usize] = old.zip(new).is_some_and(|(a, b)| {
            a.on.zip(b.on).is_some_and(|(x, y)| x != y)
                || (a.on == Some(true)
                    && b.on == Some(true)
                    && !a.input.is_empty()
                    && !b.input.is_empty()
                    && a.input != b.input)
        });
        self.tv = next;
    }

    fn update_shield(&mut self, next: Status<Arc<android::Reading>>, changes: &mut Changes) {
        if self.shield == next {
            return;
        }
        let new = next.current();
        if !self
            .keys
            .shield
            .iter()
            .copied()
            .eq(new.into_iter().flat_map(|r| r.keys()))
        {
            self.keys.shield.clear();
            if let Some(r) = new {
                self.keys.shield.extend(r.keys());
            }
            changes.keys = true;
        }
        changes.shield = self.shield.source_changed(&next, |a, b| {
            a.revision == b.revision && a.app == b.app && a.on == b.on
        });
        changes.values |= changes.shield
            || self
                .shield
                .current()
                .zip(new)
                .is_some_and(|(a, b)| a.model != b.model);
        self.changed[Shield as usize] = self.shield.current().zip(new).is_some_and(|(a, b)| {
            a.on.zip(b.on).is_some_and(|(x, y)| x != y)
                || (!a.app.is_empty() && !b.app.is_empty() && a.app != b.app)
        });
        self.shield = next;
    }

    fn update_assistant(
        &mut self,
        sample: Option<&Sample>,
        quality: &Quality,
        roles: &[Switch],
        changes: &mut Changes,
    ) {
        // A parked account has no running timer. Its reason must remain
        // visible after the last usable switch reading expires.
        let failed = matches!(sample.map(|s| &s.snapshot), Some(Snapshot::Failed(_)));
        let next = visible(sample, quality.assistant || failed, |s| match s {
            Snapshot::Assistant(r) => Some(r),
            _ => None,
        });
        let view = match next {
            Status::Missing => Status::Missing,
            Status::Stale => Status::Stale,
            Status::Failed(why) => Status::Failed(why),
            Status::Ready(r) => {
                let visible = || {
                    r.switches.iter().filter_map(|o| {
                        let i = o.slot as usize;
                        let role = roles.get(i)?;
                        let stale = quality
                            .unavailable
                            .get(i / 64)
                            .is_none_or(|w| w & (1 << (i % 64)) != 0);
                        Some((&role.id, if stale { Power::Unknown } else { o.power }))
                    })
                };
                if let Some(current) = self.assistant.current()
                    && current.notice == r.notice
                    && current.paused == r.paused
                    && current.lighting == r.lighting
                    && current
                        .switches
                        .iter()
                        .map(|(id, p)| (id, *p))
                        .eq(visible())
                {
                    return;
                }
                let switches: Vec<_> = visible().map(|(id, p)| (id.clone(), p)).collect();
                let degraded = r.paused
                    || r.notice.is_some()
                    || switches.iter().any(|(_, power)| *power == Power::Unknown);
                Status::Ready(Outlets {
                    degraded,
                    notice: r.notice,
                    paused: r.paused,
                    lighting: r.lighting.clone(),
                    switches,
                })
            }
        };
        if self.assistant != view {
            self.changed[Assistant as usize] = self
                .assistant
                .current()
                .zip(view.current())
                .is_some_and(|(a, b)| {
                    a.switches
                        .iter()
                        .zip(&b.switches)
                        .any(|((left, x), (right, y))| {
                            left == right && *x != Power::Unknown && *y != Power::Unknown && x != y
                        })
                });
            self.assistant = view;
            changes.values = true;
        }
    }

    pub fn shield_keyboard(&self) -> Option<&android::Reading> {
        self.shield
            .current()
            .filter(|r| r.typing())
            .map(|r| r.as_ref())
    }

    pub fn shield_revision(&self) -> Option<u32> {
        self.shield.current().map(|r| r.revision)
    }

    pub fn clear_cast(&mut self) {
        self.cast = Status::Missing;
    }

    pub fn for_dial(&self) -> Readings<'_> {
        let tv = self
            .tv
            .current()
            .map_or_else(TvReading::default, |r| TvReading {
                on: r.on,
                input: &r.input,
                foreground: !r.input_unresolved && !r.app.is_empty(),
            });
        let shield = self
            .shield
            .current()
            .map_or_else(ShieldReading::default, |r| ShieldReading {
                on: r.on,
                buttons: !self.keys.shield.is_empty(),
                app: &r.app,
            });
        let cast = self
            .cast
            .current()
            .filter(|r| !cast_inactive(r.active_input, r.hdmi_standby))
            .and_then(|r| r.playback.as_ref())
            .map(|p| CastMedia {
                state: p.state,
                codecs: &p.codecs,
                live: p.live,
                position: p.position_ms.map(u64::from),
                duration: p.duration_ms.map(u64::from),
            });
        let assistant = self.assistant.current().filter(|a| !a.paused);
        Readings {
            receiver: self.receiver.reading(),
            receiver_stale: matches!(self.receiver, Displayed::Stale),
            tv,
            shield,
            cast,
            ir_ready: assistant.is_some(),
            lighting: assistant
                .and_then(|a| a.lighting.as_deref())
                .unwrap_or_default(),
            ..Default::default()
        }
    }
}

fn cast_captions(reading: &cast::Reading) -> Option<cast::Captions> {
    if cast_inactive(reading.active_input, reading.hdmi_standby) {
        return None;
    }
    reading.playback.as_ref()?.captions
}

fn position_only(old: &Status<Arc<cast::Reading>>, new: &Status<Arc<cast::Reading>>) -> bool {
    let (Some(a), Some(b)) = (old.current(), new.current()) else {
        return false;
    };
    if a.active_input != b.active_input || a.hdmi_standby != b.hdmi_standby {
        return false;
    }
    let (Some(before), Some(after)) = (&a.playback, &b.playback) else {
        return false;
    };
    let cast::Playback {
        state,
        live,
        position_ms,
        duration_ms,
        codecs,
        captions,
    } = after;
    before.position_ms.is_some()
        && position_ms.is_some()
        && before.state == *state
        && before.live == *live
        && before.duration_ms == *duration_ms
        && before.codecs == *codecs
        && before.captions == *captions
}
