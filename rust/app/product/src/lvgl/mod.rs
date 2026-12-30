//! Connect the live controller to the reusable panel and host the
//! board-specific settings and artwork widgets.
use crate::{display::Edge, live::Dial};
pub use puck_panel::lvgl::{Canvas, Metrics, Shared, Widget};
#[cfg(any(
    not(target_os = "espidf"),
    feature = "ram-room",
    feature = "ram-receiver"
))]
pub use puck_panel::lvgl::{Runtime, Screen, Stats};
#[cfg(all(target_os = "espidf", any(feature = "live", feature = "board")))]
pub(crate) mod artwork;
#[cfg(target_os = "espidf")]
mod sdk;
#[cfg(all(target_os = "espidf", any(feature = "live", feature = "board")))]
pub use artwork::measure;
#[cfg(target_os = "espidf")]
pub mod admin;
pub mod trial;

impl Dial {
    pub fn widget(&self, notify: Option<Box<dyn Fn(Edge)>>) -> Widget {
        // SAFETY: the owner is created under the active display lock.
        unsafe { Widget::active(self.presenter.clone(), notify) }
    }
    pub fn collect(&mut self, widget: &Widget) {
        while let Some((edge, p)) = widget.take() {
            self.contact(edge, p.x, p.y);
        }
    }
    pub fn publish(&mut self, widget: &mut Widget) {
        #[cfg(all(target_os = "espidf", any(feature = "live", feature = "board")))]
        widget.art(
            self.panel
                .art()
                .map(|art| art as std::rc::Rc<dyn puck_panel::lvgl::Artwork>),
        );
        let cue = self
            .cue
            .map(|sample| (sample.point, self.face.settings.theme.accent));
        widget.publish(&mut self.damage, cue);
    }
}
