//! The live panel can go black while GPIO, touch, equipment and Webmin
//! keep running. Hardware sleep requires a proven wake source on the board.
use super::*;
use puck_dial::model::Power;

pub(super) struct Display {
    power: Power,
    pub activity: bool,
    pub detents: i32,
}

impl Default for Display {
    fn default() -> Self {
        let mut power = Power::default();
        power.allow_sleep = false;
        Self {
            power,
            activity: true,
            detents: 0,
        }
    }
}

impl Dial {
    /// Top-layer buttons have no corresponding contact on the public dial.
    pub fn local_activity(&mut self) {
        self.display.activity = true;
    }

    /// A short PWR press while black is a wake event only. A separate
    /// press with the dial visible can open the board maintenance menu.
    pub fn wake_panel(&mut self) -> bool {
        if self.face.screen != Screen::Dark {
            return false;
        }
        self.local_activity();
        true
    }

    fn hold_screen(&self) -> bool {
        self.touching || self.volume.session.operation() != 0 || self.level_wake() != 0
    }

    pub fn display_deadline(&self) -> u64 {
        if self.hold_screen() {
            return 0;
        }
        self.display
            .power
            .dark_deadline(&self.face.settings)
            .unwrap_or(0)
    }

    pub(super) fn update_display(&mut self, facts: &Facts<'_>) -> std::result::Result<(), Invalid> {
        let now = facts.now;
        let steps = std::mem::take(&mut self.display.detents);
        if std::mem::take(&mut self.display.activity) || facts.input.is_some() {
            self.display.power.accept(now, Key::Wake, false);
        } else if !self.hold_screen() {
            self.display.power.update(now, false, &self.face.settings);
        }
        if self.face.screen == self.display.power.screen {
            return Ok(());
        }
        self.face.screen = self.display.power.screen;
        self.damage.push(Area::FULL);
        self.controls_current = false;
        self.inactive = None;
        self.cue = None;
        if steps != 0 && self.face.screen == Screen::Awake {
            // The dark map contains only Wake. Restore list geometry before
            // deciding whether this detent scrolls or requests a fresh level.
            if self.face.overlay.is_some() {
                self.panel.turn(steps);
            } else {
                self.surface.controls(&self.face)?;
                let mut motion = self.surface.turn(steps.clamp(-32767, 32767));
                if motion.steps != 0 {
                    if self.face.on_ring() && self.face.restore != Restore::Confirm {
                        self.controls.wake_turn(motion.steps, now);
                    }
                    motion.steps = 0;
                }
                self.motion(motion);
            }
        }
        Ok(())
    }
}
