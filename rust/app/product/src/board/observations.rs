//! Reconcile worker samples at one instant. An unchanged subscription
//! can keep its connection fresh without renewing evidence for a command.
use super::{Room, equipment::*};
use crate::{
    admin::{Answer, Problem},
    device::timing,
    live::{Outcome, ScenePoll},
    prelude::*,
};
use puck_policy::{
    monitor::Event,
    room::{Changes, Samples},
    scene::Power,
};

fn same_except(a: &Json, b: &Json, key: &str) -> bool {
    a.contains(key)
        && b.contains(key)
        && a.fields().count() == b.fields().count()
        && a.fields().all(|(k, v)| k == key || b.get(k) == Some(v))
}
fn clock_only(a: &Json, b: &Json) -> bool {
    same_except(a, b, "cast")
        && same_except(&a["cast"], &b["cast"], "playback")
        && same_except(
            &a["cast"]["playback"],
            &b["cast"]["playback"],
            "position_ms",
        )
}
fn source_changed(a: &Json, b: &Json, device: &str) -> bool {
    a.contains(device) != b.contains(device)
        || [
            "input", "input_id", "app_id", "revision", "on", "stale", "error",
        ]
        .iter()
        .any(|k| a[device].get(*k) != b[device].get(*k))
}

impl Room {
    pub(super) fn watch_cast(&mut self, enable: bool) -> Answer<()> {
        if !enable {
            if !self.casting {
                return Ok(());
            }
            self.capture.diagnostics.advance(now(), Event::Stop);
            self.casting = false;
            if let Some(cast) = self.devices.get_mut("cast") {
                cast.configure(Json::object(), false);
            }
            if let Some(map) = self.readings.as_object_mut() {
                map.remove("cast");
            }
            return Ok(());
        }
        let shield = self
            .devices
            .get("shield")
            .filter(|s| {
                s.linked()
                    && self.watch
                    && self.cursor.run() == 0
                    && self.frame.cast_ready
                    && !self.casting
            })
            .ok_or_else(|| {
                Problem::conflict("Select the paired Shield and wait for the active app and input.")
            })?;
        if !self.readings["shield"].contains("revision")
            || !self.devices.get("denon").is_some_and(|d| d.live)
            || !shield.live
        {
            return Err(Problem::conflict(
                "Wait for a fresh Shield and receiver reading.",
            ));
        }
        let profile = obj!("host"=>shield.config["host"]);
        let pins = self.control_pins();
        if !pins.current()
            || !self
                .capture
                .diagnostics
                .advance(now(), Event::Watch(pins.captured()))
                .watching
        {
            return Err(Problem::conflict(
                "Wait for the paired Shield and receiver.",
            ));
        }
        if !self.devices.contains_key("cast") {
            self.devices.insert(
                "cast",
                Link::start("cast", self.settings.installed.model.clone())?,
            );
        }
        self.casting = true;
        self.devices
            .get_mut("cast")
            .unwrap()
            .configure(profile, true);
        Ok(())
    }
    fn check_cast(&mut self, values: &mut Json) -> bool {
        if !self.casting {
            return false;
        }
        let cast = &self.devices["cast"];
        let pins = self.control_pins();
        let route = if self.watch && cast.linked() && pins.current() {
            pins.captured()
        } else {
            Default::default()
        };
        if !self
            .capture
            .diagnostics
            .advance(
                now(),
                Event::Update {
                    route,
                    sampled: cast.sample.sampled,
                },
            )
            .watching
        {
            self.cast_message = "Cast stopped. The app, input or connection changed.".into();
        } else if let Some(e) = cast.sample.value["error"].as_str() {
            self.cast_message = e.into();
        } else {
            return false;
        }
        let _ = self.watch_cast(false);
        if let Some(map) = values.as_object_mut() {
            map.remove("cast");
        }
        true
    }
    pub(super) fn observe(&mut self, t: u64) -> bool {
        let _span = timing::Span::new("observe");
        let link = |name: &str| self.devices.get(name).filter(|d| d.linked());
        let at = |name: &str| link(name).map_or(0, |d| d.sample.sampled);
        let ha = link("home_assistant");
        let outlets = ha.map_or(&[][..], |d| d.sample.switches.as_slice());
        let window = Samples {
            watch: self.watch,
            receiver: at("denon"),
            tv: at("tv"),
            shield: at("shield"),
            assistant: at("home_assistant"),
            cast: at("cast"),
            signal: link("denon")
                .filter(|d| d.sample.value.contains("signal"))
                .map_or(0, |d| d.sample.signal_at),
            source: ha.map_or(0, |d| u64::from(d.worker.generation())),
        };
        let quality = self
            .cursor
            .observe(t, window, outlets.iter().copied().map(Some))
            .unwrap_or_default();
        let mut values = Json::object();
        let mut keys = json!({"receiver":[],"tv":[],"shield":[],"disc":[],"tv_inputs":[]});
        for (name, live) in [
            ("denon", quality.receiver),
            ("tv", quality.tv),
            ("shield", quality.shield),
            ("home_assistant", quality.assistant),
            ("cast", quality.cast),
        ] {
            let Some(d) = self.devices.get_mut(name) else {
                continue;
            };
            d.live = live;
            if !d.linked() || d.sample.sampled == 0 {
                continue;
            }
            if !live {
                values[name] = obj!("stale"=>true);
                continue;
            }
            let sample = &d.sample;
            values[name] = sample.value.clone();
            if name == "denon" && sample.value.contains("signal") && !quality.signal {
                values[name].as_object_mut().unwrap().remove("signal");
                values[name].set("compression_limit", "Wait for a fresh signal");
            }
            if name == "home_assistant" {
                for entry in &sample.switches {
                    let i = entry.slot as usize;
                    if let Some(role) = self.settings.installed.model.switches().get(i)
                        && quality.unavailable[i / 64] & (1 << (i % 64)) != 0
                    {
                        values[name][&role.id].set("state", "unavailable");
                    }
                }
                values["lighting_scenes"] = sample.keys.clone();
                values.set("ir_ready", true);
            } else if name != "cast" && sample.keys.is_array() {
                keys[if name == "denon" { "receiver" } else { name }] = sample.keys.clone();
            }
            if name == "tv" && sample.value["on"].enabled() {
                keys["tv_inputs"] = Json::Array(
                    sample
                        .inputs
                        .fields()
                        .map(|(name, _)| Json::from(name))
                        .collect(),
                );
            }
        }
        let changed = self.readings != values;
        let controls = self.keys != keys;
        if changed || controls {
            let clock = changed && !controls && clock_only(&self.readings, &values);
            let check = changed && !clock;
            self.cursor.observed(
                Changes {
                    values: changed,
                    keys: controls,
                    clock_only: clock,
                    source: check
                        && (source_changed(&self.readings, &values, "denon")
                            || source_changed(&self.readings, &values, "tv")),
                    shield: check && source_changed(&self.readings, &values, "shield"),
                },
                &mut self.presses,
                &mut self.capture.diagnostics,
            );
        }
        if !self.check_cast(&mut values) && !changed && !controls {
            return false;
        }
        self.readings = values;
        self.keys = keys;
        true
    }
    pub(super) fn sample_scene(&self, t: u64) -> ScenePoll {
        let mut sample = ScenePoll::default();
        for (&name, d) in &self.devices {
            sample.occupied |= d.worker.scene_pending();
            if !d.linked() {
                continue;
            }
            let at = d.sample.sampled;
            let observed = at != 0 && at <= t;
            match name {
                "denon" => {
                    sample.receiver = true;
                    sample.denon = at;
                    if observed {
                        sample.signal = d.sample.signal_at;
                    }
                }
                "tv" => {
                    sample.television = true;
                    sample.tv = at;
                }
                "tv_power" => sample.tv_power = true,
                "home_assistant" if observed => {
                    let roles = self.settings.installed.model.switches();
                    sample.switches = roles
                        .iter()
                        .map(|role| u8::from(d.config["switches"].contains(&role.id)))
                        .collect();
                }
                _ => {}
            }
        }
        sample
    }
    pub(super) fn collect(&mut self, expired: bool) {
        let mut routed = None;
        let mut changed = expired;
        // Process the receiver preflight only after seeing every subscription
        // that could have changed during the receiver's round trip.
        for name in [
            "cast",
            "denon",
            "discovery",
            "home_assistant",
            "shield",
            "tv",
        ] {
            let Some(d) = self.devices.get_mut(name) else {
                continue;
            };
            let last = d.sample.sampled;
            let (updated, result) = d.worker.read(&mut d.sample);
            if updated {
                if d.sample.heartbeat && d.live {
                    continue;
                }
                changed = true;
                if name == "denon" && last != d.sample.sampled {
                    self.capture.observe(&d.sample, now());
                }
                if name == "home_assistant" {
                    let items = &mut d.sample.switches;
                    let quality =
                        self.dial
                            .observe_switches(items, u64::from(d.worker.generation()), now());
                    for (i, item) in items.iter_mut().enumerate() {
                        item.power = quality.get(i).copied().unwrap_or(Power::Unknown);
                    }
                }
            }
            let Some(done) = result else { continue };
            if name == "denon" && self.dial.level_wake() != 0 {
                self.pending.refresh = true;
            }
            match done.job.op {
                Op::Guard => {
                    let job = done.job;
                    if let Reservation::Scene { run, ticket } = job.reservation
                        && self.cursor.busy()
                        && self.cursor.accepts(run, ticket)
                    {
                        if done.response.delivery == Outcome::Checked && job.sources.current() {
                            self.dispatch(job);
                        } else {
                            self.deliver(&job, Response::default());
                        }
                    }
                }
                Op::Route => routed = Some(done),
                Op::Send => self.deliver(&done.job, done.response),
                _ => self.received(name, done),
            }
        }
        if (changed && self.observe(now()))
            || self.pending.receipts.level != Outcome::None
            || self.pending.receipts.buttons.has_direct_result()
            || self.pending.scene.is_some()
        {
            self.pending.refresh = true;
        }
        if let Some(Completion { mut job, response }) = routed {
            if self.cursor.run() != 0
                || !self.watch
                || job.submitted.is_none()
                || response.delivery != Outcome::Checked
                || job.expires <= now()
                || !job.sources.current()
            {
                self.deliver(&job, Response::failed("Player changed or unavailable."));
            } else {
                job.op = Op::Send;
                self.dispatch(job);
            }
        }
    }
}
