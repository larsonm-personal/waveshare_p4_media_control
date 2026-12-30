//! Encode page commands and their exact touch targets in one traversal.
use super::*;
use crate::pages::{self, Draw, Output};
use puck_dial::{
    gestures::{Activation, RADIUS},
    model::{At, Face, Key, Rect},
};

#[derive(Default)]
pub struct Buffers<'a> {
    pub ops: &'a mut [Operation],
    pub text: &'a mut [u8],
    pub targets: &'a mut [Option<Target>],
}

impl Buffers<'_> {
    /// A short private scratch buffer receives only the records that fit.
    /// Always compare all three totals before using the result. Use empty
    /// buffers for an exact preflight when the destination must be atomic.
    pub fn plan(self, face: &Face, controls_only: bool) -> Result<Planned, Invalid> {
        let mut out = Writer::new(self);
        pages::plan(face, &mut out, controls_only);
        let c = out.counts;
        if out.invalid || c.ops > MAX_OPS || c.targets > MAX_TARGETS || out.row != 0 {
            return Err(Invalid);
        }
        Ok(c)
    }
}

struct Writer<'a> {
    data: Buffers<'a>,
    counts: Planned,
    invalid: bool,
    row: u16,
    list: usize,
}

impl<'a> Writer<'a> {
    fn new(data: Buffers<'a>) -> Self {
        Self {
            data,
            counts: Planned::default(),
            invalid: false,
            row: 0,
            list: 0,
        }
    }

    fn narrow(&mut self, value: impl TryInto<u16>) -> u16 {
        match value.try_into() {
            Ok(n) => n,
            Err(_) => {
                self.invalid = true;
                0
            }
        }
    }

    fn label(&mut self, parts: &[&str]) -> u16 {
        let start = self.counts.text;
        for part in parts {
            let n = self.counts.text as usize;
            let end = n + part.len();
            if end > MAX_TEXT as usize || end - start as usize > u16::MAX as usize {
                self.invalid = true;
                return 0;
            }
            if let Some(text) = self.data.text.get_mut(n..end) {
                for (dst, &src) in text.iter_mut().zip(part.as_bytes()) {
                    *dst = if src == 0 { b' ' } else { src };
                }
            }
            self.counts.text = end as u32;
        }
        (self.counts.text - start) as u16
    }
}

impl Output for Writer<'_> {
    fn put(&mut self, item: Draw<'_>) {
        let index = self.counts.ops as usize;
        let (At(x, y, width), element) = match item {
            Draw::Box(Rect(x, y, w, height), radius, fill, edge) => (
                At(x, y, w),
                Element::Box {
                    height,
                    radius: self.narrow(radius),
                    fill,
                    edge,
                },
            ),
            Draw::Arc(center, radius, thickness, start, end, color) => (
                At(center.x, center.y, radius),
                Element::Arc(Stroke {
                    thickness,
                    start,
                    end,
                    color,
                }),
            ),
            Draw::Image(Rect(x, y, w, height), slot, color) => (
                At(x, y, w),
                Element::Image(Artwork {
                    height,
                    slot,
                    color,
                }),
            ),
            Draw::Thumb(Rect(x, y, w, height), travel, color) => (
                At(x, y, w),
                Element::Thumb {
                    height,
                    travel: travel as u32,
                    color,
                },
            ),
            Draw::Text(at, parts, style, follows) => {
                let offset = self.counts.text;
                let bytes = self.label(parts);
                (
                    at,
                    Element::Text(Label {
                        style,
                        offset,
                        bytes,
                        follows,
                    }),
                )
            }
            Draw::List(Rect(x, y, w, height), position, limit) => {
                self.list = index;
                (
                    At(x, y, w),
                    Element::List(List {
                        height,
                        position: position as u32,
                        limit: limit as u32,
                        children: 0,
                    }),
                )
            }
            Draw::Row(n) => {
                self.row = self.narrow(n);
                if n == 0
                    && let Some(op) = self.data.ops.get_mut(self.list)
                {
                    if let Element::List(list) = &mut op.element {
                        list.children = (index - self.list - 1) as u32;
                    } else {
                        self.invalid = true;
                    }
                }
                return;
            }
        };
        let width = self.narrow(width);
        if let Some(dst) = self.data.ops.get_mut(index) {
            *dst = Operation {
                x: x + RADIUS,
                y: y + RADIUS,
                width,
                row: self.row,
                element,
            };
        }
        self.counts.ops += 1;
    }

    fn target(&mut self, key: Key, zone: Zone, local: bool) {
        if !zone.valid() {
            self.invalid = true;
            return;
        }
        let activation = if local {
            Activation::LocalOnly
        } else if key == Key::Wake {
            Activation::Immediate
        } else {
            Activation::Release
        };
        if let Some(target) = self.data.targets.get_mut(self.counts.targets) {
            let button = Button { key, activation };
            *target = Some(Target { button, zone });
        }
        self.counts.targets += 1;
    }

    fn inert(&mut self) {
        self.counts.inert = true;
    }

    fn list_mode(&mut self, height: i32, smooth: bool, inert: bool) {
        self.counts.scroll = Some(Scroll { height, smooth });
        self.counts.inert = inert;
    }
}
