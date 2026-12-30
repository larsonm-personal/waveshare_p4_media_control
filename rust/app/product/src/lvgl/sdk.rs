//! ESP-IDF bindings used only by the product's extra widgets.
pub use puck_panel::lvgl::raw::*;
use std::ffi::c_char;

#[cfg(all(target_os = "espidf", any(feature = "live", feature = "board")))]
pub(super) mod svg {
    pub const MEDIA_LV_SVG_OTHER: u32 = 0;
    pub const MEDIA_LV_SVG_ROOT: u32 = 1;
    pub const MEDIA_LV_SVG_POLYGON: u32 = 2;
    pub const MEDIA_LV_SVG_TEXT: u32 = 3;
    pub const MEDIA_LV_SVG_CONTENT: u32 = 4;
}

#[cfg(all(target_os = "espidf", any(feature = "live", feature = "board")))]
unsafe extern "C" {
    pub fn lv_svg_load_data(text: *const c_char, n: u32) -> Handle;
    pub fn lv_svg_node_delete(tree: Handle);
    pub fn lv_svg_render_create(tree: Handle) -> Handle;
    pub fn lv_svg_render_delete(svg: Handle);
    pub fn media_lv_svg_info(
        node: Handle,
        children: *mut u32,
        attrs: *mut f32,
        text: *mut *const c_char,
    ) -> u32;
    pub fn media_lv_svg_child(node: Handle, index: u32) -> Handle;
    pub fn media_lv_vector(layer: Handle, svg: Handle, x: i32, y: i32, scale: f32);
    pub fn media_lv_rows(width: i32, rows: i32, align: *mut usize) -> usize;
    pub fn media_lv_pixels(bytes: usize) -> Handle;
    pub fn heap_caps_free(pixels: Handle);
    pub fn media_lv_canvas(pixels: Handle, w: i32, h: i32) -> Handle;
    pub fn media_lv_strip(canvas: Handle, paint: Handle);
    pub fn media_lv_blit(layer: Handle, canvas: Handle, x: i32, y: i32, w: i32, h: i32);

}
#[cfg(all(target_os = "espidf", any(feature = "live", feature = "board")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_lv_paint(paint: Handle, layer: Handle) {
    // SAFETY: the strip adapter invokes this callback synchronously with
    // the caller's artwork and the canvas layer for this band only.
    unsafe { super::artwork::render(paint, layer) };
}
#[cfg(all(target_os = "espidf", feature = "timing"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_lv_trace(kind: u32, area: u32) {
    const MEDIA_LV_TRACE_DIRTY: u32 = 0;
    const MEDIA_LV_TRACE_BAND: u32 = 1;
    const MEDIA_LV_TRACE_LAST: u32 = 2;
    let label = match kind {
        MEDIA_LV_TRACE_DIRTY => "dirty",
        MEDIA_LV_TRACE_BAND => "band",
        MEDIA_LV_TRACE_LAST => "last",
        _ => return,
    };
    crate::device::timing::mark(label, area);
}
#[cfg(target_os = "espidf")]
unsafe extern "C" {
    pub fn media_lv_panel(parent: Handle, color: u32) -> Handle;
    pub fn media_lv_clear(panel: Handle, hide: bool);
    pub fn media_lv_label(
        parent: Handle,
        text: *const c_char,
        x: i32,
        y: i32,
        font: u32,
        color: u32,
        width: i32,
        height: i32,
    ) -> Handle;
    pub fn media_lv_button(
        parent: Handle,
        owner: Handle,
        id: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        radius: i32,
        bg: u32,
        pressed: u32,
    ) -> Handle;
    pub fn lv_label_set_text(label: Handle, text: *const c_char);
    pub fn media_lv_visible(widget: Handle, visible: bool);
    pub fn media_lv_boot(display: Handle);
    pub fn media_lv_input() -> bool;
}
#[cfg(target_os = "espidf")]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_lv_pressed(owner: Handle, id: usize) {
    // SAFETY: LVGL passes the owning panel's stable click mailbox
    // while holding the same lock as the panel's destructor.
    unsafe {
        super::admin::click(owner, id);
    }
}
#[cfg(target_os = "espidf")]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_lv_flushed() {
    super::admin::refreshed();
}
#[cfg(target_os = "espidf")]
unsafe extern "C" {
    pub fn lv_display_get_layer_top(display: Handle) -> Handle;
    pub fn media_lv_slot(tap: Handle, x: i32, y: i32, width: i32, height: i32, opaque: bool);
}
