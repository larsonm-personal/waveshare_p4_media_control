//! Page decisions use read-only application data, integer geometry and raw
//! labels. No display pointers, font handles, transport keys or callbacks.
use crate::gestures::RADIUS;
use crate::regions::{
    Point,
    controls::{Zone, midpoint},
};
mod controls;
mod details;
mod home;
pub use home::HomeKeys;
mod lists;
mod scenes;
mod settings;
mod viewer;

pub type Ink = u32;
#[derive(Clone, Copy, Default, Debug)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);
#[derive(Clone, Copy, Default, Debug)]
pub struct At(pub i32, pub i32, pub i32);
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Sector(pub i32, pub i32, pub i32, pub i32);
#[derive(Clone, Copy, Default, Debug)]
struct Circle(i32, i32, i32);

#[derive(Clone, Copy, Default)]
pub struct MenuRow<'a> {
    pub title: &'a str,
    pub note: &'a str,
    pub opens: bool,
    pub local: bool,
}
pub trait Rows {
    fn count(&self) -> usize;
    fn item(&self, index: usize) -> Option<MenuRow<'_>>;
}
pub struct Data<'a> {
    rows: &'a dyn Rows,
    kind: Kind,
    numbers: &'a [i32],
    labels: &'a [&'a str],
}
// Generated from the same active columns as the native writer.
include!(concat!(env!("OUT_DIR"), "/pages.rs"));

#[derive(Clone, Copy, Default)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}
#[derive(Clone, Copy)]
pub struct Font {
    pub pixels: i32,
    pub color: Ink,
    pub align: Align,
    pub spacing: i32,
    pub follows: bool,
}

fn font(pixels: i32, color: Ink) -> Font {
    Font {
        pixels,
        color,
        align: Align::Center,
        spacing: 0,
        follows: false,
    }
}
impl Font {
    fn left(self) -> Self {
        Self {
            align: Align::Left,
            ..self
        }
    }
    fn right(self) -> Self {
        Self {
            align: Align::Right,
            ..self
        }
    }
}

pub enum Draw<'a> {
    Box(Rect, i32, Ink, Option<Ink>),
    Arc(Point, i32, i32, i32, i32, Ink),
    Text(At, &'a [&'a str], Font),
    Image(Rect, i32, Ink),
    Thumb(Rect, i32, Ink),
    List(Rect, i32, i32),
    Row(usize),
}
pub trait Output {
    fn put(&mut self, item: Draw<'_>);
    fn target(&mut self, key: Key, zone: Zone, local: bool);
    fn list_mode(&mut self, height: i32, smooth: bool, inert: bool);
    fn inert(&mut self);
}

impl Rect {
    fn zone(self) -> Zone {
        Zone::Rectangle(
            Point {
                x: self.0,
                y: self.1,
            },
            self.2,
            self.3,
        )
    }
    fn bounds(self) -> Rect {
        Rect(self.0 - self.2 / 2, self.1 - self.3 / 2, self.2, self.3)
    }
}

impl At {
    fn shift(self, y: i32) -> At {
        At(self.0, self.1 + y, self.2)
    }
}

impl Sector {
    fn zone(self) -> Zone {
        Zone::Sector(self.0, self.1, self.2, self.3)
    }
    fn start(self) -> i32 {
        (271 + self.2).rem_euclid(360)
    }
    fn end(self) -> i32 {
        (269 + self.3).rem_euclid(360)
    }
    fn edge(self) -> i32 {
        self.1.min(212)
    }
    pub(crate) fn thickness(self) -> i32 {
        self.edge() - self.0 - 3
    }
    fn label(self) -> Point {
        midpoint(self.2, self.3, self.edge() - self.thickness() / 2 + 2)
    }
    pub(crate) fn tile_edge(self) -> i32 {
        self.1.min(RADIUS - 6)
    }
    pub(crate) fn tile_label(self) -> Point {
        midpoint(self.2, self.3, (self.0 + self.tile_edge()) / 2 - 5)
    }
}

impl<'a> Data<'a> {
    pub fn new(
        kind: u32,
        numbers: &'a [i32],
        labels: &'a [&'a str],
        rows: &'a dyn Rows,
    ) -> Option<Self> {
        let kind = Kind::check(kind, numbers.len(), labels.len())?;
        if numbers.iter().any(|n| n.unsigned_abs() > 0x00ff_ffff) {
            return None;
        }
        let result = Self {
            kind,
            numbers,
            labels,
            rows,
        };
        let count = match kind {
            Kind::Choices => usize::try_from(result.count()).ok()?,
            Kind::Browser => 4,
            _ => 0,
        };
        if count != rows.count() {
            return None;
        }
        match kind {
            Kind::Settings | Kind::Choices | Kind::Browser
                if !(10..=466).contains(&result.list_height())
                    || !(0..=256).contains(&result.count())
                    || !(0..=256 * 60).contains(&result.position()) =>
            {
                None
            }
            Kind::Handset
                if !(1..=465).contains(&result.header_height())
                    || !(16..=466).contains(&result.at_track().3) =>
            {
                None
            }
            _ => Some(result),
        }
    }
    fn word(&self, i: usize) -> i32 {
        self.numbers.get(i).copied().unwrap_or(0)
    }
    fn label(&self, ink: Ink) -> Font {
        font(
            match self.label_size() {
                16 => 16,
                20 => 20,
                _ => 18,
            },
            ink,
        )
    }
    fn caption(&self, ink: Ink) -> Font {
        font(
            match self.scene_size() {
                v @ (18 | 20 | 24) => v,
                _ => 22,
            },
            ink,
        )
    }
    fn corner(&self, r: i32) -> i32 {
        self.button_radius().min(r)
    }

    pub fn plan(&self, out: &mut dyn Output, controls_only: bool) {
        let p = &mut Paint(out);
        if !controls_only {
            p.circle(RADIUS, 0, None);
        }
        match self.kind {
            Kind::Home => self.home(p, controls_only),
            Kind::Favorites => self.favorites_page(p, controls_only),
            Kind::Receiver => self.receiver_page(p, controls_only),
            Kind::Observer => self.observer_page(p, controls_only),
            Kind::Playback => self.playback_page(p, controls_only),
            Kind::Step => self.step_page(p, controls_only),
            Kind::Scenes => self.scenes_page(p, controls_only),
            Kind::Remote => self.remote_page(p, controls_only),
            Kind::Keypad => self.keypad_page(p, controls_only),
            Kind::Network => self.network_page(p, controls_only),
            Kind::Browser | Kind::Choices => self.menu(p, controls_only),
            Kind::Blank => {
                if self.dark() && (self.observer().is_empty() || self.observer_settings()) {
                    p.hub(Key::Wake, RADIUS)
                }
            }
            Kind::Settings => self.settings(p, controls_only),
            Kind::Picker => self.picker(p, controls_only),
            Kind::Handset => self.handset(p, controls_only),
        }
    }
}

struct Paint<'a>(&'a mut dyn Output);
impl Paint<'_> {
    fn box_at(&mut self, r: Rect, radius: i32, fill: Ink, edge: Option<Ink>) {
        self.0.put(Draw::Box(r, radius, fill, edge));
    }
    fn circle(&mut self, r: i32, fill: Ink, edge: Option<Ink>) {
        self.box_at(Rect(-r, -r, 2 * r, 2 * r), r, fill, edge);
    }
    fn arc(&mut self, r: i32, width: i32, start: i32, end: i32, ink: Ink) {
        self.0
            .put(Draw::Arc(Point::default(), r, width, start, end, ink));
    }
    fn text(&mut self, pos: At, parts: &[&str], style: Font) {
        if pos.2 != 0 {
            self.0.put(Draw::Text(pos, parts, style));
        }
    }
    fn hit(&mut self, key: Key, zone: Zone) {
        self.0.target(
            key,
            zone,
            matches!(
                key,
                Key::SaveDisplay
                    | Key::ConfirmDefaults
                    | Key::ConnectRemote
                    | Key::UseRemote
                    | Key::ArmStep
            ),
        );
    }
    fn hub(&mut self, key: Key, r: i32) {
        self.hit(key, Zone::Disc(Point::default(), r));
    }
}

struct Decimal {
    digits: [u8; 10],
    first: usize,
}
impl Decimal {
    fn new(value: i32) -> Self {
        let mut n = value.max(0) as u32;
        let mut result = Self {
            digits: [0; 10],
            first: 10,
        };
        loop {
            result.first -= 1;
            result.digits[result.first] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                return result;
            }
        }
    }
    fn text(&self) -> &str {
        core::str::from_utf8(&self.digits[self.first..]).unwrap_or("")
    }
}
