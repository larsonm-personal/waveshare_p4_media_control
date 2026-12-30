//! The page editor has no LCD or retained touch surface. Project just the
//! viewer and borrow a fitted frame until the caller starts the next page.
use super::{Fitter, Fonts, FrameView, frame::Frame};
use crate::picture::{Invalid, Surface};
use crate::storage::{Storage, plan};
use puck_dial::model::Face;
use std::mem::swap;

pub struct PreviewRenderer<'a> {
    fonts: &'a dyn Fonts,
    source: Storage,
    staging: Storage,
    frame: Frame,
    fitter: Fitter,
}

impl<'a> PreviewRenderer<'a> {
    /// The measurements are reusable only for this font collection.
    pub fn new(fonts: &'a dyn Fonts) -> Self {
        Self {
            fonts,
            source: Storage::default(),
            staging: Storage::default(),
            frame: Frame::default(),
            fitter: Fitter::default(),
        }
    }

    /// The caller supplies the guard used by its font library. Validation
    /// and projection need no guard. Repeated list windows have identical
    /// text and can reuse every measurement, including the line heights.
    pub fn render<G>(
        &mut self,
        face: &Face,
        lock: impl FnOnce() -> G,
    ) -> Result<FrameView<'_>, Invalid> {
        plan(face, Some(&mut self.source))?;
        self.staging
            .project(&self.source.checked()?, Surface::Viewer);
        let reuse = self.frame.reuse_labels(&mut self.staging);
        swap(&mut self.frame.data, &mut self.staging);
        if !reuse {
            let _guard = lock();
            self.frame.resolve(None, self.fonts, &mut self.fitter);
        }
        Ok(self.frame.commands())
    }
}
