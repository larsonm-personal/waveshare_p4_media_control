use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::{
    gestures::{Button, Edge, RADIUS, Surface},
    regions::{Point, controls::Zone},
};

fn zone(t: &PkHotspot) -> Option<Zone> {
    let p = Point { x: t.a, y: t.b };
    Some(match t.shape {
        PK_SHAPE_BUTTON if t.d == 0 => Zone::Button(p, t.c),
        PK_SHAPE_DISC if t.d == 0 => Zone::Disc(p, t.c),
        PK_SHAPE_RECTANGLE => Zone::Rectangle(p, t.c, t.d),
        PK_SHAPE_ROW => Zone::Row(p, Point { x: t.c, y: t.d }),
        PK_SHAPE_SECTOR => Zone::Sector(t.a, t.b, t.c, t.d),
        _ => return None,
    })
}

pub(super) fn step(s: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: the owner keeps both checked primitive spans alive and immutable.
    let r = unsafe { t.input::<PkTouch>() }?;
    let areas = unsafe { t.slice::<PkHotspot>(r.areas, 16) }?;
    let edge = match r.kind {
        PK_EDGE_PROBE => Edge::Probe,
        PK_EDGE_DOWN => Edge::Down,
        PK_EDGE_MOVE => Edge::Move,
        PK_EDGE_UP => Edge::Up,
        PK_EDGE_LOST => Edge::Lost,
        PK_EDGE_BROWSER => Edge::Browser,
        PK_EDGE_TURN => Edge::Turn,
        _ => return Err(PK_STATUS_INVALID),
    };
    if r.page == 0
        || r.bindings == 0
        || r.flags & !(PK_TOUCHMODE_LIST | PK_TOUCHMODE_SMOOTH | PK_TOUCHMODE_INERT) != 0
        || (r.flags & PK_TOUCHMODE_SMOOTH != 0 && r.flags & PK_TOUCHMODE_LIST == 0)
        || !(2..=8192).contains(&r.height)
        || (r.kind != PK_EDGE_TURN && r.steps != 0)
        || [r.x, r.y, r.end_x, r.end_y]
            .iter()
            .any(|v| v.unsigned_abs() > 8192)
        || areas.iter().any(|a| {
            a.flags & !(PK_TOUCHFLAG_LOCAL | PK_TOUCHFLAG_IMMEDIATE) != 0
                || !zone(a).is_some_and(Zone::valid)
        })
    {
        return Err(PK_STATUS_INVALID);
    }
    let out = t.output::<PkMotion>(size_of::<PkMotion>())?;
    let surface = Surface {
        page: r.page,
        bindings: r.bindings,
        height: r.height,
        list: r.flags & PK_TOUCHMODE_LIST != 0,
        smooth: r.flags & PK_TOUCHMODE_SMOOTH != 0,
        inert: r.flags & PK_TOUCHMODE_INERT != 0,
    };
    let pick = |p: Point| {
        let local = Point {
            x: p.x - RADIUS,
            y: p.y - RADIUS,
        };
        areas
            .iter()
            .find(|a| zone(a).is_some_and(|z| z.contains(local)))
            .map_or(Button::default(), |a| Button {
                key: a.key,
                local: a.flags & PK_TOUCHFLAG_LOCAL != 0,
                immediate: a.flags & PK_TOUCHFLAG_IMMEDIATE != 0,
            })
    };
    let m = s.contact.handle(
        surface,
        edge,
        Point { x: r.x, y: r.y },
        Point {
            x: r.end_x,
            y: r.end_y,
        },
        r.steps,
        pick,
    );
    let reply = PkMotion {
        accepted: m.accepted.into(),
        key: m.key,
        pixels: m.pixels,
        rows: m.rows,
        steps: m.steps,
        pressed: m.pressed,
    };
    // SAFETY: one complete output, checked before changing the contact.
    unsafe { out.write(reply) };
    Ok(PkReply::default())
}
