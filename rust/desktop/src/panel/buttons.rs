use super::*;
use puck_sim::Fault;
#[derive(Clone, Copy, Default)]
pub(super) struct Button {
    pub tool: Option<Tool>,
    pub label: &'static str,
    pub enabled: bool,
    pub armed: bool,
}
fn button(tool: Tool, label: &'static str) -> Button {
    Button {
        tool: Some(tool),
        label,
        enabled: true,
        armed: false,
    }
}
impl Button {
    fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }
    fn armed(mut self, yes: bool) -> Self {
        self.armed = yes;
        self
    }
}
#[derive(Default)]
pub(super) struct Buttons(pub [Button; 8]);
impl Buttons {
    pub fn for_frame(d: &Dashboard) -> Self {
        use Tool::*;
        let mut b = [Button::default(); 8];
        let f = &d.face;
        if f.standalone_keypad {
            return Self::television(d);
        } else if f.read_only() {
            if d.retry && d.extra_rows[0].0.is_empty() {
                b[7] = button(Retry, "Retry reads");
            }
        } else if f.view == View::Step {
            b[0] = button(ArmStep, "Arm one step").enabled(d.can_arm);
            b[1] = button(CancelStep, "Cancel")
                .enabled(f.controls.volume)
                .armed(f.controls.volume);
        } else if let Some(h) = &d.hid_demo {
            return Self::bluetooth(h, f.view);
        } else if let Some(m) = &d.dial_demo {
            return Self::receiver(m, d.connected);
        } else if let Some(p) = &d.switch_picker {
            b = [
                button(PrevSwitch, "\u{f053}   Previous").enabled(p.multiple),
                button(NextSwitch, "Next   \u{f054}").enabled(p.multiple),
                button(SwitchFault(Fault::Normal), "Normal").armed(p.mode == Fault::Normal),
                button(SwitchFault(Fault::Slow), "Slow").armed(p.mode == Fault::Slow),
                button(SwitchFault(Fault::Offline), "Lost").armed(p.mode == Fault::Offline),
                button(SwitchFault(Fault::Stale), "Stale").armed(p.mode == Fault::Stale),
                button(SwitchFault(Fault::Stuck), "Stuck on").armed(p.mode == Fault::Stuck),
                button(ClosePicker, "Cancel"),
            ];
        } else {
            return Self::room(d);
        }
        Self(b)
    }

    fn television(d: &Dashboard) -> Self {
        use Tool::*;
        let mut b = [Button::default(); 8];
        if let Some(tv) = &d.tv_screen {
            b[4] = button(
                Input,
                if tv.other_input {
                    "Select Shield"
                } else {
                    "Select Blu-ray"
                },
            );
            b[5] = button(
                Loss,
                if tv.receiver_online {
                    "Drop AVR"
                } else {
                    "Restore AVR"
                },
            );
            b[6] = button(
                Standby,
                if tv.awake {
                    "Shield standby"
                } else {
                    "Wake Shield"
                },
            );
            b[7] = button(
                Link,
                if d.connected {
                    "Go offline"
                } else {
                    "Reconnect"
                },
            );
        }
        Self(b)
    }

    fn bluetooth(h: &HidIndicators, view: View) -> Self {
        use puck_sim::rehearsal::hid::Event::*;
        let control = |event, label| button(Tool::Hid(event), label);
        let mut b = [Button::default(); 8];
        if h.requesting {
            b[0] = control(PairRequest, "Choose puck");
            b[1] = control(BadCode, "Wrong code");
        } else if h.testing {
            b[0] = control(TestPlay, "Play / Pause");
            b[1] = control(TestNext, "Next");
            b[2] = control(TestPrevious, "Previous");
            b[3] = control(TestVolume, "Volume +");
        } else if view != View::Browser {
            b = [
                control(Bluetooth, "Bluetooth"),
                control(Lan, if h.lan { "Drop LAN" } else { "Restore LAN" }).armed(!h.lan),
                control(Phone, "Phone scene").enabled(h.lan),
                control(Shield, "Shield scene").enabled(h.lan),
                control(ClickerTap, "Clicker tap").enabled(h.clicker_on && !h.held),
                control(HoldKey, if h.held { "Release" } else { "Hold key" })
                    .enabled(h.clicker_on)
                    .armed(h.held),
                control(
                    ClickerLink,
                    if h.clicker_on {
                        "Drop clicker"
                    } else {
                        "Link clicker"
                    },
                )
                .enabled(h.clicker_saved),
                control(
                    PlayerLink,
                    if h.player_on {
                        "Drop player"
                    } else {
                        "Link player"
                    },
                )
                .enabled(h.player_saved),
            ];
        }
        Self(b)
    }

    fn receiver(m: &DialIndicators, connected: bool) -> Self {
        use Tool::*;
        Self([
            button(Input, "Input"),
            button(Sound, "Sound mode"),
            button(Compression, "Compression"),
            button(DynamicVolume, "Dynamic Vol"),
            button(Remote, "Remote -2 dB"),
            button(
                Loss,
                if m.drop_next {
                    "Cancel drop"
                } else {
                    "Drop reply"
                },
            )
            .armed(m.drop_next),
            button(Link, if connected { "Go offline" } else { "Reconnect" }),
            button(Standby, if m.powered { "Standby" } else { "Power on" }),
        ])
    }

    fn room(d: &Dashboard) -> Self {
        use Tool::*;
        let mut b = [Button::default(); 8];
        let f = &d.face;
        if f.scrolling() {
            b[0] = button(ScrollUp, "\u{f077}   Up").enabled(f.list.first > 0);
            b[1] = button(ScrollDown, "\u{f078}   Down").enabled(f.list.first < f.list.last());
        } else {
            b[0] = button(Quieter, "\u{f068}   0.5 dB").enabled(f.controls.volume);
            b[1] = button(Louder, "\u{f067}   0.5 dB").enabled(f.controls.volume);
        }
        b[2] = button(Motion, "Shake");
        b[3] = button(Power, "\u{f011}   Wake");
        b[4] = button(Dark, "Screen off");
        b[5] = button(Advance, "+4 hours");
        if !d.plug_test.is_empty() {
            b[6] = button(PlugTest, "Switch test").armed(d.fault);
        }
        b[7] = button(Retry, "Retry scene").enabled(d.retry && f.screen != Screen::Asleep);
        Self(b)
    }
}
pub(super) fn bounds(index: usize) -> Area {
    let i = index as i32;
    Area::rect(634 + 156 * (i % 2), 404 + 54 * (i / 2), 144, 42)
}
pub(super) fn at(buttons: &Buttons, p: Point) -> Option<(usize, Tool)> {
    for (i, b) in buttons.0.iter().enumerate() {
        let area = bounds(i);
        if b.enabled
            && let Some(tool) = b.tool
            && (area.x1..=area.x2).contains(&p.x)
            && (area.y1..=area.y2).contains(&p.y)
        {
            return Some((i, tool));
        }
    }
    None
}
