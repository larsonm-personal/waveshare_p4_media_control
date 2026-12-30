//! Copy input into the dial, then publish the frame selected by its turn.
use super::Dial;
use puck_panel::lvgl::Widget;
impl Dial {
    pub fn collect(&mut self, widget: &Widget) {
        while let Some((edge, p)) = widget.take() {
            self.contact(edge, p.x, p.y);
        }
    }
    pub fn publish(&mut self, widget: &mut Widget) {
        widget.art(
            self.panel
                .art()
                .and_then(|art| art.drawing.clone().map(|drawing| (art.serial, drawing))),
        );
        let cue = self
            .cue
            .map(|sample| (sample.point, self.face.settings.theme.accent));
        widget.publish(&self.presenter, &mut self.damage, cue);
    }
}
