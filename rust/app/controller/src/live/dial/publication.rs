//! Browser output and public dial snapshots. A notice may repaint a frame
//! without changing which controls a viewer is allowed to press.
use super::*;
use puck_config::editor;
use puck_dial::gestures::UNITS;
use puck_room::shortcuts::Handsets;

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Publication {
    pub page: &'static str,
    pub dark: bool,
    pub role: &'static str,
    pub player: Scene,
    pub bluetooth: Bluetooth,
    pub arrows: u32,
    pub position: i32,
    pub revision: Option<u32>,
    pub shortcuts: bool,
    pub cast_ready: bool,
    pub casting: bool,
    pub follow: bool,
    pub scene: SceneDisplay,
    pub notice: u64,
    pub feedback: Option<Notice>,
    pub playing: Option<Arc<Playing>>,
    pub transport: u32,
}
impl Publication {
    pub fn same_controls(&self, b: &Self) -> bool {
        self.dark == b.dark
            && self.page == b.page
            && self.role == b.role
            && self.player == b.player
            && self.bluetooth == b.bluetooth
            && self.arrows == b.arrows
            && self.transport == b.transport
            && self.position == b.position
            && self.revision == b.revision
            && self.shortcuts == b.shortcuts
            && self.cast_ready == b.cast_ready
            && self.follow == b.follow
            && self.scene.same_controls(&b.scene)
    }
    pub fn write(&self, result: &mut Json, browser: bool) {
        if browser {
            if let Some(n) = &self.feedback {
                result["feedback"] = json!({"id":n.id, "state":n.stage.name(), "text":n.text});
            }
            if let Some(p) = &self.playing {
                result["nowPlaying"] = p.write(self.transport);
            }
            result.set("shortcuts", self.shortcuts);
            if self.dark {
                result.set("screenDark", true);
            }
            result.set("castReady", self.cast_ready);
            result.set("casting", self.casting);
        } else {
            if self.notice != 0 {
                result.set("notice_ms", self.notice);
            }
            if self.cast_ready {
                result.set("cast_ready", true);
            }
        }
        self.scene.write(result);
        result.set("follow", self.follow);
        let nav = if self.bluetooth.owns(self.player) {
            format!("{} / Bluetooth", self.player.name())
        } else {
            self.player.navigation(true, true).map_or_else(
                || "No player".to_owned(),
                |(_, name)| format!("{} / {name}", self.player.name()),
            )
        };
        result.set("navigation", nav);
        if browser || self.arrows != 0 {
            let list = ["up", "down", "left", "right", "select", "back", "home"]
                .into_iter()
                .filter(|name| Key::command_bit(name) & self.arrows != 0)
                .collect::<Vec<_>>();
            result.set(
                if browser {
                    "navigationKeys"
                } else {
                    "navigation_keys"
                },
                list,
            );
        }
        result.set("page", self.page);
        if !self.role.is_empty() {
            result.set("panel_role", self.role);
        }
        result.set("row", f64::from(self.position) / f64::from(UNITS));
        if let Some(revision) = self.revision {
            result.set("revision", revision);
        }
    }
}
pub fn page(view: View) -> &'static str {
    match view {
        View::Remote => "remote",
        View::Settings => "settings",
        View::Network => "network",
        View::Scenes => "scenes",
        View::ScenePreview => "scene-preview",
        View::Shortcuts => "shortcuts",
        View::Favorites => "favorites",
        View::Choices => "choices",
        View::Keypad => "keypad",
        View::Pairing => "pairing",
        _ => "home",
    }
}
impl Dial {
    pub fn button_form(&self, wheel: &Json, paired: editor::Paired) -> Json {
        let outlets = self
            .outlets
            .switches
            .iter()
            .map(|r| r.at(self.sampled))
            .collect::<Vec<_>>();
        let mut form = editor::editor(
            wheel["pages"].clone(),
            &wheel["scenes"],
            &self.model.plan.roles,
            editor::Devices {
                paired,
                receiver: self.players.receiver.as_deref(),
                playback: self.face.controls.playback,
                navigation: self.face.controls.navigation,
                outlets: &outlets,
                lighting: Some(&self.direct.linked),
            },
        );
        if self.face.controls.navigation
            && let Some(pad) = self.emitter(self.face.active)
        {
            let player = &mut form["devices"]["player"];
            player.set("name", format!("Player / {}", self.face.active.name()));
            let mut keys = pad.player_keys().peekable();
            if keys.peek().is_some() {
                if let Some(existing) = player["keys"].as_array_mut() {
                    existing.extend(keys.map(Json::from));
                } else {
                    player["keys"] = Json::Array(keys.map(Json::from).collect());
                }
            }
        }
        for (role, keys) in self.panel.menu() {
            form["devices"]["handsets"][role] = Json::Array(
                keys.into_iter()
                    .map(|k| json!({"button":k.id,"label":k.label,"assignment":k.assignment}))
                    .collect(),
            );
        }
        form
    }
    pub(super) fn publication(&self, scene: SceneDisplay) -> Publication {
        let f = &self.face;
        let nav = &self.players.navigation;
        let mut frame = Publication {
            scene,
            notice: self.delay,
            feedback: self.feedback.notice.clone(),
            playing: self.players.playing.clone(),
            transport: self.transport_keys(),
            shortcuts: !self.model.pages.shortcuts.is_empty(),
            cast_ready: nav.cast,
            follow: f.pages.follow_player,
            page: page(f.view),
            dark: f.screen == Screen::Dark,
            position: f.list.position(),
            revision: f.choice_list().then_some(f.list_revision),
            ..Default::default()
        };
        if f.remote == RemoteState::Ready || self.players.bluetooth.owns(f.active) {
            frame.bluetooth = self.players.bluetooth;
        }
        if self.controlling_phone() {
            frame.playing = None;
            frame.cast_ready = false;
            return frame;
        }
        let mask = nav.commands & routing::ARROWS;
        if mask != 0 {
            frame.player = f.active;
            if frame.bluetooth.owns(f.active) || self.emitter(f.active).is_some() {
                frame.arrows = mask;
            }
        }
        if f.overlay.is_some() {
            frame.page = if self.panel.viewing() {
                "handset"
            } else {
                "handsets"
            };
            frame.role = self.panel.role();
        }
        frame
    }

    pub(super) fn take_effects(&mut self) -> Effects {
        let mut result = std::mem::take(&mut self.pending);
        for (at, line) in self.scene.host.log.drain() {
            result.output.push(format!("[{at} ms] LIVE  {line}"));
        }
        if !config::settings::same(&self.face.settings, &self.policy) {
            result.edit().display = Some(self.face.settings);
            self.policy = self.face.settings;
        }
        if let Some(keys) = self.keyboard.take_edits() {
            result.edit().shortcuts = Some(keys);
        }
        if self.face.overlay.is_some() {
            self.panel.position(&mut result);
        }
        result
    }
}
