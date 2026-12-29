//! The owner supplies immutable contiguous geometry, including the exclusive
//! end of each ring. Only the validation operation performs pairwise checks.
use super::{abi::*, transfer::Transfer};
use core::mem::{align_of, offset_of, size_of, size_of_val};
use puck_policy::regions::{
    Layout, MAX_REGIONS, MAX_VERTICES, Point, Projection, Region, hit_prepared,
};

// Borrow the generated two-word records directly. Both leaf types are
// repr(C) pairs of integers. Every bit pattern is valid.
const _: () = {
    assert!(size_of::<PkPoint>() == size_of::<Point>());
    assert!(align_of::<PkPoint>() == align_of::<Point>());
    assert!(offset_of!(PkPoint, x) == offset_of!(Point, x));
    assert!(offset_of!(PkPoint, y) == offset_of!(Point, y));
    assert!(size_of::<PkRegion>() == size_of::<Region>());
    assert!(align_of::<PkRegion>() == align_of::<Region>());
    assert!(offset_of!(PkRegion, id) == offset_of!(Region, id));
    assert!(offset_of!(PkRegion, end) == offset_of!(Region, end));
};

pub(super) fn query(t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    let invalid = PK_STATUS_INVALID;
    if t.batch.kind == PK_EVENT_OUTLINE {
        // SAFETY: one generated outline, initialized point span, no aliases.
        let request = unsafe { t.input::<PkOutline>() }?;
        let points = unsafe { t.slice::<Point>(request.points, MAX_VERTICES) }?;
        if points.len() < 3 {
            return Err(invalid);
        }
        let origin = Point {
            x: request.origin.x,
            y: request.origin.y,
        };
        let projection =
            Projection::new(origin, request.width, request.pixels).map_err(|_| invalid)?;
        let output = t.output::<Point>(size_of_val(points))?;
        // Finish checking all arithmetic before publishing any coordinates.
        let mut projected = [Point::default(); MAX_VERTICES];
        for (dst, &point) in projected.iter_mut().zip(points) {
            *dst = projection.project(point).map_err(|_| invalid)?;
        }
        // SAFETY: the output spans exactly this many points and is disjoint.
        unsafe { output.copy_from_nonoverlapping(projected.as_ptr(), points.len()) }
    } else {
        // SAFETY: immutable generated records are pinned by the native owner.
        let request = unsafe { t.input::<PkGeometry>() }?;
        let points = unsafe { t.slice::<Point>(request.points, MAX_VERTICES * MAX_REGIONS) }?;
        let regions = unsafe { t.slice::<Region>(request.regions, MAX_REGIONS) }?;
        let output = t.output::<PkArea>(size_of::<PkArea>())?;
        let result = if t.batch.kind == PK_EVENT_REGIONS {
            if request.x != 0 || request.y != 0 {
                return Err(invalid);
            }
            let b = Layout::new(request.width, request.height, regions, points)
                .map_err(|_| invalid)?
                .bounds();
            PkArea {
                left: b.left,
                top: b.top,
                right: b.right,
                bottom: b.bottom,
                smallest: b.smallest_span,
                hit: 0,
            }
        } else {
            if request.width != 0 || request.height != 0 {
                return Err(invalid);
            }
            let x = f64::from_bits(request.x);
            let y = f64::from_bits(request.y);
            if !x.is_finite() || !y.is_finite() {
                return Err(invalid);
            }
            let hit = hit_prepared(regions, points, x, y).map_err(|_| invalid)?;
            PkArea {
                hit: hit.unwrap_or(0),
                ..PkArea::default()
            }
        };
        // SAFETY: one validated, caller-owned record. No partial writes.
        unsafe { output.write(result) }
    }
    Ok(PkReply::default())
}
