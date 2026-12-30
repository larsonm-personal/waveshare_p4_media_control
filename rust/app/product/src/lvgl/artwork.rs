//! Only the display owner touches the retained SVG and canvases. The
//! browser gets immutable text. No draw task outlives its backing store.
use super::sdk::*;
use crate::device::timing::{Span, mark};
use crate::platform::{
    heap::{Heap, Monitor},
    micros,
};
use crate::prelude::*;
use puck_controller::live::Handset;
use puck_dial::model::{At, DIAMETER};
use puck_panel::picture::{FONT_SIZES, Font};
use puck_storage::handsets::Library;
use puck_storage::records::Pair;
mod svg;
use std::{cell::RefCell, rc::Rc};
use svg::{Shapes, Tree};
mod strips;
use strips::Strips;

const ROWS: i32 = 128;
const _: () = assert!(DIAMETER <= 4 * ROWS);

#[derive(Clone, Copy, Default)]
struct View {
    x: i32,
    y: i32,
    scale: f32,
}
struct Paint<'a> {
    shapes: &'a Shapes,
    view: View,
}
impl Paint<'_> {
    fn draw(&self, layer: Handle, height: i32) {
        let View { x, y, scale } = self.view;
        // SAFETY: LVGL pins the destination during this callback. The
        // compiled SVG belongs to this Drawing, protected by the same lock.
        unsafe {
            self.shapes.draw(layer, x, y, scale);
        }
        // ThorVG leaves text to FreeType. Use the existing dial glyphs and
        // their exact centers instead of loading a second font engine.
        for label in &self.shapes.labels {
            let size = label.size;
            let cy = y + ((label.y - size * 0.35) * scale).round() as i32;
            if !(-32..=height + 32).contains(&cy) {
                continue;
            }
            let cx = x + (label.x * scale).round() as i32;
            // Handset text is capped at 36 px. The larger display
            // face is for the main volume readout.
            let mut px = FONT_SIZES[0];
            for &candidate in FONT_SIZES {
                if candidate > 36 || f32::from(candidate) > size * scale {
                    break;
                }
                px = candidate;
            }
            // SAFETY: Shapes owns every label through this refresh, even
            // when the original SVG tree has already been released.
            unsafe {
                retained_label(
                    layer,
                    At(cx, cy, DIAMETER),
                    Font::new(px, 0xf7f9fc),
                    &label.text,
                );
            }
        }
    }
}
pub(super) unsafe fn render(paint: Handle, layer: Handle) {
    // SAFETY: media_lv_strip calls back synchronously with this exact Paint.
    let ctx = unsafe { &*paint.cast::<Paint<'_>>() };
    ctx.draw(layer, ROWS);
}
struct Drawing {
    width: i32,
    strips: RefCell<Option<Strips>>,
    shapes: Shapes,
}

pub(crate) fn prepare(handset: &Handset) -> Option<Rc<dyn puck_panel::lvgl::Artwork>> {
    let _make = Span::new("makeart");
    let mut parse = Span::new("parseart");
    let svg = (handset.svg)()?;
    if !handset.valid() {
        return None;
    }
    let tree = Tree::parse(svg.as_bytes())?;
    parse.finish();
    let shapes = tree.compile()?;
    Some(Rc::new(Drawing {
        width: handset.profile.image.width,
        shapes,
        strips: RefCell::new(Strips::create()),
    }))
}

impl Drop for Drawing {
    fn drop(&mut self) {
        self.strips.get_mut().take();
        mark("closed", 0);
    }
}
impl puck_panel::lvgl::Artwork for Drawing {
    unsafe fn draw(&self, layer: Handle, x: i32, y: i32, width: i32) {
        let view = View {
            x,
            y,
            scale: width as f32 / self.width as f32,
        };
        let shapes = &self.shapes;
        if let Some(strips) = self.strips.borrow_mut().as_mut() {
            strips.paint(shapes, view, layer);
        } else {
            let _span = Span::new("uncached");
            Paint { shapes, view }.draw(layer, DIAMETER);
        }
    }
}
pub fn measure(library: &Library, role: &str) -> Json {
    fn run(library: &Library, role: &str) -> Result<Json> {
        let _monitor = Monitor::start()?;
        let before = Heap::Byte.snapshot().free;
        let start = micros();
        let packed = library.bytes(role)?;
        let loaded = micros();
        let pair = Pair::decode(&packed)?;
        let inflated = micros();
        let p = pair.read(role)?;
        let mapped = micros();
        let tree = Tree::parse(pair.svg()).ok_or("Invalid SVG")?;
        let finish = micros();
        let mut result = json!({
            "record_bytes":packed.len(),
            "inflate_us":inflated-loaded,
            "map_bytes":pair.layout().len(),
            "map_us":mapped-inflated,
            "svg_bytes":pair.svg().len(),
            "svg_us":finish-mapped,
            "svg_crc32":crc32fast::hash(pair.svg()),
            "id":p.id, "revision":p.revision, "buttons":p.buttons.len(),
        });
        let elapsed = micros() - start;
        let minimum = Heap::Byte.snapshot().minimum;
        let (polygons, texts) = tree.counts();
        result.set("polygons", polygons);
        result.set("texts", texts);
        result.set("load_us", elapsed);
        result.set("peak_bytes", before.saturating_sub(minimum));
        Ok(result)
    }
    run(library, role).unwrap_or_else(|_| json!({"error":"Remote unavailable"}))
}
