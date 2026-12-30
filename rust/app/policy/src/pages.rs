//! Build the visible page and its touch targets from the same face.
use crate::gestures::RADIUS;
use crate::model::{self, At, Circle, Face, Key, Rect, Screen, Sector, View};
use crate::regions::{
    Point,
    controls::{Zone, midpoint},
};
use std::num::NonZeroU16;

mod controls;
mod details;
pub mod glyphs;
mod home;
mod lists;
mod network;
mod ring;
mod scenes;
mod settings;
mod viewer;

type Ink = u32;

struct Page<'a> {
    face: &'a Face,
    theme: &'a model::Theme,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Font {
    pub color: u32,
    pub pixels: u8,
    pub spacing: i8,
    pub align: Align,
}

impl Font {
    pub fn new(pixels: u8, color: u32) -> Self {
        Font {
            pixels,
            color,
            align: Align::Center,
            spacing: 0,
        }
    }
    pub fn left(self) -> Self {
        Self {
            align: Align::Left,
            ..self
        }
    }
    pub fn right(self) -> Self {
        Self {
            align: Align::Right,
            ..self
        }
    }
}

pub(crate) enum Draw<'a> {
    Box(Rect, i32, Ink, Option<Ink>),
    Arc(Point, i32, i32, i32, i32, Ink),
    Text(At, &'a [&'a str], Font, Option<NonZeroU16>),
    Image(Rect, u32, Ink),
    Thumb(Rect, i32, Ink),
    List(Rect, i32, i32),
    Row(usize),
}
pub(crate) trait Output {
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

impl Page<'_> {
    fn navigation_bar(&self, p: &mut Paint<'_>, b: Rect, caption: &[&str]) {
        p.box_at(
            b.bounds(),
            self.corner(b.3 / 2),
            self.theme.highlight.unwrap_or(0x102c2d),
            Some(self.theme.border.unwrap_or(0x37716b)),
        );
        p.text(
            At(b.0, b.1, b.2 - 12),
            caption,
            self.label(self.theme.accent),
        );
    }

    fn label(&self, ink: Ink) -> Font {
        Font::new(
            match self.theme.label_size {
                16 => 16,
                20 => 20,
                _ => 18,
            },
            ink,
        )
    }
    fn caption(&self, ink: Ink) -> Font {
        Font::new(
            match self.theme.scene_size {
                v @ (18 | 20 | 24) => v as u8,
                _ => 22,
            },
            ink,
        )
    }
    fn corner(&self, r: i32) -> i32 {
        self.theme.button_radius.min(r)
    }
}

pub(crate) fn plan(face: &Face, out: &mut dyn Output, controls_only: bool) {
    let page = Page {
        face,
        theme: &face.settings.theme,
    };
    let p = &mut Paint(out);
    if !controls_only {
        p.circle(RADIUS, 0, None);
    }
    if face.screen != Screen::Awake {
        if face.screen == Screen::Dark && (!face.read_only() || face.observer_settings) {
            p.hub(Key::Wake, RADIUS);
        }
    } else if let Some(overlay) = &face.overlay {
        if overlay.title.is_empty() && overlay.slot == 0 {
            page.picker(p, controls_only, overlay);
        } else {
            page.handset(p, controls_only, overlay);
        }
    } else if face.view == View::Network
        && let Some(info) = &face.network
    {
        page.network_page(p, controls_only, info);
    } else if face.choice_list()
        || (!face.read_only() && matches!(face.view, View::Browser | View::Switches))
    {
        page.menu(p, controls_only);
    } else if face.view == View::Settings && (!face.read_only() || face.observer_settings) {
        page.settings(p, controls_only);
    } else if face.read_only() {
        if face.view == View::Playback {
            page.playback_page(p, controls_only);
        } else {
            page.observer_page(p, controls_only);
        }
    } else {
        match face.view {
            View::Favorites => page.favorites_page(p, controls_only),
            View::Scenes => page.scenes_page(p, controls_only),
            View::Step => page.step_page(p, controls_only),
            View::Remote => page.remote_page(p, controls_only),
            View::Keypad => page.keypad_page(p, controls_only),
            _ if face.volume_only => page.receiver_page(p, controls_only),
            _ => page.home(p, controls_only),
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
            self.0.put(Draw::Text(pos, parts, style, None));
        }
    }
    fn after_label(&mut self, pos: At, parts: &[&str], style: Font) {
        self.0
            .put(Draw::Text(pos, parts, style, Some(NonZeroU16::MIN)));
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
