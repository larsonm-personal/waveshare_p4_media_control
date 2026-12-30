//! Lighting scenes are one-shot actions. The room logs one request and
//! one terminal result. A missing reply never schedules a second press.
use super::Log;
pub use puck_policy::direct::LightingResult;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct LightFeedback {
    active: Option<String>,
    notice: &'static str,
}

impl LightFeedback {
    pub fn pending(&self) -> bool {
        self.active.is_some()
    }

    pub fn notice(&self) -> &'static str {
        self.notice
    }

    pub fn start(&mut self, role: String, now: u64, log: &mut Log) {
        log.line(now, format!("Request HA lighting scene {role}"));
        self.active = Some(role);
        self.notice = "";
    }

    pub fn finish(&mut self, result: LightingResult, now: u64, log: &mut Log) -> bool {
        let Some(role) = self.active.take() else {
            return false;
        };
        let (message, notice) = match result {
            LightingResult::Accepted => ("accepted", "Lights accepted"),
            LightingResult::Refused => ("refused", "Lights refused"),
            LightingResult::Uncertain => ("uncertain. No retry", "Lights uncertain"),
        };
        self.notice = notice;
        log.line(now, format!("HA lighting scene {role} {message}"));
        true
    }
}

#[derive(Default)]
pub struct Lights {
    pub linked: BTreeSet<String>,
    feedback: LightFeedback,
    until: u64,
}

impl Lights {
    pub fn pending(&self) -> bool {
        self.feedback.pending()
    }

    pub fn notice(&self, now: u64) -> Option<&'static str> {
        (now < self.until).then_some(self.feedback.notice())
    }

    pub fn press(&mut self, role: &str, now: u64, log: &mut Log) {
        self.feedback.start(role.to_owned(), now, log);
        self.until = 0;
    }

    pub fn finish(&mut self, result: LightingResult, now: u64, log: &mut Log) {
        if self.feedback.finish(result, now, log) {
            self.until = now.saturating_add(puck_policy::direct::NOTICE);
        }
    }
}
