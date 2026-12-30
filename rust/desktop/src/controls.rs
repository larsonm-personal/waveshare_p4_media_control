//! The round display emits keys and signed scroll rows. The buttons beside
//! it exercise simulator-only controls. A press has just one destination.
use puck_dial::{gestures::Motion, model::Key};
use puck_sim::{Fault, rehearsal::hid::Event};
use std::num::NonZeroI32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Quieter,
    Louder,
    ScrollUp,
    ScrollDown,
    Motion,
    Power,
    Dark,
    Advance,
    PlugTest,
    Retry,
    PrevSwitch,
    NextSwitch,
    SwitchFault(Fault),
    ClosePicker,
    Hid(Event),
    Input,
    Sound,
    Compression,
    DynamicVolume,
    Remote,
    Loss,
    Link,
    Standby,
    ArmStep,
    CancelStep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tap {
    #[default]
    None,
    Key(Key),
    Tool(Tool),
    Scroll(NonZeroI32),
}

impl Tap {
    /// A row drag has a direction and can cross multiple rows in one event.
    pub fn dial_key(self) -> Key {
        match self {
            Self::Key(key) => key,
            Self::Scroll(rows) if rows.get() > 0 => Key::ScrollUp,
            Self::Scroll(_) => Key::ScrollDown,
            Self::Tool(_) | Self::None => Key::None,
        }
    }
}

impl From<Motion> for Tap {
    fn from(motion: Motion) -> Self {
        if let Some(rows) = NonZeroI32::new(motion.rows) {
            Self::Scroll(rows)
        } else if motion.key != Key::None {
            Self::Key(motion.key)
        } else {
            Self::None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Home,
    Space,
    Letter(char),
}
impl Stroke {
    pub(crate) fn usage(self) -> Option<u32> {
        use Stroke::*;
        Some(match self {
            Up => 0x52,
            Down => 0x51,
            Left => 0x50,
            Right => 0x4f,
            Enter => 0x28,
            Escape => 0x29,
            Home => 0x4a,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drags_keep_their_direction_and_distance_without_sending_a_key() {
        assert_eq!(Tap::from(Motion::default()), Tap::None);
        let mut event = Motion {
            key: Key::Play,
            ..Motion::default()
        };
        assert_eq!(Tap::from(event), Tap::Key(Key::Play));
        event.rows = -4;
        assert_eq!(Tap::from(event), Tap::Scroll(NonZeroI32::new(-4).unwrap()));
        assert_eq!(Tap::from(event).dial_key(), Key::ScrollDown);
        event.rows = 1;
        assert_eq!(Tap::from(event).dial_key(), Key::ScrollUp);
        assert_eq!(Tap::Tool(Tool::ArmStep).dial_key(), Key::None);
    }
}
