//! Project observations into the visible home scene and player controls.
//! A single route lookup covers source identity and TV ownership together.
use super::*;
use puck_dial::model::Controls;
use puck_policy::routing::{Reading as SourceReading, Route};

impl Host {
    pub fn room_off(&self, now: u64) -> bool {
        self.seen.receiver.at(now) == Power::Off
            && self.seen.tv.at(now) == Power::Off
            && self
                .cfg
                .plan
                .before_power_change
                .iter()
                .all(|x| self.seen.outlet(x.slot).at(now) == Power::Off)
    }
    pub fn off(&self, now: u64) -> bool {
        self.shutting_down() || (self.following() && self.room_off(now))
    }
    fn route_at(&self, now: u64) -> Route {
        self.routes.resolve(SourceReading {
            input: route_key(self.seen.input.text(now)),
            port: &self.seen.active_tv_source(now).input,
            selected: (!self.following()).then(|| self.target.route()),
            ..Default::default()
        })
    }

    pub fn tv_route_matches(&self, now: u64) -> bool {
        !self.route_at(now).mismatch
    }

    /// Both Home and player routing require a current receiver input.
    /// An explicitly selected scene may omit its input on the Home page.
    fn observed_route(&self, now: u64) -> Option<Route> {
        if self.receiver_pending
            || self.input_pending
            || self.seen.receiver.at(now) != Power::On
            || self.seen.input.predates(self.seen.receiver.since())
        {
            return None;
        }
        let route = self.route_at(now);
        (!route.mismatch).then_some(route)
    }

    pub fn home_scene(&self, now: u64) -> &str {
        if !self.can_reconfigure() || self.shutting_down() {
            return "";
        }
        let Some(route) = self.observed_route(now) else {
            return "";
        };
        if self.following() {
            return self.cfg.scene_id(route.unique);
        }
        let input = self.seen.input.text(now);
        if !self.target.input.is_empty() && route_key(input) != route_key(&self.target.input) {
            return "";
        }
        &self.target.id
    }

    pub fn route(&mut self, now: u64) -> Scene {
        if !self.receiver_pending
            && !self.input_pending
            && self.progress().status == Status::Confirmed
        {
            self.observe(None, now);
        }
        let Some(route) = self.observed_route(now) else {
            return Scene::Off;
        };
        let input = self.seen.input.text(now);
        if input.is_empty() {
            return Scene::Off;
        }
        if self.following() {
            return route.active;
        }
        if self.target.input.is_empty() || route_key(&self.target.input) != route_key(input) {
            return Scene::Off;
        }
        self.target.playback
    }

    fn navigation_for(
        &self,
        now: u64,
        route: &Route,
        current: bool,
    ) -> Option<(&'static str, &'static str)> {
        if !self.connected()
            || self.shutting_down()
            || self.receiver_pending
            || self.input_pending
            || self.seen.receiver.at(now) != Power::On
            || self.seen.tv.at(now) == Power::Off
            || route.mismatch
            || route.active != self.routed
        {
            return None;
        }
        self.routed
            .navigation(current, self.routed == Scene::Roku && self.roku_ir)
    }

    pub fn navigation(&self, now: u64) -> Option<(&'static str, &'static str)> {
        let current = self.player.current(self.routed, &self.seen, now);
        self.navigation_for(now, &self.route_at(now), current)
    }

    pub fn controls(&self, now: u64) -> Controls {
        let volume = !self.shutting_down()
            && !self.receiver_pending
            && self.seen.receiver.at(now) == Power::On;
        if !volume {
            return Controls::default();
        }
        let route = self.route_at(now);
        let current = self.player.current(self.routed, &self.seen, now);
        let playback = !self.seen.input.text(now).is_empty() && !route.mismatch && current;
        Controls {
            volume,
            playback,
            navigation: self.navigation_for(now, &route, current).is_some(),
        }
    }
    pub fn playing(&self, now: u64) -> bool {
        self.controls(now).playback && self.player.clock.playing_at(now)
    }
    pub fn available(&self, now: u64) -> bool {
        self.connected()
            && !self.pending()
            && !self.receiver_pending
            && !self.input_pending
            && !self.shutting_down()
            && self.seen.receiver.at(now) != Power::Unknown
    }
}
