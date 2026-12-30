//! Publish a validated picture atomically, keeping the dial on the fast
//! path when nobody is watching or a reader is slow.
use super::{
    TouchSurface,
    storage::{Storage, plan},
};
use crate::picture::{Invalid, Projection, Surface};
use puck_dial::model::Face;
use std::{mem::swap, sync::Arc};

mod damage;
mod fonts;
mod frame;
mod preview;
mod replay;
pub use damage::Area;
use damage::Damage;
pub use fonts::{Fitter, Fonts};
use frame::Frame;
pub use preview::PreviewRenderer;
pub use replay::{Drawing, FrameView, ViewerFrame};

#[derive(Default, Copy, Clone, Debug)]
pub struct Profile {
    pub source: usize,
    pub panel: usize,
    pub web: usize,
    pub bounds: usize,
    pub fitted: usize,
    pub reserved: usize,
    pub fits: usize,
    pub panels: usize,
    pub viewers: usize,
}

/// Immutable fitted operations for one complete refresh. The display can
/// replay these while the controller prepares a viewer from the same frame.
/// This handle stays with the local panel. Only ViewerFrame leaves the device
/// controller for the web task.
#[derive(Clone)]
pub struct PanelFrame(Arc<Frame>);
impl PanelFrame {
    pub fn draw(&self, target: &mut dyn Drawing, cull: bool) {
        self.0.replay(target, cull);
    }
}

#[derive(Default)]
pub struct Presenter {
    snapshot: Storage,
    scratch: Storage,
    active: Arc<Frame>,
    staging: Arc<Frame>,
    web: Frame,
    serial: u64,
    web_serial: u64,
    scroll: bool,
    web_staged: bool,
    damage: Damage,
    stats: Profile,
    fitter: Fitter,
}
impl Presenter {
    pub fn serial(&self) -> u64 {
        self.serial
    }
    pub fn record(
        &mut self,
        face: &Face,
        surface: Option<&mut TouchSurface>,
        fonts: &dyn Fonts,
    ) -> Result<bool, Invalid> {
        self.web_staged = false;
        let map = plan(face, Some(&mut self.scratch))?;
        if self.serial != 0 && self.snapshot == self.scratch {
            if let Some(s) = surface {
                s.publish(face, map);
            }
            return Ok(false);
        }
        let checked = self.scratch.checked()?;
        // A publish normally releases the previous frame before the next
        // record. If a screen is still displaying it, leave its lines alone.
        if Arc::strong_count(&self.staging) != 1 {
            self.staging = Arc::default();
        }
        let staging = Arc::get_mut(&mut self.staging).expect("private staging frame");
        staging.data.project(&checked, Surface::Panel);
        self.stats.fits += staging.resolve(Some(&self.active), fonts, &mut self.fitter);
        self.damage.between(&self.active, staging);
        self.scroll = checked.projection() == Projection::Scroll;
        swap(&mut self.active, &mut self.staging);
        swap(&mut self.snapshot, &mut self.scratch);
        self.serial = self.serial.wrapping_add(1).max(1);
        self.stats.panels += 1;
        if let Some(s) = surface {
            s.publish(face, map);
        }
        Ok(true)
    }
    pub fn damage(&self) -> &[Area] {
        self.damage.areas()
    }
    pub fn panel(&self) -> Option<PanelFrame> {
        (self.serial != 0).then(|| PanelFrame(Arc::clone(&self.active)))
    }
    fn viewer(&self) -> Option<&Frame> {
        (self.serial != 0 && self.web_serial == self.serial).then_some(if self.scroll {
            &self.web
        } else {
            &self.active
        })
    }
    pub fn reuse_viewer(&mut self) -> bool {
        if self.web_serial == self.serial {
            return true;
        }
        if self.scroll {
            if self.web_staged {
                return false;
            }
            self.scratch.project(
                &self.snapshot.checked().expect("committed picture"),
                Surface::Viewer,
            );
            if !self.web.reuse_labels(&mut self.scratch) {
                self.web_staged = true;
                return false;
            }
            swap(&mut self.web.data, &mut self.scratch);
        }
        self.web_serial = self.serial;
        self.stats.viewers += 1;
        true
    }
    pub fn prepare_viewer(&mut self, fonts: &dyn Fonts) {
        if self.reuse_viewer() {
            return;
        }
        self.web_staged = false;
        swap(&mut self.web.data, &mut self.scratch);
        self.web.resolve(None, fonts, &mut self.fitter);
        self.web_serial = self.serial;
        self.stats.viewers += 1;
    }
    pub fn capture_viewer(&self) -> Option<Arc<ViewerFrame>> {
        Some(Arc::new(ViewerFrame::capture(self.viewer()?)))
    }
    pub fn commands(&self) -> Option<FrameView<'_>> {
        self.viewer().map(Frame::commands)
    }
    pub fn usage(&self) -> Profile {
        Profile {
            source: self.snapshot.used(),
            panel: self.active.data.used(),
            web: self.viewer().map_or(0, |f| f.data.used()),
            bounds: self.active.extents.len() * size_of::<Area>(),
            fitted: self.active.lines.len(),
            reserved: size_of::<Self>()
                + 2 * size_of::<Frame>()
                + self.snapshot.reserved()
                + self.scratch.reserved()
                + self.active.capacity_bytes()
                + self.staging.capacity_bytes()
                + self.web.capacity_bytes()
                + self.fitter.capacity(),
            ..self.stats
        }
    }
}
