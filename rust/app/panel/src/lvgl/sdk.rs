//! The compiler checks these declarations against LVGL and the ESP BSP
//! through the generated media_sdk.h. LVGL descriptors stay in C.
use std::ffi::{c_char, c_void};
pub type Handle = *mut c_void;
unsafe extern "C" {
    pub safe fn media_lv_height(font: u32) -> i32;
    pub fn media_lv_width(font: u32, spacing: i32, text: *const c_char) -> i32;
    pub fn media_lv_glyph(font: u32, code: u32) -> bool;
    pub fn media_lv_arc_bounds(
        x: i32,
        y: i32,
        r: i32,
        width: i32,
        start: i32,
        end: i32,
        area: *mut i32,
    );
    pub fn media_lv_clip(layer: Handle, area: *mut i32);
    pub fn media_lv_set_clip(layer: Handle, x1: i32, y1: i32, x2: i32, y2: i32);
    pub fn media_lv_box(
        layer: Handle,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        corner: i32,
        fill: u32,
        edge: u32,
    );
    pub fn media_lv_arc(
        layer: Handle,
        x: i32,
        y: i32,
        r: i32,
        width: i32,
        start: i32,
        end: i32,
        color: u32,
    );
    pub fn media_lv_line(layer: Handle, x1: i32, y1: i32, x2: i32, y2: i32, width: i32, color: u32);
    pub fn media_lv_text(
        layer: Handle,
        x: i32,
        y: i32,
        w: i32,
        line: *const c_char,
        font: u32,
        color: u32,
        align: u32,
        spacing: i32,
        copy: bool,
    );
    pub fn media_lv_widget(parent: Handle, owner: Handle, x: i32, y: i32, w: i32, h: i32)
    -> Handle;
    pub fn media_lv_full(widget: Handle) -> bool;
    pub fn media_lv_invalidate(widget: Handle, x1: i32, y1: i32, x2: i32, y2: i32);
    pub fn media_lv_background(widget: Handle, color: u32);
    pub fn lv_display_get_screen_active(screen: Handle) -> Handle;
    pub fn lv_obj_delete(widget: Handle);
}
#[cfg(any(not(target_os = "espidf"), feature = "framebuffer"))]
unsafe extern "C" {
    pub fn media_lv_display(
        owner: Handle,
        width: i32,
        height: i32,
        depth: u32,
        buf: *mut u8,
        size: u32,
        full: bool,
    ) -> Handle;
    pub fn media_lv_pointer(screen: Handle) -> Handle;
    pub fn media_lv_send(pointer: Handle, x: i32, y: i32, down: bool);
    pub fn lv_init();
    pub fn lv_deinit();
    pub fn lv_display_delete(screen: Handle);
    pub fn lv_display_set_default(screen: Handle);
    pub fn lv_refr_now(screen: Handle);
    pub fn lv_indev_delete(id: Handle);
    pub fn lv_timer_handler() -> u32;
    pub fn lv_tick_inc(ms: u32);
}

// The header generator exports the same event numbers to graphics.c.
const MEDIA_LV_EVENT_DRAW: u32 = 0;
const MEDIA_LV_EVENT_DOWN: u32 = 1;
const MEDIA_LV_EVENT_MOVE: u32 = 2;
const MEDIA_LV_EVENT_UP: u32 = 3;
const MEDIA_LV_EVENT_LOST: u32 = 4;
const MEDIA_LV_EVENT_DELETE: u32 = 5;

#[unsafe(no_mangle)]
unsafe extern "C" fn media_lv_event(owner: Handle, layer: Handle, event: u32, x: i32, y: i32) {
    use super::{Edge, Owner, Point};
    // SAFETY: Widget owns the stable allocation registered with LVGL until
    // the synchronous delete callback. All access holds the display lock.
    let widget = unsafe { &*owner.cast::<Owner>() };
    let point = Point { x, y };
    match event {
        MEDIA_LV_EVENT_DELETE => widget.obj.set(std::ptr::null_mut()),
        // SAFETY: only DRAW_MAIN provides a layer, live for this call.
        MEDIA_LV_EVENT_DRAW => unsafe { widget.draw(layer, point) },
        MEDIA_LV_EVENT_DOWN => widget.contact(Edge::Down, point),
        MEDIA_LV_EVENT_MOVE => widget.contact(Edge::Move, point),
        MEDIA_LV_EVENT_UP => widget.contact(Edge::Up, point),
        MEDIA_LV_EVENT_LOST => widget.contact(Edge::Lost, Point::default()),
        _ => widget.contact(Edge::Lost, point),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_lv_flush(
    owner: Handle,
    pixels: *const u8,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    stride: u32,
) {
    // SAFETY: the display retains owner through this synchronous flush.
    // Pixels is either a band with the given stride or a null trace event.
    unsafe { super::flush(owner, pixels, x1, y1, x2, y2, stride) };
}
