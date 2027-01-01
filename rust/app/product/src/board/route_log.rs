//! Short, session-owned observations. No discovery, control or extra polling.
use super::{Answer, BrowserId, DeviceReports, Problem, Room};
use crate::prelude::*;
use puck_equipment::{RouteLog, ScreenMark};

#[derive(Default)]
pub(super) struct Trial(Option<(BrowserId, RouteLog)>);

impl Trial {
    pub(super) fn clear(&mut self) {
        self.0 = None;
    }

    pub(super) fn expire(&mut self, now: u64) {
        if self.0.as_ref().is_some_and(|(_, log)| now >= log.expires()) {
            self.clear();
        }
    }

    pub(super) fn owns(&self, id: BrowserId) -> bool {
        self.0.as_ref().is_some_and(|(owner, _)| *owner == id)
    }

    pub(super) fn observe(&mut self, now: u64, reports: &DeviceReports, casting: bool) {
        if let Some((_, log)) = &mut self.0 {
            log.observe(now, reports, casting);
        }
    }

    pub(super) fn status(&self, id: BrowserId, now: u64) -> Option<Json> {
        let (owner, log) = self.0.as_ref()?;
        (*owner == id).then(|| log.status(now))
    }
}

impl Room {
    pub(super) fn route_recording(&mut self, browser: BrowserId, form: &Json) -> Answer {
        let t = now();
        self.routes.expire(t);
        let action = form["action"].text();
        if action == "start" {
            if self.routes.0.is_some() && !self.routes.owns(browser) {
                return Err(Problem::conflict("Another session is comparing inputs."));
            }
            if !self.watch {
                return Err(Problem::conflict("Resume room updates first."));
            }
            let log = RouteLog::start(t, &self.reports, self.casting)
                .ok_or_else(|| Problem::conflict("Wait for a fresh TV reading."))?;
            let result = log.status(t);
            self.routes.0 = Some((browser, log));
            return Ok(result);
        }
        let (_, log) = self
            .routes
            .0
            .as_mut()
            .filter(|(owner, log)| *owner == browser && Some(log.id()) == form["id"].as_u64())
            .ok_or_else(|| Problem::conflict("Comparison ended. Mark a new start."))?;
        match action {
            "download" => Ok(log.export(t)),
            "discard" => {
                self.routes.clear();
                Ok(Json::object())
            }
            action => {
                let mark = ScreenMark::parse(action).ok_or("Choose a comparison action.")?;
                if !log.mark(t, mark) {
                    return Err(Problem::conflict("Comparison stopped. Save or start over."));
                }
                Ok(log.status(t))
            }
        }
    }
}
