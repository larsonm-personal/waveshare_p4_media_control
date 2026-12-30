//! The emulator UART transports a report ID and its bytes in hexadecimal.
//! A change of descriptor always releases the previous keyboard state.
use hid_input::{Keyboard, sample};
use media_keys::{KeyboardState, Matcher, Press};

#[derive(Default)]
pub struct KeyboardProbe {
    keyboard: Keyboard,
    matcher: Matcher,
    held: u8,
    count: u32,
    pub shortcut: Option<KeyboardState>,
    pub ctrl: bool,
    pub status: String,
}
impl KeyboardProbe {
    pub fn event(&mut self, value: &str) -> Option<u8> {
        self.shortcut = None;
        if matches!(value, "array" | "bitmap" | "drop") {
            *self = Self::default();
            self.status = if value == "drop" {
                "KBD disconnected"
            } else if self.keyboard.open(if value == "array" {
                sample::KEYBOARD
            } else {
                sample::BITMAP
            }) {
                "KBD ready"
            } else {
                "KBD rejected"
            }
            .into();
            return Some(0);
        }
        let (pairs, []) = value.as_bytes().as_chunks::<2>() else {
            return None;
        };
        let mut bytes = [0; 15];
        if !(2..=bytes.len()).contains(&pairs.len())
            || !value.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        for (dst, hex) in bytes.iter_mut().zip(pairs) {
            *dst = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
        }
        let k = self.keyboard.input(bytes[0], &bytes[1..pairs.len()])?;
        self.ctrl = k.ctrl && !k.ambiguous && !k.gui && !k.alt;
        let press = self.matcher.classify(k);
        if press == Press::Plain {
            self.held = k.usage;
            return Some(k.usage);
        }
        if self.held != 0
            && (k.usage != self.held || k.ambiguous || k.ctrl || k.alt || k.shift || k.gui)
        {
            self.held = 0;
            return Some(0);
        }
        if press == Press::Shortcut {
            self.shortcut = Some(k);
            self.count += 1;
            let modifier = if k.ctrl { "Ctrl" } else { "Alt" };
            let shift = if k.shift { "+Shift" } else { "" };
            self.status = format!("KBD {} {modifier}{shift} {}", self.count, k.usage);
        }
        None
    }
}
