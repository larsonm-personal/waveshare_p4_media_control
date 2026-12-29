use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::{
    gestures::RADIUS,
    regions::{
        Bounds, MAX_REGIONS, MAX_VERTICES, Point, Region,
        controls::Zone,
        viewport::{Aperture, Lens},
    },
    viewer::{Event, Identity, Layout, Response, STEP, Sample},
};

fn build(l: &PkLens) -> Result<Layout, u32> {
    let rect = |r: PkRect| Zone::Rectangle(Point { x: r.x, y: r.y }, r.width, r.height);
    let a = l.area;
    let bounds = Bounds {
        left: a.left,
        top: a.top,
        right: a.right,
        bottom: a.bottom,
        smallest_span: a.smallest,
    };
    let size = Point {
        x: l.width,
        y: l.height,
    };
    let display = Aperture {
        radius: RADIUS,
        header: l.header,
        side: l.track.saturating_abs(),
        margin: 12,
    };
    let lens = Lens::new(bounds, size, display, l.target).map_err(|_| PK_STATUS_INVALID)?;
    let banner = l.notice;
    let pos = Point {
        x: banner.x,
        y: banner.y,
    };
    if !rect(banner).valid() {
        return Err(PK_STATUS_INVALID);
    }
    // The toast owns its outer edge. The two header buttons do not.
    let banner = Zone::Rectangle(pos, banner.width + 2, banner.height + 2);
    Ok(Layout {
        lens,
        header: l.header,
        track: l.track,
        back: rect(l.back),
        zoom: rect(l.zoom),
        banner,
    })
}

fn result(r: Response) -> PkView {
    let v = r.view;
    let (button, x, y) = r.button.unwrap_or_default();
    PkView {
        scale: v.zoom.to_bits(),
        cx: r.center.0.to_bits(),
        cy: r.center.1.to_bits(),
        x: x.to_bits(),
        y: y.to_bits(),
        left: v.origin.x,
        top: v.origin.y,
        width: v.size.x,
        height: v.size.y,
        min_x: v.min.x,
        max_x: v.max.x,
        min_y: v.min.y,
        max_y: v.max.y,
        step: STEP,
        highlight: r.highlight,
        button,
        flags: (u32::from(r.back) * PK_VFLAG_BACK)
            | (u32::from(r.held) * PK_VFLAG_HELD)
            | (u32::from(r.changed) * PK_VFLAG_CHANGED)
            | (u32::from(r.dismiss) * PK_VFLAG_DISMISS),
    }
}

pub(super) fn step(s: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: the owner lends generated headers and immutable geometry for
    // this call. Geometry layout is checked at compile time in geometry.rs.
    let r = unsafe { t.input::<PkViewer>() }?;
    let spec = unsafe { t.slice::<PkLens>(r.spec, 1) }?;
    let points = unsafe { t.slice::<Point>(r.points, MAX_VERTICES * MAX_REGIONS) }?;
    let regions = unsafe { t.slice::<Region>(r.regions, MAX_REGIONS) }?;
    let out = t.output::<PkView>(size_of::<PkView>())?;
    let point = Point { x: r.x, y: r.y };
    let hit = matches!(r.kind, PK_VIEWER_DOWN | PK_VIEWER_UP);
    if r.notice > 1
        || r.x.unsigned_abs().max(r.y.unsigned_abs()) > 8192
        || (r.kind != PK_VIEWER_TURN && r.steps != 0)
        || (r.kind != PK_VIEWER_RESTORE && (r.scale | r.cx | r.cy) != 0)
        || (r.kind == PK_VIEWER_OPEN) != (spec.len() == 1)
        || hit == points.is_empty()
        || hit == regions.is_empty()
        || (hit
            && regions
                .iter()
                .enumerate()
                .any(|(i, k)| k.id != i as u32 + 1))
    {
        return Err(PK_STATUS_INVALID);
    }
    let id = Identity {
        config: r.config,
        asset: r.asset,
        role: r.role,
    };
    let value = match r.kind {
        PK_VIEWER_OPEN => s.viewer.open(id, build(&spec[0])?).map(result),
        PK_VIEWER_CLOSE => s.viewer.close(id).map(|()| PkView::default()),
        _ => {
            let event = match r.kind {
                PK_VIEWER_DOWN => Event::Down,
                PK_VIEWER_UP => Event::Up,
                PK_VIEWER_MOVE => Event::Move,
                PK_VIEWER_LOST => Event::Lost,
                PK_VIEWER_TURN => Event::Turn(r.steps),
                PK_VIEWER_RESTORE => Event::Restore(
                    f64::from_bits(r.cx),
                    f64::from_bits(r.cy),
                    f64::from_bits(r.scale),
                ),
                _ => return Err(PK_STATUS_INVALID),
            };
            s.viewer
                .input(
                    id,
                    Sample {
                        event,
                        point,
                        notice: r.notice != 0,
                        points,
                        regions,
                    },
                )
                .map(result)
        }
    }
    .map_err(|_| PK_STATUS_INVALID)?;
    // SAFETY: disjoint complete output checked before any state change.
    unsafe { out.write(value) };
    Ok(PkReply::default())
}
