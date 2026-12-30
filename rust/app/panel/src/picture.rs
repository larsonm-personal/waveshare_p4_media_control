//! A checked picture borrows one complete revision. Validation establishes
//! the row boundaries, label offsets and image bounds before projection.
use puck_dial::{
    gestures::{Button, Scroll},
    regions::{Point, controls::Zone},
};
use std::ops::RangeInclusive;

mod element;
pub use element::*;
mod write;
pub use write::Buffers;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub revision: u32,
    pub first: u32,
    pub count: u32,
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub step: i32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub ops: u32,
    pub text: u32,
    pub points: u32,
    pub info: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub button: Button,
    pub zone: Zone,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Planned {
    pub ops: u32,
    pub text: u32,
    pub targets: usize,
    pub scroll: Option<Scroll>,
    pub inert: bool,
}
/// Ascending LVGL point sizes. The SDK generator uses the same table.
pub const FONT_SIZES: &[u8] = &[14, 16, 18, 20, 22, 24, 28, 32, 36, 48];
pub const MAX_OPS: u32 = 1024;
pub const MAX_TEXT: u32 = 65536;
pub const MAX_POINTS: u32 = 64;
pub const MAX_INFO: u32 = 1;
pub const MAX_ROWS: u32 = 256;

pub const MAX_TARGETS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Panel,
    Viewer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    /// Panel culls whole rows. The browser needs its own projection.
    Scroll,
    /// Both destinations use the same stream after removing row tags.
    Shared,
    /// The validated source already has the exact words for both surfaces.
    Direct,
}

/// Only validation can produce a checked picture. It borrows one immutable
/// revision, including the artwork outline, for the duration of a call.
pub struct Checked<'a> {
    source: Source<'a>,
    panel: Counts,
    projection: Projection,
}

const MAX_COORD: u32 = 1 << 20;
const MAX_DIMENSION: i32 = 4096;

#[derive(Clone, Copy, Default)]
pub struct Source<'a> {
    pub ops: &'a [Operation],
    pub text: &'a [u8],
    pub points: &'a [Point],
    pub info: &'a [Image],
}

fn require(ok: bool) -> Result<(), Invalid> {
    if ok { Ok(()) } else { Err(Invalid) }
}
fn rgb(value: u32) -> bool {
    value <= 0xffffff
}
fn coord(n: i32) -> bool {
    n.unsigned_abs() <= MAX_COORD
}
fn dimension(n: i32) -> bool {
    (1..=MAX_DIMENSION).contains(&n)
}

impl List {
    fn validate(self, remaining: usize) -> Result<(), Invalid> {
        require(
            dimension(self.height)
                && self.height % 4 == 0
                && self.position <= self.limit
                && self.limit <= MAX_COORD
                && self.children as usize <= remaining,
        )?;
        let row_height = self.height as u32 / 4;
        require(self.limit.is_multiple_of(row_height) && self.row_limit() <= MAX_ROWS)
    }

    fn row_limit(self) -> u32 {
        4 + self.limit / (self.height as u32 / 4)
    }

    // Retain whole rows even if only one pixel is visible.
    fn visible(self) -> RangeInclusive<u32> {
        let height = self.height as u32 / 4;
        1 + self.position / height..=4 + self.position.div_ceil(height)
    }
}

/// One pass tracks both the current list and the start of a group of
/// labels that must move together. Lists cannot nest.
#[derive(Default)]
struct Rows {
    end: usize,
    group: usize,
    last: u32,
    limit: u32,
    visible: Option<RangeInclusive<u32>>,
}
impl Rows {
    fn start(&mut self, index: usize, list: List) {
        self.end = index + 1 + list.children as usize;
        self.last = 0;
        self.limit = list.row_limit();
        self.visible = Some(list.visible());
    }

    fn on_panel(&mut self, index: usize, row: u32) -> Result<bool, Invalid> {
        if index >= self.end {
            require(row == 0)?;
            if index == self.end {
                self.group = index;
            }
            return Ok(true);
        }
        require((1..=self.limit).contains(&row) && row >= self.last)?;
        if row != self.last {
            self.group = index;
            self.last = row;
        }
        Ok(self
            .visible
            .as_ref()
            .is_some_and(|rows| rows.contains(&row)))
    }
}

impl<'a> Source<'a> {
    fn counts(&self) -> Counts {
        Counts {
            ops: self.ops.len() as u32,
            text: self.text.len() as u32,
            points: self.points.len() as u32,
            info: self.info.len() as u32,
        }
    }

    fn check_label(
        &self,
        label: Label,
        group: usize,
        index: usize,
        offset: usize,
    ) -> Result<usize, Invalid> {
        require(
            label.offset as usize == offset
                && FONT_SIZES.contains(&label.style.pixels)
                && rgb(label.style.color),
        )?;
        if let Some(back) = label.follows {
            let anchor = index.checked_sub(usize::from(back.get())).ok_or(Invalid)?;
            require(anchor >= group && self.ops[anchor].label().is_some())?;
        }
        let content = self.text.get(label.raw_range()).ok_or(Invalid)?;
        require(!content.contains(&0) && std::str::from_utf8(content).is_ok())?;
        Ok(offset + content.len())
    }

    fn check_image(&self, op: Operation, art: Artwork, revision: u32) -> Result<(), Invalid> {
        let info = self.info.first().ok_or(Invalid)?;
        require(
            (1..=4).contains(&art.slot)
                && rgb(art.color)
                && art.height > 0
                && coord(art.height)
                && info.revision == revision
                && revision != 0
                && info.first == 0
                && matches!(info.count, 0 | 3..=MAX_POINTS)
                && info.count as usize == self.points.len()
                && coord(info.min_x)
                && coord(info.max_x)
                && coord(info.min_y)
                && coord(info.max_y)
                && (info.min_x..=info.max_x).contains(&op.x)
                && (info.min_y..=info.max_y).contains(&op.y)
                && info.step > 0
                && coord(info.step),
        )?;
        for point in self.points {
            require(
                (op.x..=op.x + i32::from(op.width)).contains(&point.x)
                    && (op.y..=op.y + art.height).contains(&point.y)
                    && coord(point.x)
                    && coord(point.y),
            )?;
        }
        Ok(())
    }

    /// The panel and web projections have identical operations unless a
    /// list can have off-screen rows. Authorize reuse only for this revision.
    pub fn validate(self, revision: u32) -> Result<Checked<'a>, Invalid> {
        require(
            self.ops.len() <= MAX_OPS as usize
                && self.text.len() <= MAX_TEXT as usize
                && self.points.len() <= MAX_POINTS as usize
                && self.info.len() <= MAX_INFO as usize,
        )?;
        let mut projection = Projection::Direct;
        let mut panel = self.counts();
        let mut rows = Rows::default();
        let mut offset = 0;
        let mut has_image = false;
        for (i, &op) in self.ops.iter().enumerate() {
            require(coord(op.x) && coord(op.y) && dimension(i32::from(op.width)))?;
            let visible = rows.on_panel(i, u32::from(op.row))?;
            if !visible {
                panel.ops -= 1;
            }
            match op.element {
                Element::Box {
                    height,
                    radius,
                    fill,
                    edge,
                } => require(
                    dimension(height)
                        && i32::from(radius) <= MAX_DIMENSION
                        && rgb(fill)
                        && edge.is_none_or(rgb),
                )?,
                Element::Arc(stroke) => require(
                    (1..=i32::from(op.width)).contains(&stroke.thickness)
                        && (0..=360).contains(&stroke.start)
                        && (0..=360).contains(&stroke.end)
                        && rgb(stroke.color),
                )?,
                Element::Thumb {
                    height,
                    travel,
                    color,
                } => require(dimension(height) && travel <= MAX_COORD && rgb(color))?,
                Element::Text(label) => {
                    offset = self.check_label(label, rows.group, i, offset)?;
                    if !visible {
                        panel.text -= u32::from(label.bytes);
                    }
                }
                Element::Image(art) => {
                    require(!has_image && op.row == 0)?;
                    self.check_image(op, art, revision)?;
                    has_image = true;
                }
                Element::List(list) => {
                    require(op.row == 0)?;
                    list.validate(self.ops.len() - 1 - i)?;
                    if list.limit != 0 {
                        projection = Projection::Scroll;
                    } else if list.children != 0 && projection == Projection::Direct {
                        projection = Projection::Shared;
                    }
                    rows.start(i, list);
                }
            }
        }
        require(
            offset == self.text.len()
                && usize::from(has_image) == self.info.len()
                && (has_image || (self.points.is_empty() && revision == 0)),
        )?;
        Ok(Checked {
            source: self,
            projection,
            panel,
        })
    }
}
impl Checked<'_> {
    pub fn projection(&self) -> Projection {
        self.projection
    }

    pub fn required(&self, surface: Surface) -> Counts {
        match surface {
            Surface::Panel => self.panel,
            Surface::Viewer => self.source.counts(),
        }
    }

    /// Project a validated plan directly into the owner's reusable storage.
    /// Reserve exactly once before appending, including for a long menu.
    pub fn write(
        &self,
        surface: Surface,
        ops: &mut Vec<Operation>,
        text: &mut Vec<u8>,
        points: &mut Vec<Point>,
        info: &mut Vec<Image>,
    ) {
        let need = self.required(surface);
        let panel = surface == Surface::Panel;
        let src = self.source;
        ops.clear();
        text.clear();
        points.clear();
        info.clear();
        ops.reserve(need.ops as usize);
        text.reserve(need.text as usize);
        points.extend_from_slice(src.points);
        info.extend_from_slice(src.info);
        if self.projection == Projection::Direct {
            ops.extend_from_slice(src.ops);
            text.extend_from_slice(src.text);
            return;
        }
        let mut rows = 0..=0;
        for (i, mut op) in src.ops.iter().copied().enumerate() {
            if panel && op.row != 0 && !rows.contains(&u32::from(op.row)) {
                continue;
            }
            op.row = 0;
            match &mut op.element {
                Element::List(list) if panel => {
                    rows = list.visible();
                    let start = i + 1;
                    let children = &src.ops[start..start + list.children as usize];
                    list.children = children
                        .iter()
                        .filter(|c| rows.contains(&u32::from(c.row)))
                        .count() as u32;
                }
                Element::Text(label) => {
                    let content = &src.text[label.raw_range()];
                    label.offset = text.len() as u32;
                    text.extend_from_slice(content);
                }
                _ => {}
            }
            ops.push(op);
        }
        debug_assert_eq!(
            (ops.len(), text.len()),
            (need.ops as usize, need.text as usize)
        );
    }
}
