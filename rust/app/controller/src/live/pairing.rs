use super::PairChoice;
use puck_dial::model::{Face, Key, ListWindow, Row, View};
use puck_policy::dial::pairing::{Effect, Event, Pairing, Stage};

pub enum PairReport {
    Matches(Vec<Row>),
    Saved,
    Failed(String),
}
#[derive(Default)]
pub struct PairMenu {
    session: Pairing,
    selection: String,
}
const DEVICES: [(&str, &str, &str, &str, &str); 4] = [
    (
        "denon",
        "Denon receiver",
        "Check the receiver model",
        "Verify and save",
        "Checking receiver...",
    ),
    (
        "tv",
        "LG TV",
        "Approve on the TV",
        "Pair TV",
        "Approve on the TV",
    ),
    (
        "shield",
        "NVIDIA Shield",
        "Enter the TV code in Webmin",
        "",
        "",
    ),
    (
        "home_assistant",
        "Home Assistant",
        "Link devices in Webmin",
        "",
        "",
    ),
];
impl PairMenu {
    fn step(&mut self, f: &mut Face, event: Event, reply: Option<&PairReport>) -> Effect {
        let (effect, changed) = self.session.handle(event);
        if !changed {
            return effect;
        }
        let stage = self.session.stage;
        if stage == Stage::Closed {
            f.view = View::Settings;
            f.list = f.choices.previous;
            f.choices = Default::default();
            self.selection.clear();
            return effect;
        }
        let old = std::mem::take(&mut f.choices);
        let list = &mut f.choices;
        list.previous = if f.view == View::Pairing {
            old.previous
        } else {
            f.list
        };
        f.view = View::Pairing;
        f.list_revision = f.list_revision.wrapping_add(1);
        let (_, title, note, confirm, waiting) = DEVICES[self.session.device as usize];
        list.title = title.into();
        list.back = match stage {
            Stage::Devices => "Settings",
            Stage::Results | Stage::Saved | Stage::Failed => "Devices",
            _ => "Cancel",
        }
        .into();
        let form = || Row::new("Open device form", "Enter an address in Webmin", true);
        match stage {
            Stage::Devices => {
                list.title = "Pair equipment".into();
                self.selection.clear();
                for (id, title, note, _, _) in DEVICES {
                    list.rows.push(Row {
                        id: id.into(),
                        ..Row::new(title, note, true)
                    });
                }
            }
            Stage::Searching => list.rows.push(Row::new("Searching Wi-Fi...", "", true)),
            Stage::Results => {
                if let Some(PairReport::Matches(rows)) = reply {
                    list.rows.clone_from(rows);
                }
                if list.rows.is_empty() {
                    list.title = "No devices found".into();
                }
                list.rows.push(form());
            }
            Stage::Review => {
                let item = &old.rows[self.session.selected as usize];
                self.selection.clone_from(&item.id);
                list.rows.push(item.clone());
                list.rows.push(Row::new(confirm, note, true));
            }
            Stage::Connecting => list.rows.push(Row::new(waiting, "", true)),
            Stage::Saved => list.rows.push(Row::new("Connection saved", "", true)),
            Stage::Failed => {
                if let Some(PairReport::Failed(text)) = reply {
                    list.rows.push(Row::new(text, "", true));
                }
                list.rows.push(form());
            }
            Stage::Closed => unreachable!(),
        }
        f.list = ListWindow::new(list.rows.len());
        effect
    }
    pub fn open(&mut self, f: &mut Face) {
        self.step(f, Event::Open, None);
    }
    pub fn close(&mut self, f: &mut Face, out: &mut PairChoice) {
        if f.view == View::Pairing {
            self.press(f, Key::CloseMenu, out);
        }
    }
    pub fn press(&mut self, f: &mut Face, key: Key, out: &mut PairChoice) {
        let event = match key {
            Key::PairEquipment => Event::Open,
            Key::Back => Event::Back,
            Key::CloseMenu => Event::Close,
            _ => {
                if let Some(i) = f.selected_row(key) {
                    Event::Select(i as u32)
                } else {
                    return;
                }
            }
        };
        let effect = self.step(f, event, None);
        if effect != Effect::None {
            *out = PairChoice {
                effect,
                device: DEVICES[self.session.device as usize].0,
                id: if effect == Effect::Connect {
                    self.selection.clone()
                } else {
                    String::new()
                },
            };
        }
    }
    pub fn update(&mut self, f: &mut Face, reply: &PairReport) {
        if f.view != View::Pairing {
            return;
        }
        let e = match reply {
            PairReport::Matches(rows) => Event::Matches(rows.len() as u32),
            PairReport::Saved => Event::Saved,
            PairReport::Failed(_) => Event::Failed,
        };
        self.step(f, e, Some(reply));
    }
}
