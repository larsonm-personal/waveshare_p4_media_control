//! Ordered dial input between the contact/encoder library and equipment.
//! A pending turn is relative to a particular receiver generation, limit
//! and page. Its lifetime starts at the first detent, even across coalescing.
use crate::{
    level::{Input, Stop},
    routing::{self, Scope},
};
use confirmed_volume::{MAX_CHANGE, TIMEOUT_MS};
use puck_dial::{menu::Tab, model::Key};

pub mod browser;
pub mod equipment;
pub mod pairing;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pending {
    Empty,
    Level,
    Choice,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum Intent {
    #[default]
    None,
    Menu,
    Panel,
    Pair,
    Binding,
    Scene,
    HomeScene,
    Player,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Screen {
    pub page: Tab,
    pub overlay: bool,
    pub confirming: bool,
}

impl Screen {
    fn ring(self) -> bool {
        matches!(self.page, Tab::Home | Tab::Favorites) && !self.overlay && !self.confirming
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Context {
    pub screen: Screen,
    pub source: u64,
    pub limit: Option<i32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Deferred {
    input: Input,
    origin: Context,
    expires: u64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    choice: Option<Choice>,
    level: Option<Input>,
    waiting: Option<Deferred>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Scene(Key),
    Button(Key),
    Equipment { key: Key, scope: Scope },
}

fn combine(old: Option<Input>, input: Input) -> Option<Input> {
    match (old, input) {
        (Some(Input::WakeTurn { steps, at }), Input::Turn(b)) => {
            let steps = steps.saturating_add(b);
            (steps != 0).then_some(Input::WakeTurn { steps, at })
        }
        (Some(Input::Turn(a)), Input::Turn(b)) => {
            let steps = a.saturating_add(b);
            (steps != 0).then_some(Input::Turn(steps))
        }
        (_, Input::Turn(0)) => old,
        // Two taps cannot turn into a pair of toggles against one reading.
        _ => Some(input),
    }
}

impl Controls {
    pub fn pending(&self) -> Pending {
        if self.choice.is_some() {
            Pending::Choice
        } else if self.level.is_some() {
            Pending::Level
        } else {
            Pending::Empty
        }
    }

    pub fn deadline(&self) -> u64 {
        self.waiting.map_or(0, |d| d.expires)
    }

    pub fn cancel_level(&mut self) {
        self.waiting = None;
        self.level = None;
    }

    pub fn turn(&mut self, steps: i32) {
        if self.choice.is_none() {
            self.level = combine(self.level, Input::Turn(steps));
        }
    }

    pub fn wake_turn(&mut self, steps: i32, now: u64) {
        if self.choice.is_none() && steps != 0 {
            self.level = Some(Input::WakeTurn { steps, at: now });
        }
    }

    pub fn take_turn(&mut self) -> Option<i32> {
        let Some(Input::Turn(steps)) = self.level else {
            return None;
        };
        self.level = None;
        Some(steps)
    }

    pub fn press(
        &mut self,
        key: Key,
        screen: Screen,
        commands: u32,
        assigned: impl Fn(usize) -> bool,
    ) -> Intent {
        use Key::*;
        if screen.confirming {
            self.cancel_level();
            return Intent::Menu;
        }
        if key == PairEquipment || screen.page == Tab::Pairing {
            self.cancel_level();
            return Intent::Pair;
        }
        if matches!(screen.page, Tab::Choices | Tab::Shortcuts)
            || key.equipment_slot().is_some()
            || matches!(key, Shortcuts | IrTop | IrRight | IrBottom | IrLeft)
        {
            self.cancel_level();
            if self.choice.is_none() && key != None {
                self.choice = Some(Choice::Button(key));
            }
            return Intent::Binding;
        }
        if let Some(enabled) = key
            .panel_key(assigned)
            .or_else(|| (screen.overlay && key == PageBack).then_some(true))
        {
            self.cancel_level();
            return if enabled { Intent::Panel } else { Intent::None };
        }
        if self.choice.is_some() {
            return Intent::None;
        }
        match key {
            Off | RetryOff | CancelScene | Scene1 | Scene2 | Scene3 | Scene4 => {
                self.cancel_level();
                self.choice = Some(Choice::Scene(key));
                if matches!(key, Scene1 | Scene2 | Scene3 | Scene4) {
                    Intent::HomeScene
                } else {
                    Intent::Scene
                }
            }
            Mute | Quieter | Louder => {
                self.level = combine(
                    self.level,
                    match key {
                        Mute => Input::ToggleMute,
                        Louder => Input::Turn(1),
                        _ => Input::Turn(-1),
                    },
                );
                Intent::None
            }
            _ if key.player_bit() != 0 => {
                if commands & key.player_bit() != 0 && (screen.ring() || screen.page == Tab::Keypad)
                {
                    self.cancel_level();
                    Intent::Player
                } else {
                    Intent::None
                }
            }
            None => Intent::None,
            _ => {
                self.cancel_level();
                Intent::Menu
            }
        }
    }

    /// Consume a choice once. A returned equipment key and its binding
    /// come from the same displayed slot. No later lookup can change the
    /// scope from a missing favorite to a Home or scene action.
    pub fn take(&mut self, screen: Screen, visible: u32, overrides: u32) -> Option<Choice> {
        let choice = self.choice.take()?;
        let Choice::Button(key) = choice else {
            return Some(choice);
        };
        let Some(slot) = key.equipment_slot() else {
            return Some(choice);
        };
        let scope = routing::binding(
            slot as u32,
            if screen.ring() { visible } else { 0 },
            screen.page == Tab::Favorites,
            overrides,
        );
        (scope != Scope::Hidden).then_some(Choice::Equipment { key, scope })
    }

    /// Revalidate a selected player after the rest of the turn. This
    /// operation must never consume an input or request a second write.
    pub fn verify_player(key: Key, screen: Screen, commands: u32) -> Intent {
        let allowed = !screen.overlay
            && !screen.confirming
            && crate::routing::player_key(
                key.player_bit(),
                commands,
                screen.ring() || screen.page == Tab::Keypad,
            );
        if allowed {
            Intent::Player
        } else {
            Intent::None
        }
    }

    pub fn level(
        &mut self,
        ctx: Context,
        now: u64,
        busy: bool,
        occupied: bool,
        handset: bool,
    ) -> Result<Option<Input>, Stop> {
        let incoming = self.level.take();
        let old = self.waiting.take();
        if let Some(d) = old {
            if now >= d.expires {
                return Err(Stop::Expired);
            }
            if d.origin != ctx || !ctx.screen.ring() {
                return Err(Stop::Source);
            }
        }
        let input = match incoming {
            Some(value) => combine(old.map(|d| d.input), value),
            Option::None => old.map(|d| d.input),
        };
        let Some(input) = input else {
            return Ok(None);
        };
        if occupied {
            return Err(Stop::Busy);
        }
        if busy {
            // Only wheel movements can wait. Replaying a mute tap after
            // confirmation could invert the state the user just requested.
            // Handset keys also need their original contact and label.
            if !ctx.screen.ring() || handset || input == Input::ToggleMute {
                return Err(Stop::Busy);
            }
            self.waiting = Some(Deferred {
                input,
                origin: ctx,
                expires: old.map_or_else(|| now.saturating_add(TIMEOUT_MS), |d| d.expires),
            });
            return Ok(None);
        }
        Ok(Some(match input {
            Input::Turn(steps) => Input::Turn(steps.clamp(-MAX_CHANGE, MAX_CHANGE)),
            Input::WakeTurn { steps, at } => Input::WakeTurn {
                steps: steps.clamp(-MAX_CHANGE, MAX_CHANGE),
                at,
            },
            Input::ToggleMute => Input::ToggleMute,
        }))
    }
}
