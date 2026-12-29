//! Establish a scoped read-only projection. No buffer address is saved in
//! the session. The presenter owns the pinned, immutable source of a serial.
use super::{
    abi::*,
    overlaps,
    project::Source,
    session::State,
    transfer::{Transfer, bounds, overlap, range},
    valid,
};
use core::{
    mem::{align_of, size_of},
    ops::Range,
};

fn span<T>(addr: usize, bytes: usize, limit: u32) -> Result<Range<usize>, u32> {
    if bytes == 0 && addr == 0 {
        return Ok(0..0);
    }
    if bytes == 0
        || !bytes.is_multiple_of(size_of::<T>())
        || bytes / size_of::<T>() > limit as usize
    {
        return Err(PK_STATUS_INVALID);
    }
    bounds(addr, bytes, align_of::<T>())
}

fn reserve(items: &[Range<usize>]) -> Result<(), u32> {
    for (i, item) in items.iter().enumerate() {
        if items[..i].iter().any(|other| overlap(item, other)) {
            return Err(PK_STATUS_INVALID);
        }
    }
    Ok(())
}

impl PkSource {
    fn spans(&self) -> Result<[Range<usize>; 4], u32> {
        Ok([
            span::<PkOp>(self.ops.data.addr(), self.ops.bytes, PK_MAX_OPS)?,
            span::<u8>(self.text.data.addr(), self.text.bytes, PK_MAX_TEXT)?,
            span::<PkPoint>(self.points.data.addr(), self.points.bytes, PK_MAX_POINTS)?,
            span::<PkInfo>(self.info.data.addr(), self.info.bytes, PK_MAX_INFO)?,
        ])
    }

    /// SAFETY: call only after validating all descriptors, counts, alignment
    /// and ranges. The host provides initialized, live arrays of these types.
    unsafe fn read(&self) -> Source<'_> {
        unsafe fn borrow<'a, T>(data: PkBytes) -> &'a [T] {
            if data.bytes == 0 {
                return &[];
            }
            unsafe {
                core::slice::from_raw_parts(data.data.cast::<T>(), data.bytes / size_of::<T>())
            }
        }
        unsafe {
            Source {
                ops: borrow(self.ops),
                text: borrow(self.text),
                points: borrow(self.points),
                info: borrow(self.info),
            }
        }
    }
}

pub(super) fn publish(state: &mut State, transfer: &Transfer<'_>) -> Result<PkReply, u32> {
    transfer.bare()?;
    // SAFETY: the session transfer and request consist entirely of generated
    // records. Validate inner spans against the outer call and each other.
    let request = unsafe { transfer.input::<PkProjection>()? };
    let output = transfer.output::<PkStamp>(size_of::<PkStamp>())?;
    if request.surface != 0 || request.serial != 0 {
        return Err(PK_STATUS_INVALID);
    }
    let [ops, text, points, info] = request.data.spans()?;
    reserve(&[range(request), ops, text, points, info])?;
    for data in [
        request.data.ops,
        request.data.text,
        request.data.points,
        request.data.info,
    ] {
        if data.bytes != 0 {
            transfer.check(data, 1)?;
        }
    }
    let shared = unsafe { request.data.read() }.validate(request.revision)?;
    let serial = state.picture.checked_add(1).ok_or(PK_STATUS_UNAVAILABLE)?;
    state.picture = serial;
    state.asset = request.revision;
    unsafe {
        output.write(PkStamp {
            serial,
            revision: request.revision,
            shared: shared.into(),
        })
    };
    Ok(PkReply::default())
}

/// SAFETY: live session and stable non-overlapping descriptors and arrays.
/// All input records are initialized. Destinations are writable to capacity.
pub(super) unsafe fn render(
    state: *const u8,
    request: *const PkProjection,
    out: *mut PkDisplay,
) -> Result<(), u32> {
    let slot = state.cast::<State>();
    if !valid(slot)
        || !valid(request)
        || !valid(out)
        || overlaps(slot, request)
        || overlaps(slot, out)
        || overlaps(request, out)
    {
        return Err(PK_STATUS_INVALID);
    }
    if unsafe { slot.cast::<u64>().read() } != PK_FINGERPRINT {
        return Err(PK_STATUS_CLOSED);
    }
    let req = unsafe { &*request };
    let state = unsafe { &*slot };
    if req.serial == 0 || req.serial != state.picture || req.revision != state.asset {
        return Err(PK_STATUS_MISMATCH);
    }
    if !matches!(req.surface, PK_SURFACE_WEB | PK_SURFACE_PANEL) {
        return Err(PK_STATUS_INVALID);
    }
    let [a, b, c, d] = req.data.spans()?;
    // Read only the four descriptors. required may be uninitialized.
    let (ops, text, points, info) =
        unsafe { ((*out).ops, (*out).text, (*out).points, (*out).info) };
    reserve(&[
        range(slot),
        range(request),
        range(out),
        a,
        b,
        c,
        d,
        span::<PkOp>(ops.data.addr(), ops.bytes, PK_MAX_OPS)?,
        span::<u8>(text.data.addr(), text.bytes, PK_MAX_TEXT)?,
        span::<PkPoint>(points.data.addr(), points.bytes, PK_MAX_POINTS)?,
        span::<PkInfo>(info.data.addr(), info.bytes, PK_MAX_INFO)?,
    ])?;

    let source = unsafe { req.data.read() };
    source.validate(req.revision)?;
    let panel = req.surface == PK_SURFACE_PANEL;
    let need = source.walk(panel, |_, _, _| {});
    unsafe { core::ptr::addr_of_mut!((*out).required).write(need) };
    if ops.bytes / size_of::<PkOp>() < need.ops as usize
        || text.bytes < need.text as usize
        || points.bytes / size_of::<PkPoint>() < need.points as usize
        || info.bytes / size_of::<PkInfo>() < need.info as usize
    {
        return Err(PK_STATUS_CAPACITY);
    }
    // SAFETY: immutable source and the same deterministic walk as above.
    // No pointer arithmetic on empty (possibly null) arrays.
    unsafe {
        source.walk(panel, |at, op, bytes| {
            ops.data.cast::<PkOp>().add(at.ops as usize).write(op);
            if !bytes.is_empty() {
                text.data
                    .add(at.text as usize)
                    .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            }
        });
        if need.points != 0 {
            points
                .data
                .cast::<PkPoint>()
                .copy_from_nonoverlapping(source.points.as_ptr(), source.points.len());
        }
        if need.info != 0 {
            info.data
                .cast::<PkInfo>()
                .copy_from_nonoverlapping(source.info.as_ptr(), source.info.len());
        }
    }
    Ok(())
}
