//! Player routing, handset capabilities and single-use dispatch permits.
mod players;
pub use players::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    IpOnly,
    IpFirst,
    IrOnly,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Api,
    Infrared,
    Disabled,
    NoApi,
    RequiresApi,
    Missing,
    NoApp,
    Busy,
}
#[derive(Clone, Copy, Default)]
pub struct Button {
    pub busy: bool,
    pub disabled: bool,
    pub explicit_ir: bool,
    pub api: bool,
    pub permits_ir: bool,
    pub assigned: bool,
    pub waiting_for_app: bool,
}

pub fn handset(mode: Mode, b: Button) -> Delivery {
    if b.busy {
        return Delivery::Busy;
    }
    if b.disabled {
        return Delivery::Disabled;
    }
    if mode != Mode::IrOnly && b.api && !b.explicit_ir {
        return Delivery::Api;
    }
    let missing = if mode == Mode::IpOnly {
        Delivery::NoApi
    } else if !b.permits_ir {
        Delivery::RequiresApi
    } else if !b.assigned {
        Delivery::Missing
    } else {
        return Delivery::Infrared;
    };
    if mode != Mode::IrOnly && !b.api && b.waiting_for_app {
        Delivery::NoApp
    } else {
        missing
    }
}

pub fn shortcut<T>(
    trigger: crate::shortcuts::Trigger,
    bindings: &[crate::shortcuts::Shortcut<T>],
    enabled: bool,
) -> Option<&T> {
    if !enabled {
        return None;
    }
    bindings
        .iter()
        .find(|s| s.trigger == trigger)
        .map(|s| &s.bind)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    Home,
    Favorite,
    Scene,
    #[default]
    Hidden,
}

pub fn binding(slot: u32, shown: u32, favorites: bool, overrides: u32) -> Scope {
    if slot >= 4 || shown & (1 << slot) == 0 {
        Scope::Hidden
    } else if favorites {
        Scope::Favorite
    } else if overrides & (1 << slot) != 0 {
        Scope::Scene
    } else {
        Scope::Home
    }
}

pub fn player_key(bit: u32, allowed: u32, ring: bool) -> bool {
    bit.is_power_of_two() && bit & allowed != 0 && (ring || bit & PLAYBACK != 0)
}

// Each lane has an independent completion slot. A press can wait for a
// receiver preflight, then cross the write boundary only once.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Pins {
    pub config: u32,
    pub owner: u32,
    pub receiver: u32,
    pub tv: u32,
    pub shield: u32,
    pub assistant: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Player,
    Handset,
    Remote,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Request,
    Dispatch,
    Sent,
    /// The worker observed the requested port in this complete TV sample.
    TvInputConfirmed(u32),
    Blocked,
    Uncertain,
    Cancel,
}
#[derive(Clone, Copy)]
pub struct Press {
    pub now: u64,
    pub operation: u64,
    pub pins: Pins,
    pub lane: Lane,
    pub event: Event,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Result {
    #[default]
    Ignored,
    Reserved,
    Allowed,
    Sent,
    Uncertain,
    Blocked,
    Busy,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Permit {
    pub operation: u64,
    pub deadline: u64,
    pub result: Result,
}
#[derive(Default)]
pub struct Presses {
    slots: [Option<(Permit, Pins)>; 3],
    next: u64,
}

impl Presses {
    /// An app change matters to a Shield player command only. An AVR
    /// or TV route change invalidates every pending player preflight.
    /// Never lose a receipt for an operation already handed to a driver.
    pub(crate) fn route_changed(&mut self, source: bool) {
        if let Some((permit, pins)) = &mut self.slots[0]
            && permit.result == Result::Reserved
            && (source || pins.shield != 0)
        {
            permit.deadline = 0;
        }
    }

    pub fn apply(&mut self, p: Press) -> Permit {
        let index = match p.lane {
            Lane::Player => 0,
            Lane::Handset => 1,
            Lane::Remote => 2,
        };
        let slot = &mut self.slots[index];
        if p.event == Event::Request {
            if slot.as_ref().is_some_and(|(existing, original)| {
                p.pins == *original && p.now < existing.deadline
            }) {
                return Permit {
                    result: Result::Busy,
                    ..Permit::default()
                };
            }
            self.next = self.next.wrapping_add(1).max(1);
            let permit = Permit {
                operation: self.next,
                deadline: p.now.saturating_add(2000),
                result: Result::Reserved,
            };
            *slot = Some((permit, p.pins));
            return permit;
        }
        let Some((mut permit, pins)) = *slot else {
            return Permit::default();
        };
        if permit.operation != p.operation {
            return Permit::default();
        }
        let same = p.pins == pins;
        let mut retire = true;
        permit.result = match (permit.result, p.event) {
            (Result::Reserved, Event::Dispatch) if same && p.now < permit.deadline => {
                retire = false;
                Result::Allowed
            }
            (Result::Reserved, Event::Dispatch) => Result::Blocked,
            // Switching ports advances the TV worker once. Accept just
            // that generation, with every other source still pinned.
            (Result::Allowed, Event::TvInputConfirmed(tv)) => {
                if tv == pins.tv.wrapping_add(1) && p.pins == (Pins { tv, ..pins }) {
                    Result::Sent
                } else {
                    Result::Uncertain
                }
            }
            (Result::Allowed, Event::Sent) if same => Result::Sent,
            (Result::Allowed, Event::Sent | Event::Uncertain) => Result::Uncertain,
            (_, Event::Blocked | Event::Cancel) => Result::Blocked,
            // A repeated dispatch cannot hide the original completion.
            _ => return Permit::default(),
        };
        *slot = if retire { None } else { Some((permit, pins)) };
        permit
    }
}

#[cfg(test)]
mod tests;
