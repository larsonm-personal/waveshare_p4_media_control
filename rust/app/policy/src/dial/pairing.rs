//! Only a reviewed row in the current results may ask for a connection.
//! The adapter retains the address, spelling and authenticated setup lease.

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Stage {
    #[default]
    Closed,
    Devices,
    Searching,
    Results,
    Review,
    Connecting,
    Saved,
    Failed,
}
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Effect {
    #[default]
    None,
    Cancel,
    Find,
    Connect,
    Form,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Open,
    Close,
    Back,
    Select(u32),
    Matches(u32),
    Saved,
    Failed,
}
#[derive(Default, Clone, Copy, Debug)]
pub struct Pairing {
    pub stage: Stage,
    pub device: u32,
    pub selected: u32,
    rows: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Approve,
    Device,
    Form,
    Ignore,
    Inspect,
}
const LOCAL: &[bool] = &[true, true, false, false];
fn picked(stage: Stage, listen: bool, row: usize, items: usize) -> (Pick, usize) {
    let (actions, block): (&[Pick], Option<usize>) = match (stage, listen) {
        (Stage::Closed, _) => (&[], None),
        (Stage::Devices, _) => (&[Pick::Device], Some(0)),
        (Stage::Searching, _) => (&[Pick::Ignore], None),
        (Stage::Results, _) => (&[Pick::Inspect, Pick::Form], Some(0)),
        (Stage::Review, _) => (&[Pick::Ignore, Pick::Approve], None),
        (Stage::Connecting, _) => (&[Pick::Ignore], None),
        (Stage::Saved, _) => (&[Pick::Ignore], None),
        (Stage::Failed, _) => (&[Pick::Ignore, Pick::Form], None),
    };
    puck_dial::menu::entry(actions, block, row, items).unwrap_or((Pick::Ignore, 0))
}

impl Pairing {
    pub fn handle(&mut self, event: Event) -> (Effect, bool) {
        let previous = self.stage;
        let effect = self.update(event);
        let redraw = self.stage != previous
            || event == Event::Open
            || (matches!(event, Event::Matches(_)) && previous == Stage::Results);
        (effect, redraw)
    }

    pub fn update(&mut self, event: Event) -> Effect {
        use Stage::*;
        match event {
            Event::Open => {
                *self = Self {
                    stage: Devices,
                    ..Self::default()
                };
            }
            Event::Close | Event::Back if self.stage != Closed => {
                let cancel = self.stage != Devices;
                self.stage = if cancel && event == Event::Back {
                    Devices
                } else {
                    Closed
                };
                self.selected = 0;
                self.rows = 0;
                if cancel {
                    return Effect::Cancel;
                }
            }
            Event::Select(row) => {
                let count = if self.stage == Results {
                    self.rows as usize
                } else {
                    LOCAL.len()
                };
                let (pick, index) = picked(self.stage, true, row as usize, count);
                match pick {
                    Pick::Device => {
                        self.device = index as u32;
                        if !LOCAL[index] {
                            return Effect::Form;
                        }
                        self.stage = Searching;
                        return Effect::Find;
                    }
                    Pick::Inspect => {
                        self.selected = index as u32;
                        self.stage = Review;
                    }
                    Pick::Approve => {
                        self.stage = Connecting;
                        return Effect::Connect;
                    }
                    Pick::Form => return Effect::Form,
                    Pick::Ignore => {}
                }
            }
            Event::Matches(count) if matches!(self.stage, Searching | Results | Review) => {
                self.selected = 0;
                self.rows = count;
                self.stage = Results;
            }
            Event::Saved if self.stage == Connecting => self.stage = Saved,
            Event::Failed if matches!(self.stage, Searching | Connecting) => self.stage = Failed,
            _ => {}
        }
        Effect::None
    }
}
