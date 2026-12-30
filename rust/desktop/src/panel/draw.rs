use super::*;
use puck_dial::model::At;
use puck_panel::picture::Font;
const WHITE: u32 = 0xf0f5f9;
const SOFT: u32 = 0x9baeba;
const MINT: u32 = 0x77f2ce;
const CORAL: u32 = 0xff937c;
fn hint(d: &Dashboard) -> &str {
    let f = &d.face;
    if d.switch_picker.is_some() {
        return "Choose a mode to replace the current switch test.";
    }
    if f.view == View::Step {
        return if f.controls.volume {
            "Turn down or tap the lower sector once. Turn up or Esc to cancel."
        } else if d.step_demo {
            "Offline rehearsal. No receiver is connected."
        } else {
            "Live Denon trial. Check the main-zone level on the receiver."
        };
    }
    if f.read_only() {
        return if d.hint.is_empty() {
            "Read-only session. Device controls are disabled."
        } else {
            &d.hint
        };
    }
    if d.dial_demo.is_some() {
        if f.screen == Screen::Dark {
            return "Try Remote -2 dB, then turn the dial. A tap only wakes the screen.";
        }
        if d.hint.is_empty() {
            return if f.controls.volume {
                "Turn the rim, tap +/- or press M to mute. All changes are simulated."
            } else {
                "Volume controls need a receiver reading."
            };
        }
    }
    match f.screen {
        Screen::Asleep => return "Deep sleep. Press Wake to resume.",
        Screen::Dark => return "Shake, click the screen or turn the dial to wake.",
        Screen::Awake => (),
    }
    match f.view {
        View::Browser if d.hid_demo.is_none() => {
            "Offline IR preview. Scroll or drag to browse. No signals are sent."
        }
        View::Switches => "Only Try draft runs a scene. All equipment is simulated.",
        View::Settings => match f.display_save {
            DisplaySave::Hidden => {
                "Scroll or drag vertically. Tap a row to change it for this session."
            }
            DisplaySave::Ready if f.list.first == f.list.last() => {
                "Tap Save display to keep these choices after restart."
            }
            DisplaySave::Ready => "Scroll down to save your display choices for next time.",
            DisplaySave::Saved => "The simulator will use these display settings next time.",
            DisplaySave::Failed => "Changes still work here. Check the local file and folder.",
        },
        _ if d.retry && d.fault => "Set the switch to normal, then click Retry scene.",
        _ if d.retry => "Click Retry scene to check the room again.",
        View::Scenes if f.can_turn_off => "Choose a scene or tap Home to return without switching.",
        View::Scenes => "Choose a scene to start.",
        View::Keypad if !f.standalone_keypad => {
            "Back and Home go to the player. Tap Done to return to the dial."
        }
        _ if !d.hint.is_empty() => &d.hint,
        _ if !d.audio.is_empty() => &d.audio,
        _ if f.controls.playback => "Tap the center to play or pause. Turn the rim for volume.",
        _ => "Select Scenes to choose a source.",
    }
}
fn title(d: &Dashboard) -> String {
    let f = &d.face;
    if f.standalone_keypad {
        return f.source.clone();
    }
    if d.hid_demo.is_some() {
        return "BLUETOOTH   /   SIMULATED".into();
    }
    if let Some(model) = &d.dial_demo {
        return format!("DENON SIM   /   {} SENT", model.requests);
    }
    if d.step_demo {
        return "DENON   /   OFFLINE TRIAL".into();
    }
    if f.view == View::Step {
        return "DENON   /   LIVE TRIAL".into();
    }
    if f.read_only() {
        return f.observer.clone();
    }
    match f.screen {
        Screen::Awake if d.fault => format!("SIM   /   {}", d.plug_test),
        Screen::Awake => "SIMULATOR".into(),
        Screen::Dark => "SIMULATOR   /   DARK".into(),
        Screen::Asleep => "SIMULATOR   /   ASLEEP".into(),
    }
}
fn circle(c: &mut Canvas<'_>, x: i32, y: i32, r: i32, color: u32, edge: Option<u32>) {
    c.rect(Area::rect(x - r, y - r, r * 2, r * 2), r, color, edge);
}
fn bezel(c: &mut Canvas<'_>, angle: i32, accent: u32) {
    circle(c, CX, CY + 8, RIM + 3, 0x070a0e, None);
    circle(c, CX, CY, RIM, 0x343c45, Some(0x7b848e));
    circle(c, CX, CY, RIM - 3, 0x171c23, Some(0x0d1218));
    for i in 0..120 {
        let start = (i * 3 + 270 + angle).rem_euclid(360);
        let major = i % 5 == 0;
        let color = if i == 0 {
            accent
        } else if major {
            0x7d8891
        } else {
            0x394450
        };
        c.arc(
            Point { x: CX, y: CY },
            261,
            if major { 17 } else { 10 },
            start,
            (start + 1) % 360,
            color,
        );
    }
    circle(c, CX, CY, 241, 0x040608, Some(0x59636e));
    circle(c, CX, CY, 235, 0, Some(0x1b262e));
}
fn label(c: &mut Canvas<'_>, y: i32, text: &str, font: u8, color: u32) {
    c.label(At(784, y, 300), text, Font::new(font, color).left());
}
fn row(c: &mut Canvas<'_>, y: i32, title: &str, value: &str) {
    c.label(At(696, y, 124), title, Font::new(14, SOFT).left());
    c.label(At(846, y, 176), value, Font::new(16, WHITE).right());
    c.rect(Area::rect(634, y + 21, 300, 1), 0, 0x2a333d, None);
}
fn rows(c: &mut Canvas<'_>, top: i32, values: &[PanelRow]) {
    for (i, (key, value)) in values.iter().enumerate() {
        row(c, top + 43 * i as i32, key, value);
    }
}
fn tv(c: &mut Canvas<'_>, tv: &DemoTv) {
    let apps = [
        ("Movies", 0x234054),
        ("Travel", 0x23483f),
        ("Sports", 0x473657),
        ("Nature", 0x57402e),
    ];
    c.rect(Area::rect(634, 126, 300, 175), 16, 0x090f15, None);
    if tv.other_input {
        c.label(At(784, 192, 266), "Blu-ray", Font::new(28, WHITE));
        c.label(
            At(784, 235, 266),
            "Receiver input   /   BD",
            Font::new(16, SOFT),
        );
    } else if !tv.awake {
        c.label(At(784, 214, 220), "\u{f011}   Standby", Font::new(18, SOFT));
    } else if tv.opened {
        let (app, color) = apps[tv.focus.clamp(0, 3) as usize];
        c.rect(Area::rect(642, 134, 284, 159), 12, color, None);
        c.label(At(784, 180, 234), app, Font::new(28, WHITE));
        let state = if tv.playing { '\u{f04b}' } else { '\u{f04c}' };
        c.label(
            At(784, 238, 220),
            &format!("{state}    Clip {}", tv.clip),
            Font::new(18, MINT),
        );
    } else {
        for (i, (app, color)) in apps.into_iter().enumerate() {
            let i = i as i32;
            let x = 644 + 143 * (i % 2);
            let y = 136 + 81 * (i / 2);
            let selected = tv.focus == i;
            c.rect(
                Area::rect(x, y, 137, 74),
                10,
                if selected { MINT } else { color },
                None,
            );
            c.label(
                At(x + 68, y + 37, 130),
                app,
                Font::new(18, if selected { 0x09261f } else { WHITE }),
            );
        }
    }
}
fn details(c: &mut Canvas<'_>, d: &Dashboard) {
    let linked = !d.extra_rows[0].0.is_empty();
    if d.face.standalone_keypad {
        if linked {
            rows(c, 422, &d.extra_rows[..2]);
        }
        if d.tv_screen.is_some() {
            return;
        }
        let y = if linked { 516 } else { 435 };
        row(c, y, "Navigate", "Arrow keys");
        row(c, y + 42, "OK  /  Back", "Enter  /  Esc");
        row(c, y + 84, "Play / Pause", "Space");
    } else if d.hid_demo.is_some() && d.face.view == View::Browser {
        row(c, 481, "Button input", "Clicker   \u{f054}   Puck");
        row(c, 524, "Media keys", "Puck   \u{f054}   Player");
        row(c, 567, "Phone audio", "Phone   \u{f054}   Denon");
    } else if d.face.view == View::Step {
        label(c, 493, "One decrease only", 18, WHITE);
        label(
            c,
            527,
            if d.step_demo {
                "Restart to try another step."
            } else {
                "The level must match the front panel."
            },
            14,
            SOFT,
        );
        label(c, 551, "No power, input or mute changes.", 14, SOFT);
    } else if d.face.read_only() {
        if linked {
            return rows(c, 427, &d.extra_rows);
        }
        label(c, 451, "Read-only session", 18, WHITE);
        label(c, 486, "The dial shows reported values.", 14, SOFT);
        label(c, 510, "Missing fields stay blank.", 14, SOFT);
        if d.retry {
            c.label(At(706, 587, 144), "Press R or click", Font::new(14, SOFT));
        } else {
            label(c, 598, "Run without flags to simulate.", 14, SOFT);
        }
    }
}
fn buttons(c: &mut Canvas<'_>, p: &Panel) {
    let picker = p.frame.switch_picker.is_some();
    for (i, b) in p.buttons.0.iter().enumerate() {
        if b.tool.is_none() {
            continue;
        }
        let hover = p.hover == Some(i) && b.enabled;
        let selected = if picker {
            b.armed
        } else {
            b.tool == Some(Tool::Retry) && b.enabled
        };
        let warn = !picker && b.armed;
        let edge = if warn {
            CORAL
        } else if selected || hover {
            MINT
        } else {
            0x344452
        };
        let fill = if hover { 0x364659 } else { 0x222e3a };
        let color = if warn {
            CORAL
        } else if !b.enabled {
            SOFT
        } else {
            WHITE
        };
        let area = buttons::bounds(i);
        c.rect(area, 9, fill, Some(edge));
        c.label(
            At(area.x1 + 72, area.y1 + 21, 132),
            b.label,
            Font::new(16, color),
        );
    }
}
pub(super) fn draw(c: &mut Canvas<'_>, p: &Panel) {
    let d = &p.frame;
    let f = &d.face;
    c.rect(Area::rect(0, 0, WIDTH, HEIGHT), 0, 0x10151b, None);
    c.rect(Area::rect(604, 0, 360, HEIGHT), 0, 0x171f28, None);
    c.rect(Area::rect(604, 0, 1, HEIGHT), 0, 0x28303b, None);
    bezel(c, p.rotation, f.settings.theme.accent);
    c.label(At(CX, 598, 570), hint(d), Font::new(14, SOFT));
    let offline =
        (f.read_only() || f.view == View::Step || f.standalone_keypad || d.dial_demo.is_some())
            && !d.connected;
    circle(c, 639, 41, 4, if offline { CORAL } else { MINT }, None);
    c.label(
        At(791, 41, 280),
        &title(d),
        Font {
            spacing: 2,
            ..Font::new(12, MINT).left()
        },
    );
    let heading = if f.standalone_keypad {
        if d.tv_screen.is_some() {
            "Demo TV"
        } else {
            "Android TV"
        }
    } else if d.hid_demo.is_some() {
        "Media keys"
    } else if d.dial_demo.is_some() || f.view == View::Step {
        "Main zone"
    } else if d.switch_picker.is_some() {
        "Switch test"
    } else {
        "Media puck"
    };
    label(c, 85, heading, 32, WHITE);
    if let Some(model) = &d.tv_screen {
        tv(c, model);
    } else if let Some(h) = d.hid_demo.as_ref().filter(|h| !h.comparison.is_empty()) {
        c.rect(Area::rect(634, 126, 300, 175), 16, 0x102e30, None);
        c.label(
            At(784, 161, 268),
            &format!("{}   /   Bluetooth", h.peer),
            Font::new(16, MINT),
        );
        c.label(
            At(784, 213, 272),
            h.comparison,
            Font {
                spacing: 3,
                ..Font::new(36, WHITE)
            },
        );
        c.label(
            At(784, 267, 272),
            "Pair with Media Puck?",
            Font::new(16, WHITE),
        );
    } else {
        rows(c, 147, &d.rows);
    }
    let warned = f.warning && f.notice == d.note;
    label(
        c,
        337,
        &d.status,
        22,
        if f.warning && !warned { CORAL } else { MINT },
    );
    label(c, 368, &d.note, 14, if warned { CORAL } else { SOFT });
    details(c, d);
    buttons(c, p);
}
