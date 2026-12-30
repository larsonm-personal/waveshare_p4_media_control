use super::touch::Map;
use crate::picture::*;
use puck_dial::{
    model::{Face, Screen},
    regions::Point,
};
use std::mem::{size_of, size_of_val};

#[derive(Default, Clone, PartialEq, Eq)]
pub(super) struct Storage {
    pub ops: Vec<Operation>,
    pub text: Vec<u8>,
    pub points: Vec<Point>,
    pub info: Vec<Image>,
}
impl Storage {
    pub fn used(&self) -> usize {
        size_of::<Self>()
            + size_of_val(&*self.ops)
            + self.text.len()
            + size_of_val(&*self.points)
            + size_of_val(&*self.info)
    }
    pub fn reserved(&self) -> usize {
        self.ops.capacity() * size_of::<Operation>()
            + self.text.capacity()
            + self.points.capacity() * size_of::<Point>()
            + self.info.capacity() * size_of::<Image>()
    }
    pub fn checked(&self) -> Result<Checked<'_>, Invalid> {
        Source {
            ops: &self.ops,
            text: &self.text,
            points: &self.points,
            info: &self.info,
        }
        .validate(self.info.first().map_or(0, |i| i.revision))
    }
    pub fn project(&mut self, source: &Checked<'_>, surface: Surface) {
        if self.ops.capacity() == 0 {
            self.ops.reserve(96);
            self.text.reserve(512);
        }
        source.write(
            surface,
            &mut self.ops,
            &mut self.text,
            &mut self.points,
            &mut self.info,
        );
    }
    pub fn raw(&self, label: Label) -> &str {
        std::str::from_utf8(&self.text[label.raw_range()]).expect("validated label")
    }
}
pub(super) fn plan(face: &Face, slot: Option<&mut Storage>) -> Result<Map, Invalid> {
    let mut map = Map::default();
    let out = if let Some(slot) = slot {
        slot.points.clear();
        slot.info.clear();
        let mut ops = slot.ops.capacity().clamp(96, MAX_OPS as usize);
        let mut text = slot.text.capacity().clamp(512, MAX_TEXT as usize);
        let mut retried = false;
        let planned = loop {
            slot.ops.resize(ops, Operation::default());
            slot.text.resize(text, 0);
            let c = Buffers {
                ops: &mut slot.ops,
                text: &mut slot.text,
                targets: &mut map.items,
            }
            .plan(face, false)?;
            if c.ops as usize <= ops && c.text as usize <= text {
                slot.ops.truncate(c.ops as usize);
                slot.text.truncate(c.text as usize);
                break c;
            }
            if retried || c.ops > MAX_OPS || c.text > MAX_TEXT {
                return Err(Invalid);
            }
            retried = true;
            ops = c.ops as usize;
            text = c.text as usize;
        };
        if let Some(o) = face
            .overlay
            .as_ref()
            .filter(|o| face.screen == Screen::Awake && o.slot != 0)
        {
            if o.serial == 0 || o.outline.len() > MAX_POINTS as usize {
                return Err(Invalid);
            }
            slot.points.extend_from_slice(&o.outline);
            slot.info.push(Image {
                revision: o.serial,
                first: 0,
                count: slot.points.len() as u32,
                min_x: o.min_x,
                max_x: o.max_x,
                min_y: o.min_y,
                max_y: o.max_y,
                step: o.step,
            });
        }
        planned
    } else {
        Buffers {
            ops: &mut [],
            text: &mut [],
            targets: &mut map.items,
        }
        .plan(face, true)?
    };
    map.count = out.targets;
    map.scroll = out.scroll;
    map.inert = out.inert;
    Ok(map)
}
