//! On-screen replay. The LVGL task and the owner serialize access via
//! the display lock. Desktop checks use the same draw descriptors.
mod paint;
mod sdk;
use crate::{Area, Edge, PanelFrame, Point, Presenter};
pub use paint::{Canvas, Metrics};
use puck_dial::gestures::ContactQueue;
mod control;
pub use control::Display;
pub mod raw {
    pub use super::paint::retained_label;
    pub use super::sdk::{
        Handle, lv_display_get_screen_active, lv_obj_delete, media_lv_background, media_lv_clip,
    };
}
use sdk::*;
use std::{
    cell::{Cell, RefCell},
    ptr,
    rc::Rc,
};
#[cfg(any(not(target_os = "espidf"), feature = "framebuffer"))]
mod screen;
#[cfg(any(not(target_os = "espidf"), feature = "framebuffer"))]
use screen::flush;
#[cfg(any(not(target_os = "espidf"), feature = "framebuffer"))]
pub use screen::*;
#[cfg(all(target_os = "espidf", not(feature = "framebuffer")))]
unsafe fn flush(_: Handle, _: *const u8, _: i32, _: i32, _: i32, _: i32, _: u32) {}

/// Resources are owned by the caller. The widget only asks for the version
/// recorded in the draw list and only during a synchronous draw event.
pub trait Artwork {
    /// # Safety
    /// The caller must supply a valid LVGL layer for the current draw.
    unsafe fn draw(&self, layer: raw::Handle, x: i32, y: i32, width: i32);
}
#[derive(Default)]
struct Resources {
    artwork: Option<(u32, Rc<dyn Artwork>)>,
    labels: crate::Fitter,
    #[cfg(not(target_os = "espidf"))]
    image: Option<fn(&mut Canvas<'_>, Point, i32)>,
}
pub type Paint = Box<dyn FnMut(&mut Canvas<'_>)>;
struct Owner {
    obj: Cell<Handle>,
    frame: RefCell<Option<PanelFrame>>,
    cull: Cell<bool>,
    resources: RefCell<Resources>,
    extra: RefCell<Option<Paint>>,
    cue: Cell<Option<(Point, u32)>>,
    touch: Cell<Option<Point>>,
    input: RefCell<ContactQueue>,
    notify: Option<Box<dyn Fn(Edge)>>,
}
impl Owner {
    /// The display lock pins the layer for this DRAW_MAIN callback.
    unsafe fn draw(&self, layer: Handle, origin: Point) {
        let mut resources = self.resources.borrow_mut();
        // SAFETY: the canvas cannot outlive this callback or its layer.
        let mut canvas = unsafe { Canvas::new(layer, origin.x, origin.y, &mut resources) };
        if let Some(frame) = self.frame.borrow().as_ref() {
            canvas.panel(frame, self.cull.get());
        }
        if let Some(extra) = self.extra.borrow_mut().as_mut() {
            extra(&mut canvas);
        }
        if let Some((p, accent)) = self.cue.get() {
            canvas.arc(p, 39, 5, 0, 360, 0x0a1219);
            canvas.arc(p, 38, 3, 0, 360, accent);
        }
    }

    fn contact(&self, edge: Edge, point: Point) {
        if edge == Edge::Move && self.touch.get() == Some(point) {
            return;
        }
        self.touch
            .set(matches!(edge, Edge::Down | Edge::Move).then_some(point));
        let queued = self.input.borrow_mut().push(edge, point);
        // Release the queue borrow before waking the controller.
        if let (Some(notify), Some(edge)) = (&self.notify, queued) {
            notify(edge);
        }
    }
}

pub struct Widget(Rc<Owner>);
impl Widget {
    /// # Safety
    /// Parent is a live LVGL object. The caller holds the graphics lock
    /// while creating, updating or dropping the widget. No other callback
    /// may replace the widget's fitted lines or the artwork while
    /// LVGL has outstanding draw tasks for this refresh.
    pub unsafe fn create(parent: Handle, area: Area, notify: Option<Box<dyn Fn(Edge)>>) -> Self {
        let owner = Rc::new(Owner {
            obj: Cell::new(ptr::null_mut()),
            frame: RefCell::default(),
            cull: Cell::new(true),
            resources: RefCell::default(),
            extra: RefCell::default(),
            cue: Cell::new(None),
            touch: Cell::new(None),
            input: RefCell::default(),
            notify,
        });
        let addr = Rc::as_ptr(&owner).cast_mut().cast();
        // SAFETY: see create's contract. Moving the widget keeps its callback address stable.
        let obj = unsafe {
            media_lv_widget(
                parent,
                addr,
                area.x1,
                area.y1,
                area.x2 - area.x1 + 1,
                area.y2 - area.y1 + 1,
            )
        };
        assert!(!obj.is_null());
        owner.obj.set(obj);
        Self(owner)
    }
    /// Pin this exact set of lines for the next refresh. The drawing
    /// callback never reaches back into the mutable presenter.
    pub fn set_frame(&mut self, presenter: &Presenter) {
        *self.0.frame.borrow_mut() = presenter.panel();
    }
    #[cfg(not(target_os = "espidf"))]
    pub fn set_culling(&self, cull: bool) {
        self.0.cull.set(cull);
    }
    #[cfg(not(target_os = "espidf"))]
    pub fn custom_image(&mut self, paint: fn(&mut Canvas<'_>, Point, i32)) {
        self.0.resources.borrow_mut().image = Some(paint);
    }
    pub fn extra(&mut self, paint: Paint) {
        *self.0.extra.borrow_mut() = Some(paint);
    }
    pub fn art(&mut self, art: Option<(u32, Rc<dyn Artwork>)>) {
        self.0.resources.borrow_mut().artwork = art;
    }
    pub fn invalidate(&self, a: Area) {
        let obj = self.0.obj.get();
        if !obj.is_null() {
            // SAFETY: object lifetime ends with the delete event.
            unsafe {
                media_lv_invalidate(obj, a.x1, a.y1, a.x2, a.y2);
            }
        }
    }
    pub fn redraw(&self) {
        self.invalidate(Area::FULL);
    }
    pub fn touching(&self) -> bool {
        self.0.touch.get().is_some()
    }
    pub fn waiting(&self) -> bool {
        !self.0.input.borrow().is_empty()
    }
    pub fn take(&self) -> Option<(Edge, Point)> {
        self.0.input.borrow_mut().take().map(|s| (s.edge, s.point))
    }
    pub fn cancel(&self) {
        self.0.touch.set(None);
        self.0.input.borrow_mut().push(Edge::Lost, Point::default());
    }
    pub fn publish(
        &mut self,
        presenter: &Presenter,
        damage: &mut Vec<Area>,
        cue: Option<(Point, u32)>,
    ) {
        self.set_frame(presenter);
        self.0.cue.set(cue);
        let obj = self.0.obj.get();
        // SAFETY: only query a widget that has not received LV_EVENT_DELETE.
        if !damage.is_empty() && !obj.is_null() && unsafe { media_lv_full(obj) } {
            self.redraw();
            damage.clear();
        } else {
            for area in damage.drain(..) {
                self.invalidate(area);
            }
        }
    }
}
impl Drop for Widget {
    fn drop(&mut self) {
        let obj = self.0.obj.get();
        if !obj.is_null() {
            // SAFETY: LV_EVENT_DELETE runs before the last owner is released.
            unsafe {
                lv_obj_delete(obj);
            }
        }
    }
}
