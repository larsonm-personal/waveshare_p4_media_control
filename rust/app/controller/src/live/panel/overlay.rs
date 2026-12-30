//! One display owner retains the open image, converts viewer geometry to
//! a face overlay and records exactly which pieces need to be redrawn.
use super::Remotes;
use super::viewer::{self, Adjustment, Layout, Response};
use crate::prelude::*;
use puck_config::handsets::Profile;
use puck_dial::{
    gestures::RADIUS,
    model::*,
    regions::{
        MAX_VERTICES,
        controls::Zone,
        viewport::{Aperture, Lens},
    },
};
use puck_panel::Area;
use puck_panel::Point;
use puck_policy::bindings::Device;
use std::rc::Rc;

fn lens(p: &Profile, b: &Bindings, min: i32) -> Option<Layout> {
    let v = &b.layout.handset;
    let rect =
        |Rect(x, y, w, h): Rect, margin| Zone::Rectangle(Point { x, y }, w + margin, h + margin);
    let (back, zoom) = if b.handset.left == Key::PageBack {
        (v.left, v.right)
    } else {
        (v.right, v.left)
    };
    let edge = v.track_edge();
    let track = if v.track.0 < 0 { -edge } else { edge };
    let aperture = Aperture {
        radius: RADIUS,
        header: v.header_height,
        side: edge,
        margin: 12,
    };
    let lens = Lens::new(
        p.bounds(),
        Point {
            x: p.image.width,
            y: p.image.height,
        },
        aperture,
        min,
    )
    .ok()?;
    Some(Layout {
        lens,
        header: v.header_height,
        track,
        back: rect(back, 0),
        zoom: rect(zoom, 0),
        banner: rect(v.feedback, 2),
    })
}
/// The serial identifies the image in the controller's published frame.
/// A display owner can retain compiled artwork for the same lifetime.
pub struct Art {
    pub serial: u32,
    #[cfg(feature = "graphics")]
    pub(crate) drawing: Option<Rc<dyn puck_panel::lvgl::Artwork>>,
}
pub(super) struct Open {
    pub(super) response: Response,
    pub(super) art: Rc<Art>,
}

/// The previous refresh. Feedback has reusable storage, even on a frame
/// whose gesture changed only the outline.
#[derive(Default)]
pub(super) struct Frame {
    image: Option<(u32, Rect)>,
    highlight: Option<usize>,
    region: Option<Area>,
    feedback: String,
}

impl Remotes {
    fn pick(&mut self, i: usize, f: &Face) -> Option<()> {
        let device = *Device::ALL.get(i)?;
        let record = &self.installed_device(device)?.record;
        #[cfg(feature = "graphics")]
        let drawing = match self.prepare {
            Some(open) => Some(open(record)?),
            None => {
                (record.svg)()?;
                None
            }
        };
        #[cfg(not(feature = "graphics"))]
        (record.svg)()?;
        // Reading or compiling the image can race a storage replacement.
        if !record.valid() {
            return None;
        }
        let layout = lens(&record.profile, &f.pages, f.settings.remote_min_button_px)?;
        let geometry = record.profile.geometry();
        let response = self
            .panel
            .open(self.config, device, layout, geometry)
            .ok()?;
        self.outline.resize(MAX_VERTICES, Point::default());
        self.current = Some(Open {
            response,
            art: Rc::new(Art {
                serial: response.id.asset,
                #[cfg(feature = "graphics")]
                drawing,
            }),
        });
        Some(())
    }
    pub fn update_view(&mut self, f: &mut Face, views: Option<&Json>) {
        if self
            .id()
            .is_some_and(|id| self.installed_device(id.device).is_none())
        {
            self.close(f);
            return;
        }
        if self.requested != Key::None {
            let key = self.requested;
            self.close(f);
            if key == Key::PageBack {
                return;
            }
            if let Some(i) = key.handset_slot()
                && self.pick(i, f).is_none()
            {
                self.notice = "Layout unavailable".into();
            }
            f.overlay = Some(Overlay::default());
        }
        if let Some(id) = self.id()
            && let Some(saved) = views.and_then(|v| v.get(self.role()))
            && let (Some(x), Some(y), Some(scale)) = (
                saved["x"].as_f64(),
                saved["y"].as_f64(),
                saved["scale"].as_f64(),
            )
            && let Ok(v) = self
                .panel
                .adjust(id, Adjustment::Restore(x, y, scale.clamp(1., 2.)))
        {
            self.apply(v);
            self.changed = false;
        }
        let Some(o) = &mut f.overlay else { return };
        o.installed = self.available;
        o.feedback.clone_from(&self.notice);
        if let Some(c) = &self.current {
            let v = c.response.view;
            let slot = c.response.id.device.index();
            o.slot = slot as u32 + 1;
            o.serial = c.response.id.asset;
            o.bounds = Rect(v.origin.x, v.origin.y, v.size.x, v.size.y);
            o.min_x = v.min.x;
            o.max_x = v.max.x;
            o.min_y = v.min.y;
            o.max_y = v.max.y;
            o.step = viewer::STEP;
            o.outline.clear();
            if let Some(mark) = self.mark {
                o.outline.extend_from_slice(&self.outline[..mark.count]);
            }
            o.title
                .clone_from(&f.pages.layout.handsets.roles[slot].label);
            if o.scale.is_empty() || self.changed || views.is_some() {
                o.scale = if v.zoom.fract() == 0. {
                    format!("{}x", v.zoom)
                } else {
                    format!("{:.1}x", v.zoom)
                };
            }
        }
    }
    /// Repaint the artwork only when it moves. A key and its confirmation
    /// can change independently while the image remains stationary.
    pub fn damage(&mut self, f: &Face, out: &mut Vec<Area>) {
        let (Some(o), Some(c)) = (&f.overlay, &self.current) else {
            self.last.image = None;
            out.push(Area::FULL);
            return;
        };
        let highlight = self.mark.and(c.response.highlight);
        let region = self.mark.map(|mark| {
            let b = mark.bounds;
            Area {
                x1: b.left,
                y1: b.top,
                x2: b.right,
                y2: b.bottom,
            }
            .grow(4)
        });
        let image = (o.serial, o.bounds);
        let previous = &mut self.last;
        if previous.image != Some(image) {
            out.push(Area::FULL);
        } else {
            if highlight != previous.highlight || region != previous.region {
                out.extend(previous.region);
                out.extend(region);
            }
            if previous.feedback != o.feedback {
                let Rect(x, y, w, h) = f.pages.layout.handset.feedback;
                out.push(Area::rect(
                    DIAMETER / 2 + x - w / 2,
                    DIAMETER / 2 + y - h / 2,
                    w,
                    h,
                ));
            }
        }
        previous.image = Some(image);
        previous.highlight = highlight;
        previous.region = region;
        previous.feedback.clone_from(&o.feedback);
    }
}
