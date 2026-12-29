use super::{abi::*, transfer::Transfer};
use core::{mem::size_of, slice};
use puck_policy::documents::{
    self as doc,
    setup::{Button, Guard, Layout, PER_PAGE, Rect},
};

fn button<'a>(t: &Transfer<'a>, row: &PkSetupControl) -> Result<Button<'a>, u32> {
    let bounds = row.bounds;
    let key = t.text(row.key, 64)?;
    let caption = t.text(row.label, 64)?;
    if key.is_empty() || caption.is_empty() {
        return Err(PK_STATUS_INVALID);
    }
    Ok(Button {
        key,
        caption,
        top: row.top,
        bottom: row.bottom,
        page: row.page,
        guard: match row.guard {
            PK_SETUP_PLAIN => Guard::Normal,
            PK_SETUP_BACK => Guard::Back,
            PK_SETUP_INSTALL => Guard::Install,
            _ => return Err(PK_STATUS_INVALID),
        },
        bounds: Rect {
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
        },
    })
}

pub(super) fn execute(t: &mut Transfer<'_>, q: &PkDocument) -> Result<PkDocumentReport, u32> {
    if q.version != PK_FORMAT_DOCUMENTS || q.flags != 0 {
        return Err(PK_STATUS_INVALID);
    }
    let mut report = PkDocumentReport {
        base: q.base,
        ..Default::default()
    };
    if q.expected != q.base {
        report.diagnostic = PK_DIAGNOSTIC_STALE;
        return Ok(report);
    }
    if q.section == PK_SECTION_LAYOUT {
        if q.text != PkBytes::default()
            || q.output != PkBuffer::default()
            || q.decoded != PkBuffer::default()
            || q.index != PkBuffer::default()
        {
            return Err(PK_STATUS_INVALID);
        }
        // SAFETY: fixed-size records. No output except the disjoint report.
        let rows = unsafe { t.slice::<PkSetupControl>(q.facts, PK_SETUP_LIMIT_ROWS as usize) }?;
        let mut layout = Layout::default();
        let mut error = None;
        for row in rows {
            let b = button(t, row)?;
            if error.is_none() {
                error = layout.add(b).err();
            }
        }
        if let Some(page) = error.or_else(|| layout.finish().err()) {
            report.diagnostic = PK_DIAGNOSTIC_SHAPE;
            report.offset = page;
        }
        return Ok(report);
    }
    if q.section != PK_SECTION_SETUP {
        return Err(PK_STATUS_INVALID);
    }
    let count = t.reserve::<doc::Slot>(0, q.index, doc::MAX_FIELDS)?;
    let size = t.reserve::<u8>(1, q.decoded, doc::MAX_FILE)?;
    let space = t.reserve::<PkRect>(2, q.output, PER_PAGE)?;
    // SAFETY: all writable ranges including the result table reserved
    // before looking at the nested strings.
    let input = unsafe { t.slice::<u8>(q.text, doc::MAX_FILE) }?;
    let rows = unsafe { t.slice::<PkSetupControl>(q.facts, PER_PAGE) }?;
    if rows.is_empty() {
        return Err(PK_STATUS_INVALID);
    }
    if count == 0 || size == 0 || space < rows.len() {
        return Err(PK_STATUS_CAPACITY);
    }
    let mut facts = [button(t, &rows[0])?; PER_PAGE];
    for (i, row) in rows.iter().enumerate().skip(1) {
        let b = button(t, row)?;
        if b.page != facts[0].page || facts[..i].iter().any(|prev| prev.key == b.key) {
            return Err(PK_STATUS_INVALID);
        }
        facts[i] = b;
    }
    // SAFETY: caller initialized word-aligned index and byte storage.
    // No input or reply spans overlap either mutable region.
    let slots = unsafe { slice::from_raw_parts_mut(q.index.data.cast::<doc::Slot>(), count) };
    let decoded = unsafe { slice::from_raw_parts_mut(q.decoded.data, size) };
    let value = match doc::read(input, true, decoded, slots) {
        Ok(v) => v,
        Err(e) => {
            if matches!(e.problem, doc::Problem::NeedBytes | doc::Problem::NeedSlots) {
                return Err(PK_STATUS_CAPACITY);
            }
            report.diagnostic = PK_DIAGNOSTIC_SYNTAX;
            report.offset = e.at as u32;
            return Ok(report);
        }
    };
    if let Some(rects) = doc::setup::project(value, &facts[..rows.len()]) {
        for (i, r) in rects[..rows.len()].iter().enumerate() {
            // SAFETY: the full prefix fits and was reserved before read.
            unsafe {
                q.output.data.cast::<PkRect>().add(i).write(PkRect {
                    x: r.x,
                    y: r.y,
                    width: r.width,
                    height: r.height,
                });
            }
        }
        report.records = rows.len() as u32;
        report.bytes = (rows.len() * size_of::<PkRect>()) as u32;
    } else {
        report.diagnostic = PK_DIAGNOSTIC_SHAPE;
    }
    Ok(report)
}
