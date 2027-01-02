//! Only the room task changes player bindings. Recheck the observed source
//! generations and local ownership outside the display lock before each send.
use super::*;
use crate::device::bluetooth::keys::Route;
use puck_dial::model::{Scene, View};

impl Room {
    pub(in crate::board) fn poll_player(&mut self) {
        let Some(panel) = &mut self.player else {
            return;
        };
        panel.poll_background();
        let bindings = panel.player.bindings();
        if self.dial.players.bluetooth != bindings {
            self.dial.players.bluetooth = bindings;
            self.dial.surface.bindings_changed();
            self.pending.refresh = true;
            hid::invalidate();
        }
    }

    pub(in crate::board) fn player_state(&self) -> crate::device::bluetooth::recovery::State {
        use crate::device::bluetooth::recovery::State;
        let Some(panel) = &self.player else {
            return State::Unselected;
        };
        State::from_link(panel.player.target().is_some(), panel.player.connected())
    }

    pub(in crate::board) fn suspend_player(&mut self) {
        self.release_player();
        if let Some(p) = &mut self.player {
            p.player.suspend(&mut p.radio);
            self.dial.players.bluetooth = p.player.bindings();
            self.pending.refresh = true;
        }
    }

    pub(in crate::board) fn release_player(&mut self) {
        if let Some(p) = &mut self.player {
            p.keys.cancel(&mut p.player, &mut p.radio);
        }
    }

    fn player_route(&self) -> Option<Route> {
        let bindings = self.dial.players.bluetooth;
        let nav = &self.dial.players.navigation;
        if self.dial.controlling_phone() {
            let readings = self.reports.for_dial();
            if controls::pending()
                || !bindings.owns(Scene::Phone)
                || bindings.media.is_none()
                || (readings.receiver.is_some()
                    && !readings.receiver_stale
                    && !readings.receiver_expired)
            {
                return None;
            }
            return Some(Route {
                bindings,
                pins: puck_policy::routing::Pins {
                    owner: controls::epoch().load(Ordering::Acquire),
                    ..Default::default()
                },
                scene: self.dial.scene.row(),
                app: None,
            });
        }
        if !bindings.owns(nav.active)
            || nav.commands == 0
            || self.dial.scene.pending()
            || self.dial.face.overlay.is_some()
            || !matches!(
                self.dial.face.view,
                View::Home | View::Keypad | View::Favorites
            )
            || controls::pending()
        {
            return None;
        }
        let pins = self.control_pins();
        if !pins.receiver.bound()
            || (nav.check_tv && !pins.tv.bound())
            || (nav.active == Scene::Shield && !pins.shield.bound())
            || !pins.current()
        {
            return None;
        }
        Some(Route {
            bindings,
            pins: puck_policy::routing::Pins {
                owner: controls::epoch().load(Ordering::Acquire),
                ..pins.captured()
            },
            scene: self.dial.scene.row(),
            app: self.reports.shield_revision(),
        })
    }

    pub(in crate::board) fn deliver_player(
        &mut self,
        origin: live::Origin,
        owner: u32,
        hold: bool,
    ) {
        let status = if let Some(route) = self.player_route()
            && route.pins.owner == owner
            && route.bindings.owns(origin.player)
            && let Some(p) = &mut self.player
        {
            p.keys
                .press(&mut p.player, &mut p.radio, route, origin.key, hold, now())
        } else {
            live::Outcome::Blocked
        };
        let receipts = &mut self.pending.receipts;
        receipts.key = Some((origin.notice, status));
        receipts.player = status;
        receipts.player_key = origin;
    }

    pub(in crate::board) fn repeat_player(&mut self, t: u64) -> bool {
        if !self.player.as_ref().is_some_and(|p| p.keys.active()) {
            return false;
        }
        let route = if self.frame.dark
            || self.dial.local_contact()
            || self.pending.reload
            || self.pending.network_changed
            || self.pairings.review.window().is_some()
        {
            None
        } else {
            self.player_route()
        };
        let p = self.player.as_mut().unwrap();
        p.keys.tick(&mut p.player, &mut p.radio, route, t);
        p.keys.active()
    }
}
