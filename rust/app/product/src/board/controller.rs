//! The only writer to the live dial. Each iteration drains equipment
//! replies and GPIO edges before admitting a request from the browser.
use super::*;
use crate::{
    device::timing::{self, Span},
    lvgl::Metrics,
};
use puck_config::files::{Edit, LocalEdit};
use puck_policy::room::{Deadlines, Receipt, Schedule};
use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};

/// Everything that must leave the display lock before storage and device IO.
struct Presentation {
    frame: Publication,
    effects: live::Effects,
    retired: policy::Operations,
    picture: u64,
    browser_owner: Option<u32>,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    player_owner: u32,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    hold: bool,
}

impl Room {
    fn remember(&mut self, changes: &LocalEdit) -> Result<()> {
        let _save = Span::new("localSave");
        let edit = {
            let _encode = Span::new("encodeWheel");
            Edit::local(&self.settings.installed, changes)?
        };
        self.settings.install(edit, Default::default())?;
        self.message = "Settings saved.".into();
        Ok(())
    }
    fn commit_frame(
        &mut self,
        mut frame: Publication,
        outcome: &live::Effects,
        t: u64,
        picture: u64,
    ) -> policy::Effects {
        frame.casting = self.casting && frame.cast_ready;
        let view = policy::Frame {
            picture,
            notice_ms: frame.notice as u32,
            controls_changed: !frame.same_controls(&self.frame),
            report_changed: frame.scene.check != self.frame.scene.check
                || frame.feedback != self.frame.feedback
                || frame.casting != self.frame.casting
                || frame.playing != self.frame.playing,
            assets_changed: self.displayed_assets != self.settings.revision(),
            moved: outcome.position.is_some(),
        };
        if view.controls_changed || view.report_changed {
            self.snapshots.invalidate_controls();
        }
        let scene = if self.dial.scene.pending() {
            let p = self.dial.scene.host.progress();
            policy::Scene {
                run: p.run,
                ticket: p.ticket,
                wake: p.wake,
            }
        } else {
            policy::Scene::default()
        };
        self.settings
            .revision()
            .clone_into(&mut self.displayed_assets);
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if view.controls_changed || view.assets_changed {
            hid::invalidate();
        }
        self.frame = frame;
        self.cursor
            .commit(t, view, scene, outcome.scene_action.is_some())
    }
    /// Called while holding the display lock, after draining local touch events.
    fn admit(
        &mut self,
        browser: Option<(BrowserId, u32)>,
        steps: i32,
        reload: bool,
    ) -> Answer<Option<u32>> {
        let admission = policy::Input {
            submitted: browser.map(|(_, version)| version),
            other_browser: browser.is_some_and(|(id, _)| Some(id) != self.control_browser),
            local: self.dial.local_contact(),
            turned: steps != 0 || browser.is_some() && controls::pending(),
            reload,
        };
        let before = self.operations();
        let receipt = self.cursor.begin(admission, before);
        match receipt {
            Receipt::Stale => return Err(Problem::conflict("The room changed. Tap again.")),
            Receipt::Local => return Err(Problem::conflict("Puck in use. Try again.")),
            Receipt::Replace | Receipt::Accepted => {}
        }
        let Some((id, _)) = browser else {
            return Ok(None);
        };
        if receipt == Receipt::Replace {
            self.control_browser = Some(id);
            controls::takeover();
        }
        let owner = controls::epoch().load(Acquire);
        self.message.clear();
        self.pairings.open_form.clear();
        Ok(Some(owner))
    }

    /// Queue persistence and network effects for the caller. No worker waits
    /// for the panel, and no device IO runs inside this critical section.
    fn present(
        &mut self,
        update: Update,
        steps: i32,
        browser: Option<(BrowserId, u32)>,
        t: u64,
    ) -> Answer<Presentation> {
        let display_lock = DisplayLock::take();
        self.dial.collect(&self.widget);
        let browser_owner = self.admit(browser, steps, update.reload)?;
        // A private reveal resets the timer without changing the public
        // control version or announcing the tap to other browsers.
        if self.password.pressed(&display_lock) {
            self.dial.local_activity();
        }
        let input = update.input;
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        let input = if browser.is_none()
            && matches!(
                input,
                Some(Action::Usage(_) | Action::Shortcut(_) | Action::Playback(_))
            ) {
            // Touch may have arrived between decoding and collecting the panel.
            if self.dial.local_contact() || controls::pending() {
                None
            } else {
                controls::takeover();
                input
            }
        } else {
            input
        };
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        let player_owner = controls::epoch().load(Acquire);
        let facts = live::Facts {
            now: t,
            received: update.receipts,
            input,
            pairing: update.pairing.as_ref(),
            restore_failed: update.restore_failed,
            settings_failed: update.settings_failed,
            readings: update.refresh.then(|| self.reports.for_dial()),
            api: Some(&self.reports.keys),
            scene: update.scene.as_ref(),
            network: (update.reload || update.network_changed).then_some(&self.network),
            role: self.frame.role,
            positions: (!update.reload && (self.frame.role.is_empty() || update.position))
                .then_some(self.settings.positions.views()),
        };
        let receiver = self.devices.get(Endpoint::Denon);
        let wait = receiver.is_some_and(|d| d.worker.busy());
        let observed = receiver.map(|d| &d.sample);
        let mut pins = self.control_pins();
        if let Some(link) = self.devices.get(Endpoint::Assistant).filter(|d| d.linked()) {
            pins.assistant = link.worker.link_pin();
        }
        self.dial.touch_sources(pins.latest());
        if steps != 0 {
            self.dial.turn(steps);
        }
        self.dial.level_input(
            observed.map_or(0, |s| s.sampled),
            observed.map_or(0, |s| s.received),
            (facts.received.level != live::Outcome::None).then_some(self.level_evidence),
            observed.map_or(0, |s| u64::from(s.generation)),
            observed.map_or(0, |s| s.signal_at),
        );
        let (frame, effects) = {
            let _decision = Span::new("decision");
            self.dial
                .update(
                    &facts,
                    wait,
                    update.reload.then_some(&self.settings.installed),
                    Some(&Metrics),
                )
                .map_err(|_| "Unable to render the dial.")?
        };
        #[cfg(feature = "panel-stats")]
        let changed = !self.dial.damage.is_empty();
        self.dial.publish(&mut self.widget);
        #[cfg(feature = "panel-stats")]
        crate::device::graphics::publish(display_lock.acquired_at(), changed);
        let after = self.operations();
        let (refresh, retired) = self.cursor.finish(self.dial.local_contact(), after);
        if refresh {
            self.refresh_timer.ready(&display_lock);
        }
        self.password.update(
            &display_lock,
            self.dial.login_slot(),
            &self.settings.saved,
            t,
        );
        controls::DISPLAY_PENDING.store(self.dial.has_input(), Release);
        let picture = self.dial.presenter.serial();
        Ok(Presentation {
            frame,
            effects,
            retired,
            picture,
            browser_owner,
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            player_owner,
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            hold: browser.is_none() && matches!(input, Some(Action::Usage(_))),
        })
    }

    fn withdraw(&self, retired: policy::Operations) {
        if retired.level != 0
            && let Some(d) = self.devices.get(Endpoint::Denon)
        {
            d.worker.revoke(Cancellation::Level(retired.level));
        }
        if retired.direct != 0 {
            for d in self.devices.values() {
                d.worker.revoke(Cancellation::Direct(retired.direct));
            }
        }
        if retired.light != 0
            && let Some(d) = self.devices.get(Endpoint::Assistant)
        {
            d.worker.revoke(Cancellation::Light(retired.light));
        }
    }

    /// Success installs a replacement frame through configure(). On failure
    /// the current frame remains valid and the next tick reports the error.
    fn restore_defaults(&mut self, t: u64) -> Answer<bool> {
        if self
            .settings
            .restore()
            .and_then(|_| self.settings.assistant_files(true))
            .is_ok()
        {
            self.bind_all();
            self.cancel_attempt();
            self.pairings.enrollment = None;
            self.pending = Update::default();
            self.cursor.restored();
            self.observe(t);
            self.configure()?;
            self.record("Factory pages and room settings restored. Pairings kept.");
            return Ok(true);
        }
        self.record("Could not restore defaults.");
        self.pending.restore_failed = true;
        Ok(false)
    }
    fn save_edit(&mut self, changes: &LocalEdit) -> bool {
        if self.remember(changes).is_err() {
            self.editor_generation += 1;
            self.controls.fetch_add(1, AcqRel);
            self.pending.reload = true;
            self.pending.refresh = true;
            if changes.needs_settings() {
                self.pending.input = Some(Action::Page(Tab::Settings));
            }
            self.pending.settings_failed = true;
            self.message = "Settings not saved. Check storage.".into();
            self.record(self.message.clone());
            return false;
        }
        self.dial.adopt(self.settings.installed.model.clone());
        true
    }

    pub(super) fn advance(
        &mut self,
        update: Update,
        steps: i32,
        browser: Option<(BrowserId, u32)>,
    ) -> Answer<()> {
        self.advance_owned(update, steps, browser).map(|_| ())
    }

    pub(super) fn advance_owned(
        &mut self,
        update: Update,
        steps: i32,
        browser: Option<(BrowserId, u32)>,
    ) -> Answer<Option<u32>> {
        let t = now();
        let reload = update.reload;
        let Presentation {
            frame,
            mut effects,
            retired,
            picture,
            browser_owner,
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            player_owner,
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            hold,
        } = self.present(update, steps, browser, t)?;
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if browser.is_some() || reload {
            self.release_player();
        }
        if reload {
            let remotes = &self.settings.installed.wheel["remotes"];
            self.settings.positions.install(remotes, |role| {
                self.dial
                    .panel
                    .installed(role)
                    .map(|installed| installed.record.profile.image.sha256.as_str())
            });
        }
        self.withdraw(retired);
        if effects.restore && self.restore_defaults(t)? {
            return Ok(None);
        }
        if effects.pair.effect != puck_policy::dial::pairing::Effect::None {
            self.pairing(mem::take(&mut effects.pair), browser.is_some());
        }
        if let Some(position) = effects.position {
            self.settings
                .positions
                .remember(frame.role, &position.write())?;
        }
        if let Some(changes) = effects.settings.as_ref()
            && !self.save_edit(changes)
        {
            return Ok(None);
        }
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if effects.bluetooth.is_some() {
            self.deliver_player(mem::take(&mut effects.origin), player_owner, hold);
        }
        if let Some(order) = effects.action.take() {
            self.send(
                order,
                !effects.handset.is_empty(),
                0,
                browser_owner,
                mem::take(&mut effects.origin),
            );
        }
        if effects.stop_turns {
            self.message = "Check the volume limit and receiver state.".into();
        }
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if frame.dark != self.frame.dark {
            self.bluetooth_power(frame.dark);
        }
        let event = self.commit_frame(frame, &effects, t, picture);
        if event.stop_cast && self.casting {
            self.watch_cast(false)?;
            self.cast_message = "Cast stopped for a scene change.".into();
            self.pending.refresh = true;
        }
        if event.change_source {
            self.controls.fetch_add(1, AcqRel);
        }
        if event.withdraw != 0 {
            for d in self.devices.values() {
                d.worker.revoke(Cancellation::Scene(event.withdraw));
            }
        }
        self.trace(&effects);
        if event.dispatch_scene
            && let Some(order) = effects.scene_action
        {
            self.send(
                order,
                false,
                self.cursor.run(),
                None,
                live::Origin::default(),
            );
        }
        for line in effects.output {
            self.record(line);
        }
        if !effects.feedback.is_empty() {
            self.message = effects.feedback;
        }
        timing::mark("present", self.cursor.view().picture as u32);
        Ok(browser_owner)
    }

    fn schedule(&mut self, t: u64, consume: bool) -> Schedule {
        let clocks = Deadlines {
            setup: self
                .pairings
                .review
                .window()
                .map_or(0, |window| window.deadline),
            attempt: self
                .pairings
                .attempt
                .as_ref()
                .and_then(pairing::Attempt::deadline)
                .unwrap_or(0),
            password: self.password.deadline(),
            display: self.dial.display_deadline(),
            capture: self.capture.deadline(),
            #[cfg(feature = "board")]
            network: self.settings.media.radio.next_check(),
            #[cfg(not(feature = "board"))]
            network: 0,
            pending: !self.pending.empty(),
            delivery: self.pending.scene.is_some(),
            watch: self.watch,
            level: self.dial.volume.session.deadline().unwrap_or(0),
            turns: self.dial.level_wake(),
            retry: self.dial.direct.control.deadline(),
        };
        self.cursor.schedule(t, clocks, consume)
    }
    fn next_tick(&mut self) -> u32 {
        let t = now();
        let delay = self.schedule(t, false).delay;
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if self.repeat_player(t) {
            return delay.min(20);
        }
        delay
    }

    pub(super) fn tick(&mut self, web: &mut inbox::Listener) -> u32 {
        // Retire edges during a modal review. They cannot approve it or
        // open maintenance after the user returns to the room.
        let power = controls::power();
        let mut span = Span::new("tick");
        span.acquired();
        #[cfg(feature = "update-trial")]
        if self.startup.checking() {
            if self.startup.tick(&DisplayLock::take(), now()).is_some() {
                crate::platform::task::restart();
            }
            if self.startup.checking() {
                return 20;
            }
        }
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if !self.frame.dark {
            self.poll_player();
        }
        if self.card_input(web) {
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            self.release_player();
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            if !self.bluetooth.active() {
                self.links.input_saved = None;
                hid::suspend(&mut self.hid);
            }
            return 20;
        }
        let woke = power && !self.in_setup() && self.dial.wake_panel();
        // The isolated trial has no maintenance menu. Provide the same
        // local access screen when the Webmin login row is unavailable.
        #[cfg(feature = "network-trial")]
        if power && !woke && self.network.ip.is_empty() {
            self.open_access();
            return 20;
        }
        #[cfg(feature = "board")]
        if self.maintenance_input(power && !woke) {
            #[cfg(feature = "board-ble")]
            {
                self.release_player();
                hid::suspend(&mut self.hid);
            }
            return 20;
        }
        let before = self.schedule(now(), false).due;
        if before.close_setup {
            self.end_setup();
        }
        self.collect(before.observe);
        let t = now();
        self.capture.tick(t);
        self.routes.expire(t);
        let due = self.schedule(t, true).due;
        if due.cancel_attempt {
            self.expire_attempt();
        }
        if due.flush {
            let _save = Span::new("save");
            self.settings.flush();
        }
        if due.notice {
            self.pending.refresh = true;
        }
        if due.retry {
            self.pending.receipts.buttons.retry = true;
        }
        if due.scene_poll || due.disconnected {
            let kind = if due.scene_poll {
                self.pending.refresh = true;
                SceneUpdate::Poll(self.sample_scene(now()))
            } else {
                SceneUpdate::Disconnected
            };
            self.pending.scene = Some(SceneEvent {
                run: self.cursor.run(),
                kind,
            });
        }
        let steps = controls::steps();
        if steps != 0 {
            timing::mark("turn", steps as u32);
        }
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        if !self.frame.dark {
            hid::poll(self, steps == 0 && !power && !due.display);
            self.reconnect_bluetooth(t);
        }
        if steps == 0 && self.pending.empty() && !due.level && !due.display && !woke {
            if !controls::DISPLAY_PENDING.load(Acquire) && !due.password {
                return self.next_tick();
            }
            let display_lock = DisplayLock::take();
            // Let present() count a private tap before consuming it. Hiding
            // the password on its own timer is not user activity.
            if !self.password.due(&display_lock, t)
                && !self.widget.waiting()
                && !self.dial.has_input()
            {
                controls::DISPLAY_PENDING.store(false, Release);
                drop(display_lock);
                return self.next_tick();
            }
        }
        let update = mem::take(&mut self.pending);
        if let Err(e) = self.advance(update, steps, None) {
            self.record(e.message);
        }
        self.next_tick()
    }
}
