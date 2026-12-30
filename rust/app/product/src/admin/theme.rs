use puck_policy::model::Theme;

/// Resolve the optional fills once for both LVGL and the CSS variables.
/// Only validated RGB values and pixel counts enter the stylesheet.
#[derive(Clone, Copy)]
pub struct Style {
    pub dial: Theme,
    pub background: u32,
    pub button: u32,
    pub highlight: u32,
    pub track: u32,
    pub on_accent: u32,
    pub border: u32,
}
impl From<Theme> for Style {
    fn from(t: Theme) -> Self {
        Self {
            dial: t,
            background: t.background.unwrap_or(0x0d1820),
            button: t.button.unwrap_or(0x213745),
            highlight: t.highlight.unwrap_or(0x204344),
            track: t.track.unwrap_or(0x283946),
            on_accent: t.on_accent.unwrap_or(0x0a2026),
            border: t.border.unwrap_or(0x324854),
        }
    }
}
impl Style {
    pub fn css(&self) -> String {
        let t = self.dial;
        format!(
            concat!(
                "--fg:#{:06X};--dim:#{:06X};--accent:#{:06X};--warning:#{:06X};",
                "--background:#{:06X};--button:#{:06X};--highlight:#{:06X};--track:#{:06X};",
                "--on-accent:#{:06X};--line:#{:06X};",
                "--label:{}px;--scene:{}px;--readout:{}px;--radius:{}px;--meter:{}px;"
            ),
            t.text,
            t.secondary,
            t.accent,
            t.warning,
            self.background,
            self.button,
            self.highlight,
            self.track,
            self.on_accent,
            self.border,
            t.label_size,
            t.scene_size,
            t.readout_size,
            t.button_radius,
            t.progress_height
        )
    }
}
