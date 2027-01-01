//! Dimmed controls stay out of the hit map. A stationary tap on their
//! visible area can explain the block without ever becoming an action.
use super::*;
use puck_dial::{
    gestures::{RADIUS, inside, moved},
    regions::controls::Zone,
};
use puck_panel::{Edge, Motion, Point};

impl Dial {
    pub(super) fn inactive_contact(&mut self, sample: Sample, motion: Motion) {
        if !motion.accepted || motion.key != Key::None || motion.pressed != Key::None {
            self.inactive = None;
            return;
        }
        let old = self.inactive.take();
        match sample.edge {
            Edge::Down if self.face.on_ring() => self.inactive = Some(sample),
            Edge::Move | Edge::Up => {
                let Some(start) = old else { return };
                if !self.surface.current(start) || moved(start.point, sample.point) {
                    return;
                }
                if sample.edge == Edge::Up {
                    self.inactive_tap(start.point, sample.point);
                } else {
                    self.inactive = Some(start);
                }
            }
            _ => {}
        }
    }

    pub(super) fn inactive_tap(&mut self, start: Point, end: Point) {
        let face = &self.face;
        if !face.on_ring()
            || face.overlay.is_some()
            || face.screen != Screen::Awake
            || face.restore == Restore::Confirm
            || moved(start, end)
            || !inside(start)
            || !inside(end)
        {
            return;
        }
        let ring = face.active_ring();
        let target = |p: Point| {
            // Respect overlapping active controls, including Full remote.
            if self.surface.at(p.x, p.y) != Key::None {
                return Key::None;
            }
            let point = Point {
                x: p.x - RADIUS,
                y: p.y - RADIUS,
            };
            if Zone::Disc(Point::default(), ring.regions.center).contains(point) {
                return ring.center;
            }
            for (sector, key) in ring.regions.sectors.iter().zip(ring.ring) {
                if sector.zone().contains(point) {
                    return key;
                }
            }
            Key::None
        };
        let key = target(start);
        if key == Key::None || key != target(end) || face.enabled_key(key) != Key::None {
            return;
        }
        let reason = match key {
            Key::Mute | Key::Louder | Key::Quieter if self.model.ceiling.is_none() => {
                "Set volume limit"
            }
            Key::Mute | Key::Louder | Key::Quieter => "Check receiver",
            Key::PlayerKeypad
            | Key::Play
            | Key::PauseOnly
            | Key::PlayOnly
            | Key::Previous
            | Key::Next
                if face.active == Scene::Shield =>
            {
                "Check Shield app"
            }
            k if k.player_bit() != 0 || k == Key::PlayerKeypad => "Check player route",
            k if k.equipment_slot().is_some() => "Check device link",
            _ => return,
        };
        self.feedback.blocked(reason);
    }
}
