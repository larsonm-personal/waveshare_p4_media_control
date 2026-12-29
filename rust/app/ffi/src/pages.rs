//! One dry pass establishes exact sizes before writing the bounded plan.
//! The caller can grow private scratch storage and retry without side effects.
use super::{abi::*, transfer::Transfer};
use core::mem::size_of;
use puck_policy::{
    gestures::RADIUS,
    pages::{Align, Data, Draw, Key, MAX_LABELS, MenuRow, Output, Rect, Rows},
    regions::controls::Zone,
};

struct Buffers<'a> {
    ops: &'a mut [PkOp],
    text: &'a mut [u8],
    targets: &'a mut [PkHotspot],
}
struct Writer<'a> {
    data: Option<Buffers<'a>>,
    counts: PkPlanned,
    invalid: bool,
    row: u32,
    list: usize,
}

impl<'a> Writer<'a> {
    fn new(data: Option<Buffers<'a>>) -> Self {
        Self {
            data,
            counts: PkPlanned {
                height: 60,
                ..Default::default()
            },
            invalid: false,
            row: 0,
            list: 0,
        }
    }

    fn label(&mut self, parts: &[&str]) -> u32 {
        let start = self.counts.text;
        for part in parts {
            let n = self.counts.text as usize;
            let end = n + part.len();
            if end > PK_MAX_TEXT as usize || end - start as usize > 65535 {
                self.invalid = true;
                return 0;
            }
            if let Some(b) = self.data.as_mut() {
                for (dst, &src) in b.text[n..end].iter_mut().zip(part.as_bytes()) {
                    *dst = if src == 0 { b' ' } else { src };
                }
            }
            self.counts.text = end as u32;
        }
        self.counts.text - start
    }
}

impl Output for Writer<'_> {
    fn put(&mut self, item: Draw<'_>) {
        let index = self.counts.ops as usize;
        let (kind, Rect(x, y, w, h), paint, a, b) = match item {
            Draw::Box(r, radius, fill, edge) => {
                (PK_OP_BOX, r, fill, edge.unwrap_or(u32::MAX), radius as u32)
            }
            Draw::Arc(c, r, width, start, end, ink) => (
                PK_OP_ARC,
                Rect(c.x, c.y, r, width),
                ink,
                start as u32,
                end as u32,
            ),
            Draw::Image(r, slot, ink) => (PK_OP_IMAGE, r, ink, slot as u32, 0),
            Draw::Thumb(r, travel, ink) => (PK_OP_THUMB, r, ink, travel as u32, (r.2 / 2) as u32),
            Draw::Text(at, parts, font) => {
                let offset = self.counts.text;
                let len = self.label(parts);
                let after = if font.follows {
                    self.counts.ops.saturating_sub(1)
                } else {
                    65535
                };
                let anchor = match font.align {
                    Align::Left => 0,
                    Align::Center => 1,
                    Align::Right => 2,
                };
                let format = (after << 16) | ((font.spacing as u8 as u32) << 8) | anchor;
                (
                    PK_OP_TEXT,
                    Rect(at.0, at.1, at.2, offset as i32),
                    font.color,
                    ((font.pixels as u32) << 16) | len,
                    format,
                )
            }
            Draw::List(r, pos, limit) => {
                self.list = index;
                (PK_OP_LIST, r, 0, pos as u32, limit as u32)
            }
            Draw::Row(n) => {
                self.row = n as u32;
                if n == 0
                    && let Some(b) = self.data.as_mut()
                {
                    b.ops[self.list].paint = (index - self.list - 1) as u32;
                }
                return;
            }
        };
        if let Some(dst) = self.data.as_mut() {
            dst.ops[index] = PkOp {
                kind: kind | (self.row << 16),
                x: x + RADIUS,
                y: y + RADIUS,
                w,
                h,
                paint,
                a,
                b,
            };
        }
        self.counts.ops += 1;
    }

    fn target(&mut self, key: Key, zone: Zone, local: bool) {
        if !zone.valid() {
            self.invalid = true;
            return;
        }
        let (shape, a, b, c, d) = match zone {
            Zone::Disc(p, r) => (PK_SHAPE_DISC, p.x, p.y, r, 0),
            Zone::Button(p, r) => (PK_SHAPE_BUTTON, p.x, p.y, r, 0),
            Zone::Rectangle(p, w, h) => (PK_SHAPE_RECTANGLE, p.x, p.y, w, h),
            Zone::Row(p, q) => (PK_SHAPE_ROW, p.x, p.y, q.x, q.y),
            Zone::Sector(i, o, start, end) => (PK_SHAPE_SECTOR, i, o, start, end),
        };
        let flags = if local {
            PK_TOUCHFLAG_LOCAL
        } else if key == Key::Wake {
            PK_TOUCHFLAG_IMMEDIATE
        } else {
            0
        };
        if let Some(out) = self.data.as_mut() {
            out.targets[self.counts.targets as usize] = PkHotspot {
                shape,
                key: key as u32,
                flags,
                a,
                b,
                c,
                d,
            };
        }
        self.counts.targets += 1;
    }

    fn inert(&mut self) {
        self.counts.flags |= PK_TOUCHMODE_INERT;
    }
    fn list_mode(&mut self, height: i32, smooth: bool, inert: bool) {
        self.counts.height = height;
        self.counts.flags = PK_TOUCHMODE_LIST
            | (u32::from(smooth) * PK_TOUCHMODE_SMOOTH)
            | (u32::from(inert) * PK_TOUCHMODE_INERT);
    }
}

// SAFETY: every span was registered with Transfer::reserve before resolving
// inputs. Native vectors contain initialized primitive records of exactly T.
unsafe fn output<'a, T>(buffer: PkBuffer, n: usize) -> &'a mut [T] {
    if n == 0 {
        return &mut [];
    }
    unsafe { core::slice::from_raw_parts_mut(buffer.data.cast::<T>(), n) }
}

struct Entries<'a, 'b> {
    t: &'a Transfer<'b>,
    rows: &'b [PkMenuRow],
}
impl Rows for Entries<'_, '_> {
    fn count(&self) -> usize {
        self.rows.len()
    }
    fn item(&self, index: usize) -> Option<MenuRow<'_>> {
        let row = self.rows.get(index)?;
        if row.opens > 1 || row.local > 1 {
            return None;
        }
        Some(MenuRow {
            title: self.t.text(row.title, 65535).ok()?,
            note: self.t.text(row.note, 65535).ok()?,
            opens: row.opens != 0,
            local: row.local != 0,
        })
    }
}

pub(super) fn plan(mut t: Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: generated record, fully initialized and pinned through the call.
    let r = unsafe { *t.input::<PkPage>()? };
    if r.controls_only > 1 {
        return Err(PK_STATUS_INVALID);
    }
    let result = t.output::<PkPlanned>(size_of::<PkPlanned>())?;
    let ops = t.reserve::<PkOp>(0, r.ops, PK_MAX_OPS as usize)?;
    let text = t.reserve::<u8>(1, r.text, PK_MAX_TEXT as usize)?;
    let targets = t.reserve::<PkHotspot>(2, r.targets, 16)?;
    // SAFETY: integers and borrowed strings are valid for one plan only.
    let numbers = unsafe { t.slice::<i32>(r.numbers, 512) }?;
    let names = unsafe { t.slice::<PkBytes>(r.labels, MAX_LABELS) }?;
    let mut labels = [""; MAX_LABELS];
    for (to, from) in labels.iter_mut().zip(names) {
        let bytes = unsafe { t.slice::<u8>(*from, 65535) }?;
        *to = core::str::from_utf8(bytes).map_err(|_| PK_STATUS_INVALID)?;
    }
    // Validate every borrowed span before allowing the dry pass. Avoid a
    // second 256-entry array of slice descriptors on the device stack.
    let entries = Entries {
        t: &t,
        rows: unsafe { t.slice::<PkMenuRow>(r.rows, PK_MAX_ROWS as usize) }?,
    };
    for i in 0..entries.count() {
        entries.item(i).ok_or(PK_STATUS_INVALID)?;
    }
    let data =
        Data::new(r.kind, numbers, &labels[..names.len()], &entries).ok_or(PK_STATUS_INVALID)?;
    let mut count = Writer::new(None);
    data.plan(&mut count, r.controls_only != 0);
    let c = count.counts;
    if count.invalid || c.ops > PK_MAX_OPS || c.targets > 16 || count.row != 0 {
        return Err(PK_STATUS_INVALID);
    }
    // SAFETY: disjoint single result. Insufficient capacity reports only
    // required sizes and leaves all three destination buffers untouched.
    unsafe { result.write(c) };
    if c.ops as usize > ops || c.text as usize > text || c.targets as usize > targets {
        return Err(PK_STATUS_CAPACITY);
    }
    let buffers = unsafe {
        Buffers {
            ops: output(r.ops, ops),
            text: output(r.text, text),
            targets: output(r.targets, targets),
        }
    };
    let mut write = Writer::new(Some(buffers));
    data.plan(&mut write, r.controls_only != 0);
    Ok(PkReply::default())
}

impl puck_policy::pages::HomeKeys for PkHomeKey {
    fn assigned(&self, i: usize) -> bool {
        self.assigned & (1 << i) != 0
    }
    fn has_ir(&self, i: usize) -> bool {
        self.ir & (1 << i) != 0
    }
    fn has_scene(&self, i: usize) -> bool {
        self.scenes & (1 << i) != 0
    }
    fn blocked(&self, i: usize) -> bool {
        self.blocked & (1 << i) != 0
    }
    fn allows(&self, i: usize) -> bool {
        self.player & (1 << i) != 0
    }
    fn can_navigation(&self) -> bool {
        self.flags & PK_KEY_FLAG_NAVIGATION != 0
    }
    fn can_playback(&self) -> bool {
        self.flags & PK_KEY_FLAG_PLAYBACK != 0
    }
    fn can_volume(&self) -> bool {
        self.flags & PK_KEY_FLAG_VOLUME != 0
    }
}

pub(super) fn home_key(t: &Transfer<'_>) -> Result<PkReply, u32> {
    use puck_policy::pages::HomeKeys;
    t.bare()?;
    // SAFETY: generated integer fields stay pinned through the lookup.
    let r = unsafe { t.input::<PkHomeKey>() }?;
    let key = Key::read(r.key as i32);
    if key as u32 != r.key
        || (r.assigned | r.ir | r.scenes | r.blocked) >= 16
        || r.player >= 4096
        || r.flags & !7 != 0
    {
        return Err(PK_STATUS_INVALID);
    }
    let result = t.output::<u32>(size_of::<u32>())?;
    // SAFETY: one checked, disjoint integer. No command is issued.
    unsafe { result.write(r.enabled(key) as u32) };
    Ok(PkReply::default())
}
