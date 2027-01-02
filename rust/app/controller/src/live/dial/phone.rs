//! A deliberate, local way to use a bonded phone without receiver evidence.
//! The override belongs to a screen and a subscription, never to a preset.
use super::*;

impl Dial {
    fn available_phone(&self) -> bool {
        let output = self.players.bluetooth;
        output.owns(Scene::Phone)
            && output.media.is_some()
            && (self.players.stale || self.players.expired)
            && !self.scene.pending()
            && self.face.overlay.is_none()
            && self.face.screen == Screen::Awake
            && self.face.restore != Restore::Confirm
    }

    pub fn controlling_phone(&self) -> bool {
        self.phone.is_some()
    }

    pub(super) fn phone_press(&mut self, key: Key) -> bool {
        if key == Key::UseRemote {
            if self.face.view == View::Home && self.available_phone() {
                self.controls.cancel_level();
                self.phone = Some((self.players.bluetooth, self.scene.row()));
                self.face.view = View::Remote;
                self.sync_phone();
            }
            return true;
        }
        if !self.controlling_phone() {
            return false;
        }
        if matches!(key, Key::Back | Key::PageBack | Key::Home) {
            self.face.view = View::Home;
            self.sync_phone();
            return true;
        }
        if key.player_bit() != 0 {
            if self.transport_keys() & key.player_bit() != 0 {
                self.player_key = key;
                self.pending.bluetooth = Some(Scene::Phone);
            } else {
                self.feedback.blocked("Check phone link");
            }
            return true;
        }
        false
    }

    /// Returns true when this turn revoked an existing destination.
    pub(super) fn sync_phone(&mut self) -> bool {
        let available = self.available_phone();
        let active = self.phone.is_some();
        if active
            && available
            && self.face.view == View::Remote
            && self.phone == Some((self.players.bluetooth, self.scene.row()))
        {
            let f = &mut self.face;
            f.remote = RemoteState::Active;
            f.active = Scene::Phone;
            "Phone".clone_into(&mut f.source);
            f.controls.playback = true;
            f.controls.navigation = false;
            f.controls.volume = false;
            f.player_filter =
                PlayerFilter::from_allowed(self.players.bluetooth.commands(routing::PLAYBACK));
            f.playback_known = false;
            f.playing = false;
            f.progress = None;
            return false;
        }
        if active {
            self.phone = None;
            if self.face.view == View::Remote {
                self.face.view = View::Home;
            }
            self.surface.bindings_changed();
            self.controls_current = false;
            if self.players.receiver.is_none() {
                "Denon".clone_into(&mut self.face.source);
            }
            self.update_player();
        }
        self.face.remote = if available && self.face.view == View::Home {
            RemoteState::Ready
        } else {
            RemoteState::Unpaired
        };
        active
    }
}
