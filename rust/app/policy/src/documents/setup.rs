//! A setup document can move approved controls. It cannot rename one,
//! change its meaning or authorize a maintenance action.
use super::{Kind, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
impl Rect {
    fn fits(self, top: i32, bottom: i32, caption: &str) -> bool {
        if !(-233..=233).contains(&self.x)
            || !(-233..=233).contains(&self.y)
            || !(112..=466).contains(&self.width)
            || !(44..=466).contains(&self.height)
            || !(-233..=233).contains(&top)
            || !(-233..=233).contains(&bottom)
        {
            return false;
        }
        let w = 2 * self.x.abs() + self.width;
        let h = 2 * self.y.abs() + self.height;
        w * w + h * h <= 466 * 466
            && 2 * self.y - self.height >= 2 * top
            && 2 * self.y + self.height <= 2 * bottom
            && caption.len() <= self.width as usize / 11
    }
    // Called only after both rectangles have passed the bounds checks.
    fn overlaps(self, other: Self) -> bool {
        2 * (self.x - other.x).abs() < self.width + other.width
            && 2 * (self.y - other.y).abs() < self.height + other.height
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Guard {
    Normal,
    Back,
    Install,
}
#[derive(Clone, Copy, Debug)]
pub struct Button<'a> {
    pub key: &'a str,
    pub caption: &'a str,
    pub bounds: Rect,
    pub page: u32,
    pub top: i32,
    pub bottom: i32,
    pub guard: Guard,
}

fn pair(value: Value<'_>) -> Option<(i32, i32)> {
    if value.kind() != Kind::Array || value.count() != 2 {
        return None;
    }
    let get = |i| i32::try_from(value.at(i)?.integer()?).ok();
    Some((get(0)?, get(1)?))
}

pub const PER_PAGE: usize = 4;
pub fn project(rows: Value<'_>, approved: &[Button<'_>]) -> Option<[Rect; PER_PAGE]> {
    if approved.is_empty()
        || approved.len() > PER_PAGE
        || rows.kind() != Kind::Array
        || rows.count() != approved.len()
    {
        return None;
    }
    let mut boxes = [Rect::default(); PER_PAGE];
    for (i, button) in approved.iter().enumerate() {
        let row = rows
            .elements()
            .find(|r| r.get("action").and_then(Value::text) == Some(button.key))?;
        if row.count() != 4 || row.get("label")?.text()? != button.caption {
            return None;
        }
        let (x, y) = pair(row.get("center")?)?;
        let (width, height) = pair(row.get("size")?)?;
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        if !rect.fits(button.top, button.bottom, button.caption)
            || boxes[..i].iter().any(|b| b.overlaps(rect))
        {
            return None;
        }
        boxes[i] = rect;
    }
    Some(boxes)
}

#[derive(Default)]
pub struct Layout {
    prev: Option<u32>,
    count: usize,
    seen: [Rect; PER_PAGE],
    back: Option<(u32, Rect)>,
    install: Option<Rect>,
}
impl Layout {
    pub fn add(&mut self, b: Button<'_>) -> Result<(), u32> {
        let page = b.page;
        if Some(page) != self.prev {
            if self.prev.is_some_and(|p| p >= page) {
                return Err(page);
            }
            self.prev = Some(page);
            self.count = 0;
        }
        if self.count == PER_PAGE
            || !b.bounds.fits(b.top, b.bottom, b.caption)
            || self.seen[..self.count]
                .iter()
                .any(|old| old.overlaps(b.bounds))
        {
            return Err(page);
        }
        self.seen[self.count] = b.bounds;
        self.count += 1;
        match b.guard {
            Guard::Back if self.back.is_none() => self.back = Some((page, b.bounds)),
            Guard::Install if self.install.is_none() => self.install = Some(b.bounds),
            Guard::Normal => (),
            _ => return Err(page),
        }
        Ok(())
    }
    pub fn finish(self) -> Result<(), u32> {
        let (page, back) = self.back.ok_or(0u32)?;
        let install = self.install.ok_or(page)?;
        if back.overlaps(install) {
            Err(page)
        } else {
            Ok(())
        }
    }
}
