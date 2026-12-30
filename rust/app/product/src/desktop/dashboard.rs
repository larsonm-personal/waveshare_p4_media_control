//! Host controls and side panel. The puck face itself is shared with the board.
use crate::{
    config::{Button, IrSource},
    room::Phase,
    sim::{Dial, Fault, TvLink, switch_reading},
};
use puck_policy::model::{Face, Scene, View};
#[derive(Clone, Default, Debug)]
pub struct DialIndicators {
    pub powered: bool,
    pub drop_next: bool,
    pub requests: u32,
}
#[derive(Clone, Default, Debug)]
pub struct SwitchPicker {
    pub multiple: bool,
    pub mode: String,
}
#[derive(Clone, Default, Debug)]
pub struct HidIndicators {
    pub lan: bool,
    pub requesting: bool,
    pub testing: bool,
    pub clicker_saved: bool,
    pub clicker_on: bool,
    pub held: bool,
    pub player_saved: bool,
    pub player_on: bool,
    pub peer: &'static str,
    pub comparison: &'static str,
}
#[derive(Clone, Debug)]
pub struct DemoTv {
    pub online: bool,
    pub awake: bool,
    pub opened: bool,
    pub playing: bool,
    pub other_input: bool,
    pub receiver_online: bool,
    pub focus: i32,
    pub clip: i32,
}
impl Default for DemoTv {
    fn default() -> Self {
        Self {
            online: true,
            awake: true,
            opened: false,
            playing: false,
            other_input: false,
            receiver_online: true,
            focus: 0,
            clip: 1,
        }
    }
}
pub type PanelRow = (String, String);
pub fn row(label: &str, value: impl Into<String>) -> PanelRow {
    (label.into(), value.into())
}
#[derive(Default, Debug, Clone)]
pub struct Dashboard {
    pub tv_screen: Option<DemoTv>,
    pub shield_revision: Option<u32>,
    pub hid_demo: Option<HidIndicators>,
    pub dial_demo: Option<DialIndicators>,
    pub switch_picker: Option<SwitchPicker>,
    pub face: Face,
    pub rows: [PanelRow; 4],
    pub extra_rows: [PanelRow; 4],
    pub status: String,
    pub note: String,
    pub audio: String,
    pub hint: String,
    pub plug_test: String,
    pub fault: bool,
    pub retry: bool,
    pub connected: bool,
    pub can_arm: bool,
    pub step_demo: bool,
}
impl Dial {
    pub fn snapshot(&self, now: u64) -> Dashboard {
        let face = &self.face;
        let dev = &self.devices;
        let cfg = &self.cfg;
        let states = (0..cfg.switches().len())
            .map(|i| switch_reading(&self.run, i, now))
            .collect::<Vec<_>>()
            .join("  /  ");
        let mut d = Dashboard {
            face: face.clone(),
            rows: [
                row("Denon", &self.home.input),
                row("LG webOS", self.home.tv),
                row("Playback", self.home.playback),
                row("Switches", if states.is_empty() { "None" } else { &states }),
            ],
            status: self.home.status.clone(),
            note: self.home.note.clone(),
            audio: self.home.audio.clone(),
            retry: self.run.host.status().phase == Phase::Failed,
            plug_test: dev.test_label(cfg),
            fault: dev.fault != Fault::Normal,
            ..Default::default()
        };
        if d.note.is_empty() {
            d.note = if !face.controls.playback {
                "Choose a scene on the dial".into()
            } else if face.active == Scene::Phone {
                format!("Up next   {}", dev.player.next_title())
            } else {
                format!("{}   /   Chapter {}", face.source, dev.player.chapter())
            };
        }
        if dev.link != TvLink::Independent {
            d.rows[1].1 += "  /  Linked";
            d.hint = format!("Simulated HDMI-CEC. {}", dev.link.description());
        }
        if let Some(slot) = self.ir.selected.filter(|_| {
            self.ir.active(now)
                && face.view == self.ir.origin
                && face.notice.starts_with("IR preview  /  ")
        }) {
            let b = if face.view == View::Favorites {
                cfg.pages.favorites.get(&slot)
            } else {
                Some(
                    cfg.pages
                        .button(slot, face.home_scene.as_deref().unwrap_or("")),
                )
            };
            if let Some(Button::Ir { source, .. }) = b {
                match source {
                    IrSource::Catalog {
                        revision,
                        profile,
                        button,
                    } => {
                        d.note.clone_from(button);
                        d.hint = format!(
                            "{profile}  /  OpenInfrared {}  /  No signal sent",
                            revision.get(..8).unwrap_or(revision)
                        );
                    }
                    IrSource::Signal {
                        carrier_hz,
                        timings_us,
                    } => {
                        d.note = format!("{carrier_hz} Hz  /  {} timings", timings_us.len());
                        d.hint = "Embedded IR frame   /   No signal sent".into();
                    }
                }
            }
        }
        if let Some(i) = self.selection {
            let n = cfg.switches().len();
            d.switch_picker = Some(SwitchPicker {
                multiple: n > 1,
                mode: if i == dev.slot {
                    dev.fault.name()
                } else {
                    "normal"
                }
                .into(),
            });
            d.rows = [
                row("Switch", format!("{} of {n}", i + 1)),
                row("Name", &cfg.switches()[i].label),
                row("Reading", switch_reading(&self.run, i, now)),
                row("Current test", if d.fault { &d.plug_test } else { "None" }),
            ];
        }
        d
    }
}
