//! Contact and viewport ownership for the currently open image.
//! Only a release on the original polygon may produce a button.
use crate::{
    gestures::{RADIUS, inside, moved},
    regions::{
        Error, Point, Region,
        controls::Zone,
        hit_prepared,
        viewport::{Lens, View},
    },
};

pub const STEP: i32 = 48;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub config: u32,
    pub asset: u32,
    pub role: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub lens: Lens,
    pub header: i32,
    pub track: i32,
    pub back: Zone,
    pub zoom: Zone,
    pub banner: Zone,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Down,
    Move,
    Up,
    Lost,
    Turn(i32),
    Restore(f64, f64, f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Sample<'a> {
    pub point: Point,
    pub event: Event,
    pub notice: bool,
    pub points: &'a [Point],
    pub regions: &'a [Region],
}
#[derive(Clone, Copy, Debug)]
struct Hold {
    origin: Point,
    start: Point,
    key: u32,
    drag: bool,
}
#[derive(Clone, Copy, Debug)]
struct Open {
    id: Identity,
    layout: Layout,
    view: View,
    held: Option<Hold>,
}
#[derive(Clone, Copy, Debug)]
struct Saved {
    origin: Point,
    zoom: f64,
}

#[derive(Default)]
pub struct Panel {
    current: Option<Open>,
    config: u32,
    newest: u32,
    saved: [Option<Saved>; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Response {
    pub view: View,
    pub center: (f64, f64),
    pub highlight: u32,
    pub button: Option<(u32, f64, f64)>,
    pub held: bool,
    pub back: bool,
    pub changed: bool,
    pub dismiss: bool,
}
fn local(p: Point) -> Point {
    Point {
        x: p.x.saturating_sub(RADIUS),
        y: p.y.saturating_sub(RADIUS),
    }
}

impl Open {
    fn response(&self) -> Response {
        Response {
            view: self.view,
            center: self.layout.lens.center(&self.view),
            highlight: self.held.map_or(0, |h| h.key),
            held: self.held.is_some(),
            button: None,
            back: false,
            changed: false,
            dismiss: false,
        }
    }
    fn hit(&self, s: Sample<'_>) -> Result<Option<(u32, f64, f64)>, Error> {
        if !inside(s.point) || s.point.y < self.layout.header {
            return Ok(None);
        }
        let p = local(s.point);
        let track = self.layout.track;
        if p.x * track.signum() >= track.abs() || (s.notice && self.layout.banner.contains(p)) {
            return Ok(None);
        }
        let (x, y) = self.layout.lens.projection(&self.view)?.original(s.point);
        Ok(hit_prepared(s.regions, s.points, x, y)?.map(|key| (key, x, y)))
    }

    fn apply(&mut self, s: Sample<'_>) -> Result<Response, Error> {
        let previous = self.view;
        let mut dismiss = false;
        let mut back = false;
        let mut button = None;
        match s.event {
            Event::Lost => self.held = None,
            Event::Restore(x, y, scale) => {
                self.view = self.layout.lens.restore(x, y, scale)?;
                self.held = None;
                dismiss = true;
            }
            Event::Turn(steps) => {
                let origin = self.view.origin;
                self.view.place(Point {
                    x: origin.x,
                    y: origin.y.saturating_sub(steps.saturating_mul(STEP)),
                });
                self.held = None;
                dismiss = true;
            }
            Event::Down => {
                self.held = if inside(s.point) {
                    Some(Hold {
                        origin: self.view.origin,
                        start: s.point,
                        key: self.hit(s)?.map_or(0, |k| k.0),
                        drag: false,
                    })
                } else {
                    None
                };
            }
            Event::Move | Event::Up => {
                if let Some(mut h) = self.held.take() {
                    h.drag |= moved(h.start, s.point);
                    let up = matches!(s.event, Event::Up);
                    if h.drag {
                        h.key = 0;
                        self.view.place(Point {
                            x: h.origin
                                .x
                                .saturating_add(s.point.x.saturating_sub(h.start.x)),
                            y: h.origin
                                .y
                                .saturating_add(s.point.y.saturating_sub(h.start.y)),
                        });
                        dismiss = true;
                    } else if up {
                        let both = |zone: Zone| {
                            zone.contains(local(h.start)) && zone.contains(local(s.point))
                        };
                        if both(self.layout.back) {
                            back = true;
                        } else if both(self.layout.zoom) {
                            let zoom = if self.view.zoom < 1.5 {
                                1.5
                            } else if self.view.zoom < 2. {
                                2.
                            } else {
                                1.
                            };
                            self.view = self.layout.lens.zoom(&self.view, zoom, zoom == 1.)?;
                        } else if h.key != 0 {
                            button = self.hit(s)?.filter(|k| k.0 == h.key);
                        }
                        dismiss = !back;
                    }
                    if !up {
                        self.held = Some(h);
                    }
                }
            }
        }
        let mut ret = self.response();
        ret.button = button;
        if let Some((key, _, _)) = button {
            ret.highlight = key;
        }
        ret.back = back;
        ret.dismiss = dismiss;
        ret.changed = previous != self.view && !matches!(s.event, Event::Restore(..));
        Ok(ret)
    }
}

impl Panel {
    pub fn open(&mut self, id: Identity, layout: Layout) -> Result<Response, Error> {
        if !(1..=4).contains(&id.role)
            || id.asset <= self.newest
            || id.config == 0
            || self.current.is_some()
            || !(1..=RADIUS as u32).contains(&layout.track.unsigned_abs())
            || !(0..RADIUS * 2).contains(&layout.header)
            || !layout.back.valid()
            || !layout.zoom.valid()
            || !layout.banner.valid()
        {
            return Err(Error::Projection);
        }
        let remembered = if self.config == id.config {
            self.saved[id.role as usize - 1]
        } else {
            None
        };
        let mut view = layout.lens.fit(remembered.map_or(1., |s| s.zoom))?;
        if let Some(last) = remembered {
            view.place(last.origin);
        }
        if self.config != id.config {
            self.saved = [None; 4];
            self.config = id.config;
        }
        self.newest = id.asset;
        let current = Open {
            id,
            layout,
            view,
            held: None,
        };
        self.current = Some(current);
        Ok(current.response())
    }

    pub fn close(&mut self, id: Identity) -> Result<(), Error> {
        let current = self.selected(id)?;
        self.saved[id.role as usize - 1] = Some(Saved {
            origin: current.view.origin,
            zoom: current.view.zoom,
        });
        self.current = None;
        Ok(())
    }

    fn selected(&self, id: Identity) -> Result<Open, Error> {
        self.current.filter(|c| c.id == id).ok_or(Error::Projection)
    }

    pub fn input(&mut self, id: Identity, s: Sample<'_>) -> Result<Response, Error> {
        let mut current = self.selected(id)?;
        let response = current.apply(s)?;
        self.current = Some(current);
        Ok(response)
    }
}

#[cfg(test)]
mod tests;
