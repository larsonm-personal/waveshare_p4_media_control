use crate::picture::{Invalid, MAX_TARGETS, Target};
use puck_dial::{gestures::*, model::*, regions::Point};

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Map {
    pub items: [Option<Target>; MAX_TARGETS],
    pub count: usize,
    pub scroll: Option<Scroll>,
    pub inert: bool,
}
impl Map {
    fn pick(&self, p: Point) -> Button {
        let local = Point {
            x: p.x - RADIUS,
            y: p.y - RADIUS,
        };
        for target in self.items[..self.count].iter().flatten() {
            if target.zone.contains(local) {
                return target.button;
            }
        }
        Button::default()
    }
}
/// Each pending edge retains the target revision visible at capture.
pub type Sample = ContactSample<u64>;

fn same(a: Option<&Row>, b: Option<&Row>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) if a.opens == b.opens && a.local_only == b.local_only => {
            if a.id.is_empty() && b.id.is_empty() {
                a.title == b.title && a.note == b.note
            } else {
                a.id == b.id
            }
        }
        (None, None) => true,
        _ => false,
    }
}
/// The owner publishes targets and consumes samples. An LVGL event only
/// appends to the bounded queue while the owner lock is held.
pub struct TouchSurface {
    contact: Contact,
    queue: ContactQueue<u64>,
    map: Map,
    smooth: bool,
    page: u64,
    binding: u64,
    view: View,
    screen: Screen,
    active: Scene,
    scene: Option<String>,
    restore: Restore,
    menu: MenuSource,
    title: String,
    revision: u32,
    overlay: Option<u32>,
    position: i32,
    rows: [Option<Row>; 5],
}
impl Default for TouchSurface {
    fn default() -> Self {
        Self {
            contact: Contact::default(),
            queue: ContactQueue::default(),
            map: Map::default(),
            smooth: true,
            page: 1,
            binding: 1,
            view: View::default(),
            screen: Screen::Awake,
            active: Scene::Off,
            scene: None,
            restore: Restore::Hidden,
            menu: MenuSource::Ir,
            title: String::new(),
            revision: 0,
            overlay: None,
            position: 0,
            rows: Default::default(),
        }
    }
}
impl TouchSurface {
    pub fn smooth_scroll(&mut self, enabled: bool) {
        self.smooth = enabled;
    }
    pub fn invalidate(&mut self) {
        self.page += 1;
        self.binding += 1;
        self.record(Edge::Lost, 0, 0);
    }
    /// Retire pending contacts when the meaning of a control changes
    /// without a visible change to the page.
    pub fn bindings_changed(&mut self) {
        self.binding += 1;
    }
    pub(super) fn publish(&mut self, f: &Face, m: Map) {
        let list = m.scroll.is_some();
        let heading = if f.choice_list() {
            &f.choices.title
        } else {
            &f.menu.title
        };
        let overlay = f.overlay.as_ref().map(|o| o.slot);
        if self.view != f.view
            || self.screen != f.screen
            || self.overlay != overlay
            || self.restore != f.restore
            || (list
                && (self.menu != f.menu.source
                    || &self.title != heading
                    || self.revision != f.list_revision))
        {
            self.page += 1;
            self.binding += 1;
            self.view = f.view;
            self.screen = f.screen;
            self.overlay = overlay;
            self.restore = f.restore;
            self.menu = f.menu.source;
            self.title.clone_from(heading);
            self.revision = f.list_revision;
        }
        if self.scene != f.home_scene
            || self.active != f.active
            || (list && self.position != f.list.position())
        {
            self.binding += 1;
            self.scene.clone_from(&f.home_scene);
            self.active = f.active;
            self.position = f.list.position();
        }
        if list {
            for (i, old) in self.rows.iter_mut().enumerate() {
                let next = f.visible_row(i);
                if !same(old.as_ref(), next) {
                    *old = next.cloned();
                    self.binding += 1;
                }
            }
        }
        if self.map != m {
            self.binding += 1;
            self.map = m;
        }
    }
    pub fn controls(&mut self, f: &Face) -> Result<(), Invalid> {
        self.publish(f, super::storage::plan(f, None)?);
        Ok(())
    }
    pub fn record(&mut self, edge: Edge, x: i32, y: i32) {
        self.queue.record(edge, Point { x, y }, self.binding);
    }
    pub fn waiting(&self) -> bool {
        !self.queue.is_empty()
    }
    pub fn needs_targets(&self) -> bool {
        self.queue.needs_targets()
    }
    pub fn current(&self, sample: Sample) -> bool {
        sample.binding() == self.binding
    }
    pub fn take(&mut self) -> Option<Sample> {
        let mut sample = self.queue.take()?;
        if matches!(sample.edge, Edge::Down) && !self.current(sample) {
            sample.edge = Edge::Lost;
        }
        Some(sample)
    }
    fn surface(&self) -> Surface {
        Surface {
            page: self.page,
            bindings: self.binding,
            scroll: self.map.scroll.map(|list| Scroll {
                height: list.height.max(2),
                smooth: self.smooth && list.smooth,
            }),
            inert: self.map.inert,
        }
    }
    pub fn pointer(&mut self, edge: Edge, point: Point) -> Motion {
        let edge = if bounded(point) { edge } else { Edge::Lost };
        let surface = self.surface();
        self.contact
            .pointer(surface, edge, point, |p| self.map.pick(p))
    }
    pub fn handle(&mut self, sample: Sample) -> Motion {
        self.pointer(sample.edge, sample.point)
    }
    pub fn browser(&self, start: Point, end: Point) -> Motion {
        if !bounded(start) || !bounded(end) {
            return Motion::default();
        }
        self.contact
            .browser(self.surface(), start, end, |p| self.map.pick(p))
    }
    /// A list turn retires a queued press and its highlight even when the
    /// list is already at its limit. Keep the page so a drag can continue.
    pub fn list_turned(&mut self) {
        if self.map.scroll.is_some() && !self.map.inert {
            self.bindings_changed();
        }
    }
    pub fn turn(&mut self, steps: i32) -> Motion {
        if steps != 0 {
            self.list_turned();
        }
        self.contact.turn(self.surface(), steps)
    }
    pub fn at(&self, x: i32, y: i32) -> Key {
        let p = Point { x, y };
        if inside(p) {
            self.map.pick(p).key
        } else {
            Key::None
        }
    }
}

/// Geometry checks and tools use exactly the same targets as the puck.
pub struct PageProbe(Map);
impl PageProbe {
    pub fn new(face: &Face) -> Result<Self, Invalid> {
        Ok(Self(super::storage::plan(face, None)?))
    }
    pub fn at(&self, x: i32, y: i32) -> Key {
        let p = Point { x, y };
        if inside(p) {
            self.0.pick(p).key
        } else {
            Key::None
        }
    }
}
