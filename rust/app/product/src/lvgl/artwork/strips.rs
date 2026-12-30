//! The cache owns one PSRAM block. Each strip keeps an LVGL canvas for
//! a disjoint range of that block, including while the cache is being built.
use super::{Paint, ROWS, Shapes, View};
use crate::{
    device::timing::{self, Span, mark},
    lvgl::sdk::*,
    platform::heap::Heap,
};
use puck_policy::model::DIAMETER;
use std::{
    ffi::c_void,
    ptr::{self, NonNull},
};

struct Pixels(NonNull<c_void>);
impl Drop for Pixels {
    fn drop(&mut self) {
        // SAFETY: the final canvas referencing this block is gone.
        unsafe {
            heap_caps_free(self.0.as_ptr());
        }
    }
}
struct Strip {
    canvas: NonNull<c_void>,
    view: View,
    ahead: bool,
}
impl Drop for Strip {
    fn drop(&mut self) {
        if self.ahead {
            mark("waste", 0);
        }
        // SAFETY: we own this canvas and still hold its pixel storage.
        unsafe {
            lv_obj_delete(self.canvas.as_ptr());
        }
    }
}
pub(super) struct Strips {
    // Rust drops fields in declaration order. In particular, a partial
    // cache must drop each created canvas before releasing PSRAM.
    slots: Vec<Strip>,
    _pixels: Pixels,
    width: i32,
    origin: Option<i32>,
    mode: timing::Art,
    previous: View,
}
impl Strips {
    pub(super) fn create() -> Option<Self> {
        let mode = timing::art();
        let count = if mode == timing::Art::Extra { 6 } else { 5 };
        let width = if mode == timing::Art::Wide {
            560
        } else {
            DIAMETER
        };
        let mut align = 0;
        // SAFETY: these dimensions are fixed and align is writable.
        let bytes = unsafe { media_lv_rows(width, ROWS, &mut align) };
        let available = Heap::Psram.snapshot().largest;
        mark("largest", available);
        // Allow for LVGL's temporary ARGB8888 surface.
        let required = bytes.checked_mul(count + 2)?.checked_add(align)?;
        if mode == timing::Art::Pressure || bytes == 0 || (available as usize) < required {
            return None;
        }
        // SAFETY: required includes all strips and the scratch surface.
        let pixels = Pixels(NonNull::new(unsafe { media_lv_pixels(count * bytes) })?);
        let mut slots = Vec::with_capacity(count);
        for i in 0..count {
            if mode == timing::Art::Partial && i == 2 {
                return None;
            }
            // SAFETY: distinct nonoverlapping regions of 'pixels'. The owner
            // drops the local 'slots' first, including on a failed allocation.
            let canvas = NonNull::new(unsafe {
                media_lv_canvas(pixels.0.as_ptr().byte_add(i * bytes), width, ROWS)
            })?;
            slots.push(Strip {
                canvas,
                view: View::default(),
                ahead: false,
            });
        }
        mark("cache", (bytes * count) as u32);
        Some(Self {
            slots,
            _pixels: pixels,
            width,
            origin: None,
            mode,
            previous: View::default(),
        })
    }
    fn prepare(&mut self, shapes: &Shapes, v: View, origin: i32, row: i32, ahead: bool) -> &Strip {
        let i = row.rem_euclid(self.slots.len() as i32) as usize;
        let strip = &mut self.slots[i];
        let y = origin - row * ROWS;
        let pad = self.width - DIAMETER;
        let hit = strip.view.scale == v.scale
            && strip.view.y == y
            && (0..=pad).contains(&(strip.view.x - v.x));
        if strip.ahead && (!hit || !ahead) {
            mark(if hit { "used" } else { "waste" }, 0);
            strip.ahead = false;
        }
        if !hit {
            let _span = Span::new(if ahead { "ahead" } else { "strip" });
            let view = View {
                x: v.x + pad / 2,
                y,
                scale: v.scale,
            };
            let paint = Paint { shapes, view };
            // SAFETY: the adapter invokes paint synchronously on this canvas.
            unsafe {
                media_lv_strip(
                    strip.canvas.as_ptr(),
                    ptr::from_ref(&paint).cast_mut().cast(),
                );
            }
            strip.view = view;
            strip.ahead = ahead;
        }
        strip
    }
    pub(super) fn paint(&mut self, shapes: &Shapes, v: View, layer: Handle) {
        let mut clip = [0; 4];
        // SAFETY: only the active draw callback supplies a layer. The
        // SDK writes the four inclusive coordinates into clip.
        unsafe {
            media_lv_clip(layer, clip.as_mut_ptr());
        }
        let origin = *self.origin.get_or_insert(v.y);
        let offset = v.y - origin;
        let first = (clip[1] - offset).div_euclid(ROWS);
        let last = (clip[3] - offset).div_euclid(ROWS);
        let width = self.width;
        for row in first..=last {
            let strip = self.prepare(shapes, v, origin, row, false);
            // SAFETY: the strip remains allocated until the end of the
            // refresh and its source dimensions match the blit.
            unsafe {
                media_lv_blit(
                    layer,
                    strip.canvas.as_ptr(),
                    v.x - strip.view.x,
                    offset + row * ROWS,
                    width,
                    ROWS,
                );
            }
        }
        if clip[3] >= DIAMETER - 1 && matches!(self.mode, timing::Art::Ahead | timing::Art::Extra) {
            let first = (-offset).div_euclid(ROWS);
            let last = (DIAMETER - 1 - offset).div_euclid(ROWS);
            let old = self.previous;
            if old.x == v.x
                && old.scale == v.scale
                && old.y != v.y
                && last - first + 1 < self.slots.len() as i32
            {
                let row = if v.y < old.y { last + 1 } else { first - 1 };
                self.prepare(shapes, v, origin, row, true);
            }
            self.previous = v;
        }
    }
}
