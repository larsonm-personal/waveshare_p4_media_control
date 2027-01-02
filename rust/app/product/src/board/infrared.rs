//! Private card and authenticated Webmin share one room-owned practice session.
use super::*;
use crate::platform::task;
use puck_config::settings::RECORDER;
use puck_profiles::infrared::{Library, Reference};

fn library() -> std::result::Result<Library, &'static str> {
    Library::open(&Nvs, crate::platform::random::bytes)
}

fn references(wheel: &Json, library: &Library) -> Vec<Reference> {
    let mut refs = Vec::new();
    for (role, choice) in wheel["remotes"].fields() {
        let route = &choice["ir"];
        if route["destination"] == RECORDER && choice["mode"] != "ip_only" {
            for (_, token) in route["commands"].fields() {
                if let Some(b) = library.approved(role, token.text()) {
                    refs.push(b.reference);
                }
            }
        }
    }
    refs
}

impl Room {
    pub(super) fn recorder_menu(&self) -> Json {
        let mut list = Vec::new();
        if let Ok(library) = library() {
            for button in library.buttons() {
                if let Some((target, token)) = button.approval() {
                    list.push(json!({"role":target.role(), "token":token, "label":format!("{} / {}",button.remote,button.name)}));
                }
            }
        }
        json!({"destination":RECORDER, "buttons":list})
    }

    pub(super) fn check_recorder(&self, form: &Json) -> Answer<()> {
        let mut current = None;
        for (role, choice) in form["selected"]["remotes"].fields() {
            let route = &choice["ir"];
            if route["destination"] != RECORDER {
                continue;
            }
            let library = current
                .get_or_insert_with(library)
                .as_ref()
                .map_err(|e| Problem::conflict(*e))?;
            for (_, token) in route["commands"].fields() {
                if library.approved(role, token.text()).is_none() {
                    return Err(Problem::conflict(
                        "Missing tested button. Clear it or choose a new recording.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn record_button(&mut self, role: &str, token: &str) -> bool {
        self.cursor.run() == 0
            && !self.cursor.busy()
            && !self.dial.direct.busy()
            && library().is_ok_and(|lib| self.infrared.recorder.press(&lib, role, token))
    }

    pub(super) fn open_ir(&mut self, deadline: u64) {
        let library = library();
        let bindings = library
            .as_ref()
            .map(|lib| references(self.settings.wheel(), lib))
            .unwrap_or_default();
        self.infrared.open(
            deadline.min(now() + 180_000),
            library,
            self.draft_version(),
            bindings,
            Arc::downgrade(&self.settings.media.ir_index),
        );
        self.paint_ir();
    }

    pub(super) fn close_ir(&mut self) {
        if self.infrared.active() {
            self.infrared.close();
            self.dismiss_card();
        }
    }

    fn paint_ir(&mut self) {
        let Some(view) = self.infrared.view() else {
            self.dismiss_card();
            return;
        };
        let guard = DisplayLock::take();
        self.begin_card(&guard, &view.title);
        // Two maximum-width names can overflow even at the smallest font.
        // A review must show the complete identity before confirmation.
        if self.infrared.busy() {
            self.card.status_line(&guard, &view.detail);
            self.card.label(&guard, -67, 18, &view.hint);
        } else if view.detail.len() > 18
            && let Some((remote, button)) = view.detail.split_once(" / ")
        {
            self.card.label(&guard, -113, 20, remote);
            self.card.label(&guard, -86, 20, button);
            self.card.label(&guard, -57, 18, &view.hint);
        } else {
            self.card.label(&guard, -102, 20, &view.detail);
            self.card.label(&guard, -67, 18, &view.hint);
        }
        let labels = view.labels().collect::<Vec<_>>();
        for (i, label) in labels.iter().enumerate() {
            let row = i / 2;
            let y = -6 + row as i32 * 68;
            let wide = i.is_multiple_of(2) && i + 1 == labels.len();
            let half = if row == 2 { 76 } else { 91 };
            let x = if wide {
                0
            } else if i.is_multiple_of(2) {
                -half
            } else {
                half
            };
            // Separate the one-shot test from both target selection and
            // observations. A second tap must not submit another decision.
            let y = if self.infrared.testing() && i == 2 {
                130
            } else {
                y
            };
            self.card.button(
                &guard,
                i + 1,
                (x, y),
                if wide { 254 } else { 2 * half - 10 },
                label,
            );
        }
    }

    fn select_ir(
        &mut self,
        revision: u32,
        index: usize,
        names: Option<(&str, &str)>,
    ) -> Answer<()> {
        if self.infrared.expired(now()) {
            self.close_ir();
            return Err(Problem::conflict("IR session expired."));
        }
        // draft_version pins both the public selection and installed
        // equipment. The guide exclusively owns library edits until close.
        if !self.infrared.current_route(&self.draft_version())
            || (self.infrared.testing()
                && (self.cursor.run() != 0 || self.cursor.busy() || self.dial.direct.busy()))
        {
            self.close_ir();
            return Err(Problem::conflict("Room changed. Reopen IR practice."));
        }
        let job = self
            .infrared
            .choose(revision, index, names, |pending| {
                let result = pending.commit(&Nvs);
                Media::sync();
                result
            })
            .map_err(Problem::conflict)?;
        if let Some(job) = job {
            // A failed start drops the sender. Poll resolves it without
            // replacing any saved button or blocking the room task.
            if task::start("ir-search", 65536, 2, move || {
                job.run(now, || WAKE.signal());
                WAKE.signal();
            })
            .is_err()
            {
                self.infrared.poll();
            }
        }
        self.paint_ir();
        Ok(())
    }

    pub(super) fn ir_input(&mut self, pressed: Option<usize>, steps: i32) {
        if self.infrared.expired(now())
            || ((steps != 0 || self.infrared.busy())
                && !self.infrared.current_route(&self.draft_version()))
        {
            self.close_ir();
        } else if self.infrared.turn(steps) {
            // Replacing the controls retires both queued and held presses,
            // including a press at the first or last page.
            self.paint_ir();
        } else if let Some(index) = pressed.and_then(|n| n.checked_sub(1)) {
            // Honor Back/End against the layout the user actually touched.
            // Both retire the worker before a queued result can be published.
            let _ = self.select_ir(self.infrared.revision(), index, None);
        } else if self.infrared.poll() {
            // Progress retains the same revision and Back/End layout.
            // Rebuilding those controls between touch down and release
            // used to discard the operator's cancellation.
            if self.infrared.busy() {
                if let Some(view) = self.infrared.view() {
                    self.card.status_line(&DisplayLock::take(), &view.detail);
                }
            } else {
                self.paint_ir();
            }
        }
    }

    pub(super) fn ir_learning(&mut self, deadline: u64, form: &Json) -> Answer {
        match form["action"].text() {
            "open" if !self.infrared.active() => {
                self.idle()?;
                self.open_ir(deadline);
            }
            "open" | "status" => {}
            "choose" => {
                let version = form["revision"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or("Missing IR revision.")?;
                let index = form["choice"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("Missing IR choice.")?;
                let names = (form.contains("remote") || form.contains("button"))
                    .then(|| (form["remote"].text(), form["button"].text()));
                self.select_ir(version, index, names)?;
            }
            _ => return Err("Unknown IR request.".into()),
        }
        let Some(view) = self.infrared.view() else {
            return Ok(json!({"active":false}));
        };
        let choices = view.labels().collect::<Vec<_>>();
        Ok(
            json!({"active":true,"revision":self.infrared.revision(),"title":view.title,
            "detail":view.detail,"hint":view.hint,"choices":choices,"names":view.names,"recordings": self.infrared.recorder.count}),
        )
    }
}
