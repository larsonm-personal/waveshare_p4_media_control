use super::{Resources, sdk::*};
use crate::picture::{Artwork, Font, Image, Stroke};
use crate::{Area, Drawing, Fonts, Point};
use puck_dial::model::{At, Rect};
use std::ffi::CStr;

pub struct Metrics;
fn bounds([x1, y1, x2, y2]: [i32; 4]) -> Area {
    Area { x1, y1, x2, y2 }
}
impl Fonts for Metrics {
    fn height(&self, font: u32) -> i32 {
        media_lv_height(font)
    }
    fn width(&self, font: u32, spacing: i32, line: &CStr) -> i32 {
        // SAFETY: LVGL uses a static font and measures the terminated
        // line without retaining its address.
        unsafe { media_lv_width(font, spacing, line.as_ptr()) }
    }
    fn supports(&self, font: u32, ch: char) -> bool {
        // SAFETY: the adapter selects a static font and supplies its
        // own glyph descriptor for this Unicode scalar.
        unsafe { media_lv_glyph(font, ch as u32) }
    }
    fn arc_bounds(&self, At(x, y, radius): At, stroke: Stroke) -> Area {
        let mut out = [0; 4];
        // SAFETY: bounds fills four coordinates in the supplied array.
        unsafe {
            media_lv_arc_bounds(
                x,
                y,
                radius,
                stroke.thickness,
                stroke.start,
                stroke.end,
                out.as_mut_ptr(),
            );
        }
        bounds(out)
    }
}

#[derive(Clone, Copy)]
enum Labels {
    Retained,
    Temporary,
}

/// # Safety
/// The caller owns an active layer and keeps any retained line alive
/// until LVGL finishes the draw task for this refresh.
unsafe fn draw_label(layer: Handle, At(x, y, width): At, font: Font, line: &CStr, labels: Labels) {
    // SAFETY: the font type limits alignment to the SDK's three anchor
    // values. LVGL copies temporary text before the call returns.
    unsafe {
        media_lv_text(
            layer,
            x,
            y,
            width,
            line.as_ptr(),
            font.pixels.into(),
            font.color,
            font.align as u32,
            font.spacing.into(),
            matches!(labels, Labels::Temporary),
        );
    }
}

/// # Safety
/// The layer must be active and the string must remain live through
/// completion of this refresh, including deferred draw tasks.
pub unsafe fn retained_label(layer: Handle, at: At, font: Font, line: &CStr) {
    // SAFETY: ownership of the layer and label is part of this contract.
    unsafe { draw_label(layer, at, font, line, Labels::Retained) }
}

pub struct Canvas<'a> {
    labels: Labels,
    layer: Handle,
    x: i32,
    y: i32,
    current: Area,
    parent: Area,
    resources: &'a mut Resources,
}
impl<'a> Canvas<'a> {
    pub(super) unsafe fn new(layer: Handle, x: i32, y: i32, resources: &'a mut Resources) -> Self {
        let mut clip = [0; 4];
        // SAFETY: the callback pins the layer until Canvas is dropped.
        unsafe {
            media_lv_clip(layer, clip.as_mut_ptr());
        }
        let parent = bounds(clip).offset(-x, -y);
        Self {
            labels: Labels::Temporary,
            layer,
            x,
            y,
            current: parent,
            parent,
            resources,
        }
    }
    /// The widget holds the displayed frame through the entire refresh.
    /// All external callbacks use the default, copying path.
    pub(super) fn panel(&mut self, frame: &crate::PanelFrame, cull: bool) {
        self.labels = Labels::Retained;
        frame.draw(self, cull);
        self.labels = Labels::Temporary;
    }

    pub fn rect(&mut self, a: Area, corner: i32, color: u32, edge: Option<u32>) {
        let w = a.x2 - a.x1 + 1;
        let h = a.y2 - a.y1 + 1;
        if w > 0 && h > 0 {
            // SAFETY: nonempty box on the callback's layer.
            unsafe {
                media_lv_box(
                    self.layer,
                    self.x + a.x1,
                    self.y + a.y1,
                    w,
                    h,
                    corner,
                    color,
                    edge.unwrap_or(u32::MAX),
                );
            }
        }
    }
    pub fn arc(&mut self, p: Point, r: i32, width: i32, start: i32, end: i32, color: u32) {
        // SAFETY: LVGL copies the descriptor during this call.
        unsafe {
            media_lv_arc(
                self.layer,
                self.x + p.x,
                self.y + p.y,
                r,
                width,
                start,
                end,
                color,
            );
        }
    }
    pub fn line(&mut self, a: Point, b: Point, width: i32, color: u32) {
        // SAFETY: all coordinates are values and the layer is pinned.
        unsafe {
            media_lv_line(
                self.layer,
                self.x + a.x,
                self.y + a.y,
                self.x + b.x,
                self.y + b.y,
                width,
                color,
            );
        }
    }
    pub fn label(&mut self, At(x, y, width): At, text: &str, font: Font) {
        let line = self.resources.labels.fit(
            &Metrics,
            text,
            width,
            font.pixels.into(),
            font.spacing.into(),
        );
        if !line.is_empty() {
            // SAFETY: the task copies this widget's scratch text immediately.
            unsafe {
                draw_label(
                    self.layer,
                    At(self.x + x, self.y + y, width),
                    font,
                    line,
                    Labels::Temporary,
                )
            }
        }
    }
}
impl Drawing for Canvas<'_> {
    fn clip(&self) -> Option<Area> {
        Some(self.current)
    }
    fn set_clip(&mut self, a: Area) {
        if self.current == a {
            return;
        }
        self.current = a;
        let a = a.offset(self.x, self.y);
        // SAFETY: clipping remains local to this layer and is restored on drop.
        unsafe {
            media_lv_set_clip(self.layer, a.x1, a.y1, a.x2, a.y2);
        }
    }
    fn rectangle(&mut self, Rect(x, y, w, h): Rect, radius: i32, fill: u32, edge: Option<u32>) {
        self.rect(Area::rect(x, y, w, h), radius, fill, edge);
    }

    fn arc(&mut self, At(x, y, radius): At, stroke: Stroke) {
        self.arc(
            Point { x, y },
            radius,
            stroke.thickness,
            stroke.start,
            stroke.end,
            stroke.color,
        );
    }

    fn text(&mut self, At(x, y, width): At, font: Font, line: &CStr, _height: i32) {
        // SAFETY: only panel() can opt into borrowing the display owner's
        // retained text. Extra drawings and captures use a task-owned copy.
        unsafe {
            draw_label(
                self.layer,
                At(self.x + x, self.y + y, width),
                font,
                line,
                self.labels,
            )
        }
    }

    fn image(&mut self, At(x, y, width): At, art: Artwork, info: Image, points: &[Point]) {
        #[cfg(not(target_os = "espidf"))]
        if let Some(paint) = self.resources.image {
            let previous = std::mem::replace(&mut self.labels, Labels::Temporary);
            paint(self, Point { x, y }, width);
            self.labels = previous;
        }
        if let Some((revision, image)) = &self.resources.artwork
            && *revision == info.revision
        {
            // SAFETY: this canvas borrows the active draw layer for this event.
            unsafe {
                image.draw(self.layer, self.x + x, self.y + y, width);
            }
        }
        for (i, &a) in points.iter().enumerate() {
            self.line(a, points[(i + 1) % points.len()], 4, art.color);
        }
    }
}
impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        self.set_clip(self.parent);
    }
}
