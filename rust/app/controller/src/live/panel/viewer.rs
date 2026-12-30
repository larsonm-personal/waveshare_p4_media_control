//! Contact and viewport ownership for the currently open image.
//! Only a release on the original polygon may produce a button.
use puck_dial::{
    gestures::{ContactSample, Edge, MAX_CONTACTS, RADIUS, bounded, inside, moved},
    regions::{
        Bounds, Error, IndexedLayout, Point,
        controls::Zone,
        viewport::{Lens, View},
    },
};
use puck_policy::{
    bindings::{
        Device,
        catalog::{Available, Catalog, Map, Verb},
    },
    routing::Delivery,
};

use std::sync::Arc;

pub const STEP: i32 = 48;

/// Only the final contact in a batch contributes a visible outline.
#[derive(Clone, Copy, Debug)]
pub struct Highlight {
    pub count: usize,
    pub bounds: Bounds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub config: u32,
    pub asset: u32,
    pub device: Device,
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
pub enum Adjustment {
    Turn(i32),
    Restore(f64, f64, f64),
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    pub point: Point,
    pub edge: Edge,
    pub notice: bool,
}
#[derive(Clone, Copy, Debug)]
struct Hold {
    origin: Point,
    start: Point,
    key: Option<usize>,
    drag: bool,
}
#[derive(Clone, Copy, Debug)]
struct Open {
    id: Identity,
    layout: Layout,
    view: View,
    held: Option<Hold>,
    released: Option<usize>,
}
#[derive(Clone, Copy, Debug)]
struct Saved {
    origin: Point,
    zoom: f64,
}

// A contact transaction copies the view state. The installed geometry
// remains pinned to its asset until the owner closes it.
struct Mounted {
    state: Open,
    geometry: Arc<IndexedLayout>,
}

#[derive(Default)]
pub struct Panel {
    current: Option<Mounted>,
    maps: Catalog,
    newest: u32,
    saved: [Option<Saved>; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Response {
    pub id: Identity,
    pub view: View,
    pub center: (f64, f64),
    pub highlight: Option<usize>,
    pub button: Option<usize>,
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

#[derive(Default)]
struct Changes {
    back: bool,
    changed: bool,
    dismiss: bool,
}

impl Open {
    fn response(&self, changes: Changes) -> Response {
        Response {
            id: self.id,
            view: self.view,
            center: self.layout.lens.center(&self.view),
            highlight: self.released.or(self.held.and_then(|h| h.key)),
            held: self.held.is_some(),
            button: self.released,
            back: changes.back,
            changed: changes.changed,
            dismiss: changes.dismiss,
        }
    }
    fn hit(&self, s: Sample, geometry: &IndexedLayout) -> Result<Option<usize>, Error> {
        if !inside(s.point) || s.point.y < self.layout.header {
            return Ok(None);
        }
        let p = local(s.point);
        let track = self.layout.track;
        if p.x * track.signum() >= track.abs() || (s.notice && self.layout.banner.contains(p)) {
            return Ok(None);
        }
        let (x, y) = self.layout.lens.projection(&self.view)?.original(s.point);
        Ok(geometry.hit_index(x, y))
    }

    fn apply(
        &mut self,
        s: Sample,
        geometry: &IndexedLayout,
        changes: &mut Changes,
    ) -> Result<(), Error> {
        let previous = self.view;
        let mut dismiss = false;
        let mut back = false;
        let mut button = None;
        match s.edge {
            Edge::Lost => self.held = None,
            Edge::Down => {
                self.held = if inside(s.point) {
                    Some(Hold {
                        origin: self.view.origin,
                        start: s.point,
                        key: self.hit(s, geometry)?,
                        drag: false,
                    })
                } else {
                    None
                };
            }
            Edge::Move | Edge::Up => {
                if let Some(mut h) = self.held.take() {
                    h.drag |= moved(h.start, s.point);
                    let up = matches!(s.edge, Edge::Up);
                    if h.drag {
                        h.key = None;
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
                        } else if let Some(key) = h.key {
                            button = self.hit(s, geometry)?.filter(|k| *k == key);
                        }
                        dismiss = !back;
                    }
                    if !up {
                        self.held = Some(h);
                    }
                }
            }
        }
        self.released = button;
        changes.back |= back;
        changes.dismiss |= dismiss;
        changes.changed |= previous != self.view;
        Ok(())
    }
}

impl Panel {
    pub fn configure(&mut self, offered: [bool; Device::ALL.len()]) -> Option<u32> {
        if self.current.is_some() {
            return None;
        }
        let config = self.maps.configure(offered)?;
        self.saved = [None; 4];
        Some(config)
    }

    pub fn install(&mut self, config: u32, map: Map) -> bool {
        self.current.is_none() && self.maps.install(config, map)
    }

    pub fn maps(&self) -> &Catalog {
        &self.maps
    }

    // The owner consumes a release at most once, during this display tick.
    // A revoked permission or changed role consumes and drops the press too.
    fn take(&mut self, id: Identity) -> Option<usize> {
        let open = &mut self.current.as_mut()?.state;
        if open.id.config != id.config || open.id.asset != id.asset {
            return None;
        }
        open.released.take().filter(|_| open.id.device == id.device)
    }

    /// Spend the current release even if permission disappeared, the role
    /// changed, or a different button was requested. An older asset has
    /// no authority to consume the new picture's release.
    pub fn release(
        &mut self,
        id: Identity,
        index: usize,
        available: Option<Available>,
        busy: bool,
    ) -> Option<(Verb, Delivery)> {
        if self.take(id)? != index {
            return None;
        }
        self.maps
            .resolve(id.config, id.device, index, available?, busy)
    }

    // Allocate an asset only when the owner has prepared a valid picture.
    pub fn open(
        &mut self,
        config: u32,
        role: Device,
        layout: Layout,
        geometry: Arc<IndexedLayout>,
    ) -> Result<Response, Error> {
        if self.maps.count(config, role) != Some(geometry.region_count())
            || self.current.is_some()
            || !(1..=RADIUS as u32).contains(&layout.track.unsigned_abs())
            || !(0..RADIUS * 2).contains(&layout.header)
            || !layout.back.valid()
            || !layout.zoom.valid()
            || !layout.banner.valid()
        {
            return Err(Error::Projection);
        }
        let id = Identity {
            config,
            device: role,
            asset: self.newest.checked_add(1).ok_or(Error::Projection)?,
        };
        let remembered = self.saved[role.index()];
        let mut view = layout.lens.fit(remembered.map_or(1., |s| s.zoom))?;
        if let Some(last) = remembered {
            view.place(last.origin);
        }
        self.newest = id.asset;
        let current = Open {
            id,
            layout,
            view,
            held: None,
            released: None,
        };
        self.current = Some(Mounted {
            state: current,
            geometry,
        });
        Ok(current.response(Changes::default()))
    }

    pub fn close(&mut self, id: Identity) -> Result<(), Error> {
        let current = self.selected(id)?.state;
        self.saved[id.device.index()] = Some(Saved {
            origin: current.view.origin,
            zoom: current.view.zoom,
        });
        self.current = None;
        Ok(())
    }

    fn selected(&mut self, id: Identity) -> Result<&mut Mounted, Error> {
        self.current
            .as_mut()
            .filter(|m| m.state.id == id)
            .ok_or(Error::Projection)
    }

    /// Apply every edge in order to a local copy. A bad last edge, stale
    /// identity or short outline cannot consume a held key. A drag and
    /// reversal within one display tick must still suppress a release.
    pub fn contacts(
        &mut self,
        id: Identity,
        notice: bool,
        edges: &[ContactSample],
        outline: &mut [Point],
    ) -> Result<(Response, Option<Highlight>), Error> {
        let mounted = self.selected(id)?;
        let mut current = mounted.state;
        if !(1..=MAX_CONTACTS).contains(&edges.len()) {
            return Err(Error::Projection);
        }
        let mut changes = Changes::default();
        for sample in edges {
            if !bounded(sample.point) {
                return Err(Error::Projection);
            }
            current.apply(
                Sample {
                    edge: sample.edge,
                    point: sample.point,
                    notice: notice && !changes.dismiss,
                },
                &mounted.geometry,
                &mut changes,
            )?;
        }
        // A close in this batch cannot authorize a subsequent command.
        if changes.back {
            current.released = None;
            current.held = None;
        }
        let r = current.response(changes);
        let mark = if let Some(index) = r.highlight {
            let polygon = mounted.geometry.polygon(index).ok_or(Error::Offsets)?;
            let projection = current.layout.lens.projection(&r.view)?;
            let dst = outline.get_mut(..polygon.len()).ok_or(Error::Count)?;
            let bounds = projection.outline(polygon, |points, bounds| {
                dst.copy_from_slice(points);
                bounds
            })?;
            Some(Highlight {
                count: polygon.len(),
                bounds,
            })
        } else {
            None
        };
        mounted.state = current;
        Ok((r, mark))
    }

    /// Restoring a saved position or using the dial cancels any press.
    /// A restore must not immediately trigger another settings write.
    pub fn adjust(&mut self, id: Identity, adjustment: Adjustment) -> Result<Response, Error> {
        let mounted = self.selected(id)?;
        let state = &mut mounted.state;
        let changed = match adjustment {
            Adjustment::Restore(x, y, scale) => {
                state.view = state.layout.lens.restore(x, y, scale)?;
                false
            }
            Adjustment::Turn(steps) => {
                let previous = state.view;
                let origin = previous.origin;
                state.view.place(Point {
                    x: origin.x,
                    y: origin.y.saturating_sub(steps.saturating_mul(STEP)),
                });
                previous != state.view
            }
        };
        state.held = None;
        state.released = None;
        Ok(state.response(Changes {
            changed,
            dismiss: true,
            back: false,
        }))
    }
}

#[cfg(test)]
mod tests;
