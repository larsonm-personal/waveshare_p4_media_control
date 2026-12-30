use super::*;
#[derive(Clone, Copy, Default)]
pub(super) struct Button {
    pub tool: Tool,
    pub label: &'static str,
    pub enabled: bool,
    pub armed: bool,
}
fn button(tool: Tool, label: &'static str) -> Button {
    Button {
        tool,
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
            if h.requesting {
                b[0] = button(PairRequest, "Choose puck");
                b[1] = button(BadCode, "Wrong code");
            } else if h.testing {
                b[0] = button(TestPlay, "Play / Pause");
                b[1] = button(TestNext, "Next");
                b[2] = button(TestPrevious, "Previous");
                b[3] = button(TestVolume, "Volume +");
            } else if f.view != View::Browser {
                b = [
                    button(Bluetooth, "Bluetooth"),
                    button(Lan, if h.lan { "Drop LAN" } else { "Restore LAN" }).armed(!h.lan),
                    button(Phone, "Phone scene").enabled(h.lan),
                    button(Shield, "Shield scene").enabled(h.lan),
                    button(ClickerTap, "Clicker tap").enabled(h.clicker_on && !h.held),
                    button(HoldKey, if h.held { "Release" } else { "Hold key" })
                        .enabled(h.clicker_on)
                        .armed(h.held),
                    button(
                        ClickerLink,
                        if h.clicker_on {
                            "Drop clicker"
                        } else {
                            "Link clicker"
                        },
                    )
                    .enabled(h.clicker_saved),
                    button(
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
        } else if let Some(m) = &d.dial_demo {
            b = [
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
                button(
                    Link,
                    if d.connected {
                        "Go offline"
                    } else {
                        "Reconnect"
                    },
                ),
                button(Standby, if m.powered { "Standby" } else { "Power on" }),
            ];
        } else if let Some(p) = &d.switch_picker {
            b = [
                button(PrevSwitch, "\u{f053}   Previous").enabled(p.multiple),
                button(NextSwitch, "Next   \u{f054}").enabled(p.multiple),
                button(Normal, "Normal").armed(p.mode == "normal"),
                button(Slow, "Slow").armed(p.mode == "slow"),
                button(Lost, "Lost").armed(p.mode == "lost"),
                button(Stale, "Stale").armed(p.mode == "stale"),
                button(Stuck, "Stuck on").armed(p.mode == "stuck"),
                button(ClosePicker, "Cancel"),
            ];
        } else {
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
        }
        Self(b)
    }
}
pub(super) fn bounds(index: usize) -> Area {
    let i = index as i32;
    Area::rect(634 + 156 * (i % 2), 404 + 54 * (i / 2), 144, 42)
}
pub(super) fn at(buttons: &Buttons, p: Point) -> Option<usize> {
    for (i, b) in buttons.0.iter().enumerate() {
        let area = bounds(i);
        if b.enabled
            && b.tool != Tool::None
            && (area.x1..=area.x2).contains(&p.x)
            && (area.y1..=area.y2).contains(&p.y)
        {
            return Some(i);
        }
    }
    None
}
