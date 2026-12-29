//! Validate a whole borrowed picture before touching any destination.
//! All words have an integer representation. Decoding a tag needs no unsafe
//! union access. Only row metadata is removed during projection.
use super::abi::*;

const NONE: u32 = 0xffff;
const MAX_COORD: u32 = 1 << 20;
const MAX_DIMENSION: i32 = 4096;

pub(super) struct Source<'a> {
    pub ops: &'a [PkOp],
    pub text: &'a [u8],
    pub points: &'a [PkPoint],
    pub info: &'a [PkInfo],
}

fn require(ok: bool) -> Result<(), u32> {
    if ok { Ok(()) } else { Err(PK_STATUS_INVALID) }
}
fn kind(op: &PkOp) -> u32 {
    op.kind & NONE
}
fn row(op: &PkOp) -> u32 {
    op.kind >> 16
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

impl Source<'_> {
    /// The panel and web projections have identical operations unless a
    /// list can have off-screen rows. Authorize reuse only for this revision.
    pub fn validate(&self, revision: u32) -> Result<bool, u32> {
        let mut shared = true;
        let mut end = 0;
        let mut group = 0;
        let mut last_row = 0;
        let mut row_limit = 0;
        let mut offset = 0;
        let mut images = 0;
        for (i, op) in self.ops.iter().enumerate() {
            require(coord(op.x) && coord(op.y))?;
            if i < end {
                require((1..=row_limit).contains(&row(op)) && row(op) >= last_row)?;
                if row(op) != last_row {
                    group = i;
                }
                last_row = row(op);
            } else {
                require(row(op) == 0)?;
                if i == end {
                    group = i;
                }
            }
            let rectangle = dimension(op.w) && dimension(op.h);
            if kind(op) != PK_OP_LIST {
                require(rgb(op.paint))?;
            }
            match kind(op) {
                PK_OP_BOX => require(
                    rectangle && (rgb(op.a) || op.a == u32::MAX) && op.b <= MAX_DIMENSION as u32,
                )?,
                PK_OP_ARC => require(rectangle && op.h <= op.w && op.a <= 360 && op.b <= 360)?,
                PK_OP_THUMB => {
                    require(rectangle && op.a <= MAX_COORD && op.b <= MAX_DIMENSION as u32)?
                }
                PK_OP_TEXT => {
                    let n = (op.a & NONE) as usize;
                    require(
                        dimension(op.w)
                            && op.h as usize == offset
                            && valid_font(op.a >> 16)
                            && (op.b & 255) <= 2,
                    )?;
                    let after = op.b >> 16;
                    // Dependencies stay within a single row or ungrouped run.
                    // This permits skipping a whole row with no dangling labels.
                    if after != NONE {
                        let index = after as usize;
                        require(
                            (group..i).contains(&index) && kind(&self.ops[index]) == PK_OP_TEXT,
                        )?;
                    }
                    let content = self.text.get(offset..offset + n).ok_or(PK_STATUS_INVALID)?;
                    require(!content.contains(&0) && core::str::from_utf8(content).is_ok())?;
                    offset += n;
                }
                PK_OP_IMAGE => {
                    require(i >= end && (1..=4).contains(&op.a) && op.b as usize == images)?;
                    require(dimension(op.w) && op.h > 0 && coord(op.h))?;
                    let info = self.info.get(images).ok_or(PK_STATUS_INVALID)?;
                    require(
                        info.revision == revision
                            && revision != 0
                            && info.first == 0
                            && matches!(info.count, 0 | 3..=64)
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
                    for p in self.points {
                        require(
                            coord(p.x)
                                && coord(p.y)
                                && (op.x..=op.x + op.w).contains(&p.x)
                                && (op.y..=op.y + op.h).contains(&p.y),
                        )?;
                    }
                    images += 1;
                }
                PK_OP_LIST => {
                    require(
                        i >= end
                            && rectangle
                            && op.h % 4 == 0
                            && op.a <= op.b
                            && op.b <= MAX_COORD
                            && op.paint as usize <= self.ops.len() - 1 - i,
                    )?;
                    let height = op.h as u32 / 4;
                    shared &= op.b == 0;
                    row_limit = 4 + op.b / height;
                    require(op.b.is_multiple_of(height) && row_limit <= PK_MAX_ROWS)?;
                    end = i + 1 + op.paint as usize;
                    last_row = 0;
                }
                _ => return Err(PK_STATUS_INVALID),
            }
        }
        require(
            offset == self.text.len()
                && images == self.info.len()
                && (images != 0 || (self.points.is_empty() && revision == 0)),
        )?;
        Ok(shared)
    }

    /// Source has passed validation. Recompute offsets in the compacted
    /// stream without a per-row table or a second full picture on the stack.
    pub fn walk(&self, panel: bool, mut emit: impl FnMut(PkCounts, PkOp, &[u8])) -> PkCounts {
        let mut counts = PkCounts {
            points: self.points.len() as u32,
            info: self.info.len() as u32,
            ..Default::default()
        };
        let mut first = 0;
        let mut last = 0;
        for (i, source) in self.ops.iter().enumerate() {
            let mut op = *source;
            if panel && row(source) != 0 && !(first..=last).contains(&row(source)) {
                continue;
            }
            op.kind = kind(source);
            let mut bytes = &[][..];
            if op.kind == PK_OP_LIST && panel {
                let height = op.h as u32 / 4;
                first = 1 + op.a / height;
                last = 4 + op.a.div_ceil(height);
                op.paint = self.ops[i + 1..i + 1 + op.paint as usize]
                    .iter()
                    .filter(|child| (first..=last).contains(&row(child)))
                    .count() as u32;
            } else if op.kind == PK_OP_TEXT {
                let start = op.h as usize;
                bytes = &self.text[start..start + (op.a & NONE) as usize];
                op.h = counts.text as i32;
                if op.b >> 16 != NONE {
                    op.b -= (i as u32 - counts.ops) << 16;
                }
            }
            emit(counts, op, bytes);
            counts.text += bytes.len() as u32;
            counts.ops += 1;
        }
        counts
    }
}
