//! Connect the live controller to the reusable panel and host the
//! board-specific settings and artwork widgets.
#[cfg(target_os = "espidf")]
use crate::platform::controls::{BoardDisplay, DisplayLock};
#[cfg(all(
    target_os = "espidf",
    not(any(feature = "ram-room", feature = "ram-receiver"))
))]
use puck_panel::Area;
#[cfg(all(
    target_os = "espidf",
    not(any(feature = "ram-room", feature = "ram-receiver"))
))]
use puck_panel::Edge;
pub use puck_panel::lvgl::{Canvas, Metrics, Widget};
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
pub use puck_panel::lvgl::Display;

#[cfg(target_os = "espidf")]
impl BoardDisplay {
    pub(super) fn root(&self, _guard: &DisplayLock) -> sdk::Handle {
        // SAFETY: board startup owns this display until reboot and the
        // calling task holds its recursive LVGL lock.
        unsafe { sdk::lv_display_get_screen_active(self.raw()) }
    }

    #[cfg(not(any(feature = "ram-room", feature = "ram-receiver")))]
    pub(crate) fn widget(&self, guard: &DisplayLock, notify: fn(Edge)) -> Widget {
        let root = self.root(guard);
        // SAFETY: the board has a single permanent root. Its controller
        // takes the display lock for each update and any startup unwind.
        unsafe {
            sdk::media_lv_background(root, 0);
            Widget::create(root, Area::FULL, Some(Box::new(notify)))
        }
    }
}
