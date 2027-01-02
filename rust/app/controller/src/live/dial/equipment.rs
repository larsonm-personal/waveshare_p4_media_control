//! Resolve one input against the current assignments, update the scene,
//! then give direct commands and volume control a single chance to run.
use super::*;
use puck_config::{Button, Equipment};
use puck_policy::level::Decision;
use puck_room::{ButtonState, Selected, half_db};

#[derive(Default)]
struct Chosen<'a> {
    scene: Key,
    key: Key,
    button: Option<&'a Button>,
}

impl Dial {
    fn log_player_result(&mut self, received: &Receipts, now: u64) {
        let origin = &received.player_key;
        let log = &mut self.scene.host.log;
        if origin.key != Key::None {
            match received.player {
                Outcome::Sent => log.media(now, origin.player, origin.key, &origin.label),
                Outcome::Uncertain => log.line(
                    now,
                    format!(
                        "{} {} uncertain. Check the screen before pressing again.",
                        origin.player.name(),
                        origin.label
                    ),
                ),
                status => log.line(now, format!("Player key skipped. {}", status.name())),
            }
        }
    }

    fn shortcut(&mut self, facts: &Facts<'_>) -> Option<Button> {
        let Some(Action::Shortcut(trigger)) = facts.input else {
            return None;
        };
        if self.face.view == View::ScenePreview
            || self.controls.pending() != Pending::Empty
            || self.shortcut_editor().capture(trigger)
        {
            return None;
        }
        let (key, action) = room::shortcut(
            &self.face,
            self.keyboard.find(&self.face, trigger),
            facts.now,
            &mut self.scene.host.log,
        );
        if key != Key::None {
            self.press(key);
            return None;
        }
        action.cloned()
    }

    fn choose<'a>(
        &mut self,
        pages: &'a Pages,
        shortcut: Option<&'a Button>,
        now: u64,
    ) -> Chosen<'a> {
        let mut chosen = Chosen {
            button: shortcut,
            ..Default::default()
        };
        if self.controls.pending() != Pending::Choice {
            return chosen;
        }
        let (visible, overrides) = room::visible_buttons(&self.face, pages);
        let (key, scope) = match self.controls.take(self.screen(), visible, overrides) {
            None => return chosen,
            Some(dial::Choice::Scene(key)) => {
                chosen.scene = key;
                return chosen;
            }
            Some(dial::Choice::Button(key)) => (key, None),
            Some(dial::Choice::Equipment { key, scope }) => (key, Some(scope)),
        };
        if self.shortcut_editor().press(key, now) {
            return chosen;
        }
        if let Some(scope) = scope {
            let Some(button) = room::selected_button(&self.face, pages, key, scope) else {
                return chosen;
            };
            chosen.button = Some(button);
        }
        chosen.key = key;
        chosen
    }

    fn update_scene(&mut self, key: Key, facts: &Facts<'_>) {
        let now = facts.now;
        let was_pending = self.scene.pending();
        if key != Key::None {
            self.direct.cancel(now, &mut self.scene.host.log);
            self.scene.select(key, now);
        }
        let reading = self.players.receiver.as_deref();
        if let Some(event) = facts.scene {
            let tv = facts.readings.map(|v| v.tv).unwrap_or_default();
            self.scene
                .update(event, reading, tv, &self.outlets, now, &mut self.pending);
        }
        if self.scene.pending() != was_pending {
            self.update_player();
        }
        if key != Key::None || facts.scene.is_some() {
            self.bind_home(false);
        }
    }

    fn dispatch(
        &mut self,
        chosen: Chosen<'_>,
        compression: Option<Compression>,
        defer: bool,
        facts: &Facts<'_>,
    ) -> bool {
        let now = facts.now;
        if self.volume.session.waking() {
            let turn = self.controls.take_turn();
            if self.scene.pending()
                || !self.face.on_ring()
                || self.face.overlay.is_some()
                || self.controls.pending() != Pending::Empty
                || chosen.key != Key::None
                || self.pending.bluetooth.is_some()
                || self.pending.action.is_some()
                || compression.is_some()
                || turn.is_some_and(|steps| !self.volume.session.adjust_wake(steps, now))
            {
                self.cancel_level(now);
            }
        }
        let received = &facts.received;
        let cfg = &self.model;
        let Chosen { key, button, .. } = chosen;
        let reading = self.players.receiver.as_deref();
        let state = ButtonState {
            receiver: reading.filter(|_| !self.scene.pending()),
            switches: cfg.switches(),
            seen: &self.outlets,
            can_switch: !self.scene.pending() && !self.outlets.switches.is_empty(),
            can_light: true,
        };
        let log = &mut self.scene.host.log;
        let ring = state.ring(&cfg.pages, now);
        let mut choice = self.buttons.resolve(
            &mut self.face,
            ring,
            key,
            button.filter(|b| matches!(b, Button::Device { .. })),
            self.direct.feedback(),
            log,
        );
        if let Some(level) = compression
            && reading.is_some()
        {
            choice = Some(Selected {
                action: Equipment::Compression(level),
                slot: 0,
            });
        }
        if choice.is_none() && key.ir_slot().is_some() {
            self.ir.press(&self.face, &cfg.pages, key, now, log);
            if self.ir.show(&mut self.face, now).is_some() {
                self.delay = self.ir.until.saturating_sub(now);
            }
        }
        let level_pressed = self.controls.pending() == Pending::Level;
        let level = if self.controls.pending() != Pending::Empty || self.controls.deadline() != 0 {
            let ctx = dial::Context {
                screen: self.screen(),
                source: self.volume.source,
                limit: cfg.ceiling.and_then(half_db),
            };
            let busy =
                defer || received.level != Outcome::None || self.volume.session.operation() != 0;
            self.controls.level(
                ctx,
                now,
                busy,
                self.pending.bluetooth.is_some() || self.pending.action.is_some(),
                !self.pending.handset.is_empty(),
            )
        } else {
            Ok(None)
        };
        let reserved = matches!(level, Ok(Some(_)));
        let log = &mut self.scene.host.log;
        let selected = choice.is_some();
        let satisfied = self.direct.update(
            ButtonUpdate {
                selected: choice,
                state: &state,
                replies: &received.buttons,
                now,
                reserved,
            },
            &mut self.pending,
            log,
        );
        self.feedback.direct(self.direct.status, selected);
        let decision = self.volume.handle(
            volume::Update {
                now,
                completion: received.level,
                receiver: self.players.receiver.as_ref(),
                ceiling: cfg.ceiling,
                input: level,
            },
            &mut self.pending,
            log,
            &mut self.controls,
        );
        // A reply and a new tap can arrive together. Finish the earlier
        // operation above, but show the rejection on the new tap's receipt.
        let receipt = match (level_pressed, level) {
            (true, Err(reason)) => Decision::Stop(reason),
            _ => decision,
        };
        self.feedback
            .level(receipt, level_pressed, self.controls.deadline() != 0);
        self.resume = !self.pending.stop_turns
            && self.controls.deadline() != 0
            && self.volume.session.operation() == 0
            && received.level != Outcome::None;
        self.buttons
            .show(&mut self.face, ring, self.direct.feedback(), true);
        satisfied
    }

    fn show_status(&mut self, now: u64) -> SceneDisplay {
        let reading = self.players.receiver.as_deref();
        let f = &mut self.face;
        let report = self.scene.show(f, now, &mut self.delay);
        if f.view == View::Home && f.notice.is_empty() {
            f.notice.push_str(self.players.issue);
            if f.notice.is_empty()
                && let Some(db) = reading.and_then(|r| r.zone.db)
            {
                f.notice.push_str(match self.model.ceiling {
                    None => "Set volume limit",
                    Some(max) if db > max => "Above volume limit",
                    Some(max) if db == max => "Maximum volume",
                    _ => "",
                });
            }
        }
        if f.view == View::Home && f.notice.is_empty() {
            f.notice.push_str(self.players.media_label());
        }
        let wait = self.keyboard.remaining(now);
        if wait != 0 {
            self.delay = wait;
        }
        self.direct.show(f, &mut self.delay);
        report
    }

    pub(super) fn equipment(
        &mut self,
        mut compression: Option<Compression>,
        defer: bool,
        facts: &Facts<'_>,
        revoked: bool,
    ) -> SceneDisplay {
        let now = facts.now;
        self.log_player_result(&facts.received, now);
        let shortcut = if revoked { None } else { self.shortcut(facts) };
        // Keep the displayed binding alive while a scene change may switch Home.
        let cfg = Arc::clone(&self.model);
        let mut chosen = self.choose(&cfg.pages, shortcut.as_ref(), now);
        if let Some(Button::Handset { role, button }) = chosen.button {
            compression = self.select_key(facts.api, Selection::Named { role, id: button });
            chosen.key = Key::None;
        }
        self.update_scene(chosen.scene, facts);
        let satisfied = self.dispatch(chosen, compression, defer, facts);
        let report = self.show_status(now);
        self.finish_handset(&facts.received, now, compression, satisfied);
        report
    }

    /// A scene or menu change during this turn may have revoked the route.
    pub(super) fn verify_origin(&mut self) {
        let nav = &self.players.navigation;
        if let Some(player) = self.pending.bluetooth {
            let key = std::mem::take(&mut self.player_key);
            let commands = if self.controlling_phone() {
                self.transport_keys()
            } else {
                nav.commands
            };
            if player == self.face.active
                && self.players.bluetooth.owns(player)
                && self.pending.action.is_none()
                && dial::Controls::verify_player(key, self.screen(), commands) == Intent::Player
            {
                self.pending.origin = Origin {
                    label: "Bluetooth".into(),
                    player,
                    key,
                    notice: self.feedback.key(),
                };
                return;
            }
            self.pending.bluetooth = None;
            self.feedback.blocked("Check player route");
        }
        if let Some(order) = &self.pending.action {
            if order.routed() {
                let player = self.face.active;
                let key = std::mem::take(&mut self.player_key);
                if let Some((device, transport)) = player.navigation(true, true)
                    && device == order.device()
                    && dial::Controls::verify_player(key, self.screen(), nav.commands)
                        == Intent::Player
                {
                    self.pending.origin = Origin {
                        label: transport.into(),
                        player,
                        key,
                        ..Default::default()
                    };
                } else {
                    self.pending.action = None;
                    self.feedback.blocked("Check player route");
                    return;
                }
            } else if !self.pending.handset.is_empty() {
                self.pending.origin = Origin {
                    label: std::mem::take(&mut self.handset_key),
                    ..Default::default()
                };
            }
            if matches!(
                order,
                Order::TvKey(_)
                    | Order::ShieldKey(_)
                    | Order::Infrared(_)
                    | Order::TvInput(_)
                    | Order::ReceiverInput(_)
                    | Order::ReceiverMenu(_)
            ) || order.routed()
            {
                self.pending.origin.notice = self.feedback.key();
            }
        }
    }
}
