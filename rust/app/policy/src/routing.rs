//! Public route identities, capabilities and single-use dispatch permits.
//! Names, sockets, entity assignments and credentials stay at the edge.

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Player {
    #[default]
    Off,
    Disc,
    Shield,
    Roku,
    Phone,
}

#[derive(Clone, Copy, Default)]
pub struct Entry {
    pub input: u32,
    pub port: u32,
    pub player: Player,
}

#[derive(Clone, Copy, Default)]
pub struct Reading {
    pub input: u32,
    pub port: u32,
    pub selected: Option<Entry>,
    pub changing: bool,
    pub tv_off: bool,
    pub app: bool,
    pub expired: bool,
    pub awake: bool,
    pub foreground: bool,
    pub disc: u32,
    pub roku: u32,
}

pub const ARROWS: u32 = (1 << 7) - 1;
pub const ALL: u32 = (1 << 12) - 1;
pub const PLAYBACK: u32 = ALL ^ ARROWS;

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Route {
    pub active: Player,
    pub unique: Option<usize>,
    pub check_tv: bool,
    pub mismatch: bool,
    pub commands: u32,
    pub cast: bool,
}

pub fn resolve(entries: impl Iterator<Item = Entry>, r: Reading) -> Route {
    let mut player = None;
    let mut first = None;
    let mut shared = false;
    let mut check = false;
    let mut port_match = false;
    for (index, entry) in entries.enumerate() {
        if entry.input == 0 || entry.input != r.input {
            continue;
        }
        if first.is_some() {
            shared = true;
        } else {
            first = Some(index);
        }
        player = Some(match player {
            None => entry.player,
            Some(prior) if prior == entry.player => prior,
            _ => Player::Off,
        });
        if entry.port != 0 {
            check = true;
            port_match |= entry.port == r.port;
        }
    }
    // Explicit port ownership takes precedence over another preset using
    // the same receiver input. An unspecified port requires no TV check.
    if let Some(chosen) = r.selected {
        let same = chosen.input == r.input;
        if chosen.port != 0 {
            check = true;
            port_match = (chosen.input == 0 || same) && chosen.port == r.port;
        } else if same {
            check = false;
        }
    }
    if check && !port_match {
        return Route {
            check_tv: true,
            mismatch: true,
            ..Route::default()
        };
    }
    let active = player.unwrap_or_default();
    let commands = if r.changing || r.tv_off {
        0
    } else {
        match active {
            Player::Shield if r.awake => ARROWS | if r.foreground { PLAYBACK } else { 0 },
            Player::Disc => r.disc,
            Player::Roku => r.roku,
            _ => 0,
        }
    };
    Route {
        active,
        check_tv: check,
        mismatch: false,
        unique: if shared { None } else { first },
        commands,
        cast: active == Player::Shield && commands & PLAYBACK != 0 && !r.app && !r.expired,
    }
}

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

pub fn shortcut(trigger: u16, bindings: &[u16], enabled: bool) -> Option<usize> {
    if !enabled {
        return None;
    }
    bindings.iter().position(|&key| key == trigger)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Home,
    Favorite,
    Scene,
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
