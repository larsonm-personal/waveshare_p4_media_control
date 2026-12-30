//! One device-owned publication cursor. Clock motion, a local acknowledgement,
//! permission to act and the pixels already shown have different lifetimes.
//! This controller has no socket, token, storage handle or frame pointer.
pub mod dispatch;
mod schedule;
pub use schedule::{Deadlines, Due, Schedule};

mod freshness;
pub use freshness::{Quality, Samples};

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub struct View {
    pub controls: u32,
    pub serial: u64,
    pub picture: u64,
}

impl View {
    /// The session prefix was checked by the HTTP handler. Require the exact
    /// decimal spelling we published, including on the first frame.
    pub fn matches_serial(self, text: &str) -> bool {
        itoa::Buffer::new().format(self.serial) == text
    }
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub struct Operations {
    pub level: u64,
    pub direct: u64,
    pub light: u64,
}
impl Operations {
    fn superseded(self, next: Self) -> Self {
        Self {
            level: if self.level == next.level {
                0
            } else {
                self.level
            },
            direct: if self.direct == next.direct {
                0
            } else {
                self.direct
            },
            light: if self.light == next.light {
                0
            } else {
                self.light
            },
        }
    }
}

#[derive(Default, Debug, Copy, Clone)]
pub struct Input {
    pub submitted: Option<u32>,
    pub local: bool,
    pub turned: bool,
    pub reload: bool,
    pub other_browser: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Receipt {
    Stale,
    Local,
    Accepted,
    Replace,
}

#[derive(Default, Debug, Copy, Clone)]
pub struct Frame {
    pub picture: u64,
    pub controls_changed: bool,
    pub clock_changed: bool,
    pub assets_changed: bool,
    pub moved: bool,
    pub notice_ms: u32,
}
#[derive(Default, Debug, Copy, Clone)]
pub struct Scene {
    pub run: u64,
    pub ticket: u64,
    pub wake: u64,
}

#[derive(Default, Debug, Copy, Clone)]
pub struct Effects {
    pub withdraw: u64,
    pub change_source: bool,
    pub stop_cast: bool,
    pub dispatch_scene: bool,
}

/// Native storage compares public strings and values without lending a
/// document. Route changes also affect a press still at its preflight and
/// the read-only Cast observer, even if the same source returns later.
#[derive(Default, Debug, Clone, Copy)]
pub struct Changes {
    pub values: bool,
    pub keys: bool,
    pub clock_only: bool,
    pub source: bool,
    pub shield: bool,
}

#[derive(Default)]
pub struct Room {
    view: View,
    published_controls: u32,
    held: bool,
    started: bool,
    before: Operations,
    scene: Scene,
    issued: u64,
    busy: bool,
    notice: u64,
    flush: u64,
    expiry: u64,
}

impl Room {
    pub fn boot(&mut self, seed: u32) {
        self.view.controls = seed;
        self.published_controls = seed;
    }
    pub fn view(&self) -> View {
        self.view
    }
    pub fn run(&self) -> u64 {
        self.scene.run
    }
    pub fn busy(&self) -> bool {
        self.busy
    }

    fn invalidate(&mut self) {
        self.view.controls = self.view.controls.wrapping_add(1);
    }
    pub fn publish(&mut self) {
        self.view.serial = self.view.serial.wrapping_add(1);
    }
    pub fn authorized(&mut self) {
        self.invalidate();
        self.published_controls = self.view.controls;
        self.publish();
    }

    /// Atomic with reading the final native local-input flags. Refusal never
    /// consumes a version. Two tabs using the same cookie still compete.
    pub fn begin(&mut self, input: Input, before: Operations) -> Receipt {
        let receipt = if let Some(version) = input.submitted {
            if version != self.view.controls {
                return Receipt::Stale;
            }
            if input.local || input.turned {
                return Receipt::Local;
            }
            self.invalidate();
            if input.other_browser {
                Receipt::Replace
            } else {
                Receipt::Accepted
            }
        } else {
            Receipt::Accepted
        };
        self.started = input.local;
        self.before = before;
        if input.turned || (input.local && !self.held) || input.reload {
            self.invalidate();
        }
        receipt
    }

    /// A complete contact can start and finish between two display polls.
    /// A stationary contact needs no new authorization, redraw or cue.
    pub fn finish(&mut self, held: bool, after: Operations) -> (bool, Operations) {
        let refresh = self.started && (!self.held || !held);
        if self.held && !held {
            self.invalidate();
        }
        self.started = false;
        self.held = held;
        (refresh, core::mem::take(&mut self.before).superseded(after))
    }

    /// Exact comparisons of native labels, lists and asset identifiers are
    /// input facts. Neither a pixel repaint nor a receipt implies a write.
    pub fn commit(&mut self, now: u64, frame: Frame, scene: Scene, action: bool) -> Effects {
        if frame.controls_changed || frame.assets_changed || frame.moved {
            self.invalidate();
        }
        if frame.clock_changed
            || self.view.picture != frame.picture
            || self.published_controls != self.view.controls
        {
            self.publish();
        }
        self.view.picture = frame.picture;
        self.published_controls = self.view.controls;
        if frame.moved {
            self.flush = now.saturating_add(750);
        }
        if frame.notice_ms != 0 {
            self.notice = now.saturating_add(u64::from(frame.notice_ms));
        }
        let change_source = scene.run != self.scene.run;
        let withdraw = if change_source { self.scene.run } else { 0 };
        if change_source {
            self.busy = false;
        }
        // A repaint may shorten a check, but cannot postpone it indefinitely.
        let previous = self.scene.wake;
        // A repaint can arrive after the worker replied but before the
        // sequencer consumes that reply. Never revive an issued ticket.
        let dispatch_scene = action && scene.run != 0 && scene.ticket > self.issued && !self.busy;
        let active = if dispatch_scene {
            self.issued = scene.ticket;
            scene.ticket
        } else if !change_source && self.scene.ticket == scene.ticket {
            scene.ticket
        } else {
            0
        };
        self.scene = Scene {
            ticket: active,
            ..scene
        };
        if !change_source && previous != 0 && scene.run != 0 {
            self.scene.wake = previous.min(scene.wake);
        }
        Effects {
            change_source,
            withdraw,
            stop_cast: scene.run != 0,
            dispatch_scene,
        }
    }

    pub fn accepts(&self, run: u64, ticket: u64) -> bool {
        run != 0 && run == self.scene.run && ticket != 0 && ticket == self.scene.ticket
    }
    pub fn queued(&mut self, run: u64, ticket: u64) -> bool {
        if !self.accepts(run, ticket) {
            return false;
        }
        self.busy = true;
        true
    }
    pub fn delivered(&mut self, run: u64, ticket: u64) -> bool {
        if !self.accepts(run, ticket) {
            return false;
        }
        self.busy = false;
        self.scene.ticket = 0;
        true
    }
    pub fn flushed(&mut self) {
        self.flush = 0;
    }
    pub fn disconnected(&mut self) {
        self.busy = false;
    }
    pub fn restored(&mut self) {
        self.scene = Scene::default();
        self.busy = false;
        self.notice = 0;
        self.flush = 0;
    }

    pub fn observed(
        &mut self,
        changes: Changes,
        presses: &mut crate::routing::Presses,
        diagnostics: &mut crate::monitor::Diagnostics,
    ) {
        if changes.keys || (changes.values && !changes.clock_only) {
            self.invalidate();
        }
        if changes.source || changes.shield {
            presses.route_changed(changes.source);
            diagnostics.stop_watching();
        }
    }
}

#[cfg(test)]
mod tests;
