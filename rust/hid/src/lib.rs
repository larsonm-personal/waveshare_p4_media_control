#![forbid(unsafe_code)]
//! Decode GATT HID input and route output. Descriptor parsing runs once on
//! connection. Notifications perform no allocation or descriptor traversal.
mod descriptor;
use descriptor::{Decoder, Family};
pub use media_keys;
pub mod host;
pub mod output;
pub mod player;
#[cfg(any(test, feature = "fixtures"))]
pub mod sample;
#[cfg(test)]
mod tests;

/// The bonded identity reported by the stack, independent of the current address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    pub kind: u8,
    pub address: [u8; 6],
}

pub const MEDIA_ID: u8 = 1;
pub const NAVIGATION_ID: u8 = 2;

/// Each GATT Report Reference supplies its ID separately from this byte.
#[rustfmt::skip]
pub const REPORT_MAP: &[u8] = &[
    // Consumer Control, report 1. Play/Pause, Next and Previous, then five padding bits.
    0x05, 0x0c, 0x09, 0x01, 0xa1, 0x01, 0x85, MEDIA_ID,
    0x15, 0, 0x25, 1, 0x09, 0xcd, 0x09, 0xb5, 0x09, 0xb6,
    0x75, 1, 0x95, 3, 0x81, 0x02, 0x75, 5, 0x95, 1, 0x81, 0x03, 0xc0,
    // Report 2. Four arrows, Select, Back and Home, then one padding bit.
    0x05, 0x0c, 0x09, 0x01, 0xa1, 0x01, 0x85, NAVIGATION_ID,
    0x15, 0, 0x25, 1, 0x09, 0x42, 0x09, 0x43, 0x09, 0x44, 0x09, 0x45,
    0x09, 0x41, 0x0a, 0x24, 0x02, 0x0a, 0x23, 0x02,
    0x75, 1, 0x95, 7, 0x81, 0x02, 0x95, 1, 0x81, 0x03, 0xc0,
];

#[derive(Default)]
pub struct Clicker {
    decoder: Decoder,
    edges: media_keys::Clicker,
}
impl Clicker {
    pub fn open(&mut self, descriptor: &[u8]) -> bool {
        self.close();
        let Some(map) = Decoder::new(Family::Consumer, descriptor) else {
            return false;
        };
        self.decoder = map;
        true
    }
    pub fn ready(&self) -> bool {
        self.decoder.ready()
    }
    pub fn close(&mut self) {
        *self = Self::default();
    }
    pub fn input(&mut self, id: u8, data: &[u8]) -> Option<u16> {
        let keys = self.decoder.input(id, data)?;
        self.edges.change(keys[0] as u8)
    }
}
#[derive(Default)]
pub struct Keyboard {
    decoder: Decoder,
}
impl Keyboard {
    pub fn open(&mut self, descriptor: &[u8]) -> bool {
        self.close();
        let Some(map) = Decoder::new(Family::Keyboard, descriptor) else {
            return false;
        };
        self.decoder = map;
        true
    }
    pub fn ready(&self) -> bool {
        self.decoder.ready()
    }
    pub fn close(&mut self) {
        *self = Self::default();
    }
    pub fn input(&mut self, id: u8, data: &[u8]) -> Option<media_keys::KeyboardState> {
        self.decoder.input(id, data).map(media_keys::keyboard)
    }
}
