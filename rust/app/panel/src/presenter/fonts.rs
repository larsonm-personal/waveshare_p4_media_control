//! Font metrics and scratch space for the display thread. Viewer serialization
//! receives fitted lines and never calls LVGL.
use puck_policy::{
    model::At,
    picture::{FONT_SIZES, Font, Stroke},
};
use std::ffi::CStr;

pub trait Fonts {
    fn height(&self, font: u32) -> i32;
    fn width(&self, font: u32, spacing: i32, line: &CStr) -> i32;
    fn supports(&self, font: u32, ch: char) -> bool;
    fn arc_bounds(&self, At(x, y, radius): At, _stroke: Stroke) -> super::Area {
        super::Area::rect(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1)
    }
}

const HEIGHT_SLOTS: usize = FONT_SIZES[FONT_SIZES.len() - 1] as usize + 1;

/// All sizes are validated by the picture planner before fitting. Cache
/// each height once for the frame, including when the text is reused.
#[derive(Clone)]
pub(super) struct Heights([u8; HEIGHT_SLOTS]);

impl Default for Heights {
    fn default() -> Self {
        Self([0; HEIGHT_SLOTS])
    }
}

impl Heights {
    pub(super) fn measure(&mut self, fonts: &dyn Fonts, font: Font) {
        let h = &mut self.0[font.pixels as usize];
        if *h == 0 {
            *h = fonts.height(u32::from(font.pixels)) as u8;
        }
    }

    pub(super) fn get(&self, font: Font) -> i32 {
        i32::from(self.0[font.pixels as usize])
    }
}

#[derive(Default)]
pub struct Fitter(Vec<u8>);
impl Fitter {
    pub(super) fn capacity(&self) -> usize {
        self.0.capacity()
    }

    pub(super) fn measure(&mut self, fonts: &dyn Fonts, font: Font, text: &str) -> i32 {
        self.0.clear();
        self.0.extend_from_slice(text.as_bytes());
        self.0.push(0);
        fonts.width(
            font.pixels.into(),
            font.spacing.into(),
            CStr::from_bytes_until_nul(&self.0).expect("terminated"),
        )
    }
    pub fn fit(
        &mut self,
        fonts: &dyn Fonts,
        text: &str,
        width: i32,
        font: u32,
        spacing: i32,
    ) -> &CStr {
        let line = &mut self.0;
        line.clear();
        for ch in text.chars() {
            let ch = if ch.is_ascii_control() {
                ' '
            } else if ch.is_ascii() || fonts.supports(font, ch) {
                ch
            } else {
                '?'
            };
            line.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        }
        let n = line.len();
        line.extend_from_slice(&[0; 4]);
        let fits = |line: &[u8]| {
            fonts.width(
                font,
                spacing,
                CStr::from_bytes_until_nul(line).expect("terminated"),
            ) <= width
        };
        if !fits(line) {
            let (mut low, mut high) = (0, n);
            while low < high {
                let middle = (low + high).div_ceil(2);
                let mut end = middle;
                while end < n && line[end] & 0xc0 == 0x80 {
                    end += 1;
                }
                let saved: [u8; 4] = line[end..end + 4].try_into().unwrap();
                line[end..end + 4].copy_from_slice(b"...\0");
                if fits(line) {
                    low = end;
                } else {
                    high = middle - 1;
                }
                line[end..end + 4].copy_from_slice(&saved);
            }
            line[low..low + 4].copy_from_slice(b"...\0");
            if low == 0 && !fits(line) {
                line[0] = 0;
            }
        }
        CStr::from_bytes_until_nul(line).expect("terminated")
    }
}
