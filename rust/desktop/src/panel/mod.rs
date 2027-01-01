//! Windows and the capture runner share an LVGL surface. The circular
//! widget uses the same gesture recognizer and draw plan as the P4.
use super::*;
use puck_dial::model::{DisplaySave, Screen, View};
use puck_panel::Area;
use puck_panel::Edge;
use puck_panel::Point;
use puck_panel::lvgl::{self, Canvas, Runtime, Widget};
use std::{cell::RefCell, rc::Rc};
mod buttons;
mod draw;
use buttons::Buttons;
pub const WIDTH: i32 = 964;
pub const HEIGHT: i32 = 632;
pub const CX: i32 = 302;
pub const CY: i32 = 297;
const RIM: i32 = 267;
const RADIUS: i32 = 233;

pub fn on_rim(x: i32, y: i32) -> bool {
    let r = (f64::from(x) - f64::from(CX)).hypot(f64::from(y) - f64::from(CY));
    (f64::from(RADIUS)..=f64::from(RIM)).contains(&r)
}

#[derive(Default)]
pub struct Drag {
    last: Option<f64>,
    remainder: f64,
}
impl Drag {
    pub fn begin(x: i32, y: i32) -> Self {
        Self {
            last: Some(f64::from(y - CY).atan2(f64::from(x - CX))),
            remainder: 0.,
        }
    }
    pub fn update(&mut self, x: i32, y: i32) -> i32 {
        use std::f64::consts::{PI, TAU};
        let dx = f64::from(x - CX);
        let dy = f64::from(y - CY);
        if dx.hypot(dy) < f64::from(RADIUS) {
            *self = Self::default();
            return 0;
        }
        let current = dy.atan2(dx);
        if let Some(last) = self.last {
            self.remainder += (current - last + PI).rem_euclid(TAU) - PI;
        }
        self.last = Some(current);
        let steps = (self.remainder / (TAU / 60.)) as i32;
        self.remainder -= f64::from(steps) * (TAU / 60.);
        steps
    }
}

struct Panel {
    frame: Rc<Dashboard>,
    rotation: i32,
    buttons: Buttons,
    hover: Option<usize>,
}
pub struct Display<'a> {
    dial: lvgl::Display,
    back: Widget,
    panel: Rc<RefCell<Panel>>,
    screen: lvgl::Screen<'a>,
    point: Point,
}
impl<'a> Display<'a> {
    pub fn new(runtime: &'a Runtime) -> Self {
        let screen = lvgl::Screen::new(runtime, WIDTH, HEIGHT, 32, HEIGHT);
        let panel = Rc::new(RefCell::new(Panel {
            frame: Rc::default(),
            rotation: 0,
            buttons: Buttons::default(),
            hover: None,
        }));
        let mut back = screen.widget(Area::rect(0, 0, WIDTH, HEIGHT));
        let paint = panel.clone();
        back.extra(Box::new(move |canvas| draw::draw(canvas, &paint.borrow())));
        let mut dial =
            lvgl::Display::new(screen.widget(Area::FULL.offset(CX - RADIUS, CY - RADIUS)));
        // Mouse drags select whole rows on the desktop. The P4 has
        // continuous scrolling and uses the same surface in smooth mode.
        dial.surface.smooth_scroll(false);
        Self {
            dial,
            back,
            panel,
            screen,
            point: Point::default(),
        }
    }
    pub fn render(&mut self, frame: impl Into<Rc<Dashboard>>, rotation: i32) -> Rc<[u8]> {
        let frame = frame.into();
        self.screen.select();
        self.dial.show(&frame.face);
        {
            let mut panel = self.panel.borrow_mut();
            panel.buttons = Buttons::for_frame(&frame);
            panel.rotation = rotation;
            panel.frame = frame;
        }
        self.back.invalidate(Area::rect(0, 0, WIDTH, HEIGHT));
        self.screen.refresh();
        self.screen.pixels()
    }
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let mut panel = self.panel.borrow_mut();
        let hovered = buttons::at(&panel.buttons, Point { x, y }).map(|(i, _)| i);
        let changed = panel.hover != hovered;
        panel.hover = hovered;
        changed
    }
    pub fn touch(&mut self, x: i32, y: i32, down: bool) -> Tap {
        self.point = Point { x, y };
        self.screen.send(x, y, down);
        self.hover(x, y);
        let mut tap = Tap::None;
        while let Some((edge, p)) = self.back.take() {
            if matches!(edge, Edge::Down)
                && let Some((_, tool)) = buttons::at(&self.panel.borrow().buttons, p)
            {
                tap = Tap::Tool(tool);
            }
        }
        while let Some((edge, p)) = self.dial.widget.take() {
            let action = Tap::from(self.dial.surface.pointer(edge, p));
            if action != Tap::None {
                tap = action;
            }
        }
        tap
    }
    pub fn tap(&mut self, x: i32, y: i32) -> Tap {
        let press = self.touch(x, y, true);
        let release = self.touch(x, y, false);
        if press != Tap::None { press } else { release }
    }
    pub fn list_turned(&mut self) {
        self.dial.surface.list_turned();
    }
    pub fn cancel(&mut self) {
        self.dial.widget.cancel();
        self.back.cancel();
        self.touch(self.point.x, self.point.y, false);
    }
}
