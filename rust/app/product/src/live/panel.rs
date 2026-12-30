//! Owner of the handset session. Installation establishes a catalog,
//! touch processing consumes one release, and overlay changes stay local.
mod catalog;
mod overlay;
mod positions;
use super::{Effects, Position};
use crate::{
    display::{Edge, Point},
    prelude::*,
};
pub use catalog::{Emitter, Handset, InstalledMap, Loader, reason};
pub use overlay::Art;
use overlay::{Frame, Open};
pub use positions::{HandsetViews, Positions};
use puck_policy::{
    bindings::{Device, catalog::Verb},
    gestures::ContactQueue,
    model::{Face, Key},
    routing::Delivery,
    viewer::{Adjustment, Highlight, Identity, Panel, Response},
};
use std::rc::Rc;

pub struct Press {
    pub device: Device,
    pub index: usize,
    pub verb: Verb,
    pub via: Delivery,
}
#[derive(Default)]
pub struct Remotes {
    last: Frame,
    load: Option<Loader>,
    panel: Panel,
    catalog: [Option<InstalledMap>; Device::ALL.len()],
    pub available: [bool; Device::ALL.len()],
    current: Option<Open>,
    config: u32,
    requested: Key,
    changed: bool,
    notice: String,
    outline: Vec<Point>,
    mark: Option<Highlight>,
    queue: ContactQueue,
}
impl Remotes {
    pub fn new(load: Option<Loader>) -> Self {
        Self {
            load,
            ..Default::default()
        }
    }
    pub fn request(&mut self, k: Key) {
        if matches!(k, Key::PageBack | Key::FullRemote)
            || k.handset_slot().is_some_and(|i| self.available[i])
        {
            self.requested = k;
        }
    }
    pub fn viewing(&self) -> bool {
        self.current.is_some()
    }
    pub fn role(&self) -> &'static str {
        self.current
            .as_ref()
            .map_or("", |c| c.response.id.device.role())
    }
    pub fn art(&self) -> Option<Rc<Art>> {
        self.current.as_ref().map(|c| c.art.clone())
    }
    pub fn marked(&self) -> bool {
        self.mark.is_some()
    }
    pub fn held(&self) -> bool {
        self.current.as_ref().is_some_and(|c| c.response.held)
    }
    pub fn waiting(&self) -> bool {
        !self.queue.is_empty()
    }
    fn id(&self) -> Option<Identity> {
        Some(self.current.as_ref()?.response.id)
    }
    pub fn close(&mut self, f: &mut Face) {
        if let Some(id) = self.id() {
            let _ = self.panel.close(id);
        }
        self.last = Frame::default();
        f.overlay = None;
        self.current = None;
        self.changed = false;
        self.requested = Key::None;
        self.mark = None;
        self.queue.clear();
        self.notice.clear();
    }
    fn apply(&mut self, response: Response) {
        self.changed |= response.changed;
        if response.dismiss {
            self.notice.clear();
        }
        if response.back {
            self.request(Key::PageBack);
        }
        if response.highlight.is_none() {
            self.mark = None;
        }
        if let Some(c) = &mut self.current {
            c.response = response;
        }
    }
    pub fn turn(&mut self, steps: i32) {
        if let Some(id) = self.id()
            && let Ok(r) = self.panel.adjust(id, Adjustment::Turn(steps))
        {
            self.apply(r);
        }
    }
    pub fn pointer(&mut self, edge: Edge, point: Point) {
        self.queue.push(edge, point);
    }
    pub fn process(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        if let Some(id) = self.id()
            && let Ok((r, mark)) = self.panel.contacts(
                id,
                !self.notice.is_empty(),
                self.queue.batch(),
                &mut self.outline,
            )
        {
            self.mark = mark;
            self.apply(r);
        }
        self.queue.clear();
    }
    pub fn take(&mut self, observed: &str, api: Option<&Json>, busy: bool) -> Option<Press> {
        let id = self.id()?;
        let role = id.device.role();
        let index = self.current.as_mut()?.response.button.take()?;
        // Always hand the release back to the viewer. A stale observation
        // must consume the permission even if we cannot resolve the button.
        let mut offer = None;
        let mut blocked = busy;
        if observed == role
            && let Some(api) = api
            && let Some(map) = self.installed_device(id.device)
            && let Some(button) = map.record.profile.buttons.get(index)
        {
            let facts = catalog::facts(api, role, &button.value);
            blocked |= facts.is_none();
            offer = Some(facts.unwrap_or_default());
        }
        let Some((verb, via)) = self.panel.release(id, index, offer, blocked) else {
            self.feedback("Room busy");
            return None;
        };
        Some(Press {
            device: id.device,
            index,
            verb,
            via,
        })
    }
    pub fn feedback(&mut self, message: &str) {
        self.notice.clear();
        self.notice.push_str(message);
        if self.notice.is_empty() && !self.held() {
            self.mark = None;
        }
    }
    pub fn position(&mut self, out: &mut Effects) {
        if let Some(c) = &self.current
            && std::mem::take(&mut self.changed)
        {
            let (x, y) = c.response.center;
            out.position = Some(Position {
                scale: c.response.view.zoom,
                x,
                y,
            });
        }
    }
}
