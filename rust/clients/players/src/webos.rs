use super::*;
use crate::value::Document;
use json_values::{Json, JsonExt, json};
use player_wire::webos::{Context, Event, Query, Registration, Setting, Source, Stage};
use std::collections::BTreeMap;

use std::sync::Arc;

/// The driver owns the sockets. Room snapshots share the input table
/// until the TV announces a different set of ports or labels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub model: String,
    pub power: String,
    pub app: String,
    pub sound: String,
    pub on: Option<bool>,
    pub inputs: Arc<BTreeMap<String, String>>,
    pub input: String,
    /// A foreground app alone cannot distinguish a built-in app from
    /// an external input until the port list arrives and is unambiguous.
    pub input_unresolved: bool,
    pub buttons: bool,
}
impl Reading {
    pub fn keys(&self) -> impl Iterator<Item = &'static str> {
        let available = self.on == Some(true) && self.buttons;
        player_wire::webos::keys().filter(move |_| available)
    }
}

/// The source is fixed for the duration of the settings request. The
/// values and per-setting issues are ready for the Webmin settings form.
pub struct Picture {
    pub model: String,
    pub input: String,
    pub app: String,
    pub sound: String,
    pub settings: Json,
}

#[derive(Default)]
pub struct Client {
    peer: Peer,
    control: WebSocket,
    input: WebSocket,
    pub key: Zeroizing<String>,
    reading: Reading,
    // Keep conflicts until the next complete list, even if a later
    // row repeats one of the IDs. None means several ports claim the app.
    ports: BTreeMap<String, Option<String>>,
    have_inputs: bool,
    next_input: u64,
    serial: u32,
    switch_refused: bool,
    pub revision: u32,
    collecting: String,
    settings: Json,
    scratch: Document,
}

impl Client {
    pub fn connected(&self) -> bool {
        self.control.connected() && !self.key.is_empty()
    }
    /// Poll again before treating the current route as a fresh sample.
    pub fn receiving(&self) -> bool {
        self.control.fragment.is_some() || self.input.fragment.is_some()
    }
    pub fn fingerprint(&self) -> &str {
        &self.peer.fingerprint
    }
    pub fn reading(&self) -> Option<&Reading> {
        self.connected().then_some(&self.reading)
    }
    pub fn close(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.input.close();
        self.control.close();
        self.key.zeroize();
        self.reading = Reading::default();
        self.have_inputs = false;
        self.ports.clear();
        self.collecting.clear();
    }

    pub fn connect(
        &mut self,
        peer: Peer,
        key: &str,
        client: &str,
        cancelled: impl Fn() -> bool,
    ) -> Result<()> {
        self.close();
        if key.is_empty() && !peer.enroll {
            return Err(Fault::Rejected);
        }
        self.peer = peer;
        let result = self.register(key, client, cancelled);
        if result.is_err() {
            self.close();
        }
        result
    }
    fn register(&mut self, key: &str, client: &str, cancelled: impl Fn() -> bool) -> Result<()> {
        self.control.open(&mut self.peer, "/")?;
        self.send(Query::Hello, client)?;
        let mut mode = Stage::Hello;
        let mut deadline = now() + 8000;
        while now() < deadline {
            if cancelled() {
                return Err(Fault::Cancelled);
            }
            let Some(data) = self.control.receive(100)? else {
                continue;
            };
            let bytes = Zeroizing::new(data);
            let reply = self
                .scratch
                .read(&bytes)
                .map(|packet| mode.accept(packet, |value| self.key = Zeroizing::new(value.into())));
            self.scratch.erase_bytes();
            match reply {
                Some(Registration::Register) => {
                    self.send(Query::Register, key)?;
                    mode = if key.is_empty() {
                        Stage::Pair
                    } else {
                        Stage::Resume
                    };
                    deadline = now() + if key.is_empty() { 120_000 } else { 8000 };
                }
                Some(Registration::Registered) => {
                    if self.key.is_empty() {
                        self.key = Zeroizing::new(key.into());
                    }
                    if self.key.is_empty() || self.key.len() > 512 {
                        return Err(Fault::Invalid);
                    }
                    // A user may have taken a minute to approve registration.
                    self.control.health.begin(now());
                    self.next_input = now() + 5000;
                    return self.send(Query::Listen, "");
                }
                Some(Registration::Rejected) => return Err(Fault::Rejected),
                Some(Registration::Ignore) => {}
                Some(Registration::Invalid) | None => return Err(Fault::Invalid),
            }
        }
        Err(Fault::Timeout)
    }
    fn send(&mut self, query: Query, value: &str) -> Result<()> {
        for i in 0.. {
            let mut packet = String::new();
            let sent = query
                .write(&mut packet, value, self.serial, i, bounded_json::quoted)
                .map_err(|_| Fault::Invalid)?;
            if let Some(name) = sent.name {
                self.settings.set(name, Json::Null);
            }
            self.control.send(packet.into_bytes())?;
            if !sent.more {
                return Ok(());
            }
        }
        Err(Fault::Invalid)
    }
    fn on(&self) -> bool {
        self.connected() && self.reading.on == Some(true)
    }
    fn current(&self) -> &str {
        if self.on() { &self.reading.input } else { "" }
    }
    fn refresh_port(&mut self) -> bool {
        let r = &mut self.reading;
        let (input, unresolved) = if r.on != Some(true) || r.app.is_empty() {
            ("", false)
        } else {
            match self.ports.get(&r.app) {
                Some(Some(id)) => (id.as_str(), false),
                Some(None) => ("", true),
                None => ("", !self.have_inputs),
            }
        };
        if r.input == input && r.input_unresolved == unresolved {
            return false;
        }
        input.clone_into(&mut r.input);
        r.input_unresolved = unresolved;
        true
    }
    fn update(&mut self, data: &[u8]) -> Result<()> {
        let packet = self.scratch.read(data).ok_or(Fault::Invalid)?;
        let context = Context {
            host: &self.peer.host,
            app: &self.reading.app,
            power: &self.reading.power,
            collecting: &self.collecting,
        };
        let mut inputs = BTreeMap::new();
        let mut ports = BTreeMap::<String, Option<String>>::new();
        let reply = context.accept(packet, |port| {
            inputs.insert(port.id.to_owned(), port.label.to_owned());
            if !port.app.is_empty() {
                ports
                    .entry(port.app.to_owned())
                    .and_modify(|id| {
                        if id.as_deref() != Some(port.id) {
                            *id = None;
                        }
                    })
                    .or_insert_with(|| Some(port.id.to_owned()));
            }
        });
        match reply {
            Event::Invalid => return Err(Fault::Invalid),
            Event::Ignore => return Ok(()),
            Event::SwitchRefused(serial) => {
                if serial != self.serial {
                    return Ok(());
                }
                self.switch_refused = true;
            }
            Event::Pointer(path) => {
                if self.input.open(&mut self.peer, path).is_ok() {
                    self.input.ping()?;
                }
            }
            Event::Source {
                source,
                on,
                changed,
            } => {
                self.reading.on = on;
                if changed {
                    match source {
                        Source::Power(state) => state.clone_into(&mut self.reading.power),
                        Source::Foreground(app) => app.clone_into(&mut self.reading.app),
                    }
                    self.revision = self.revision.wrapping_add(1);
                }
                self.refresh_port();
            }
            Event::System(model) => model.clone_into(&mut self.reading.model),
            Event::Sound(sound) => sound.clone_into(&mut self.reading.sound),
            Event::Inputs => {
                self.have_inputs = true;
                if *self.reading.inputs != inputs {
                    self.reading.inputs = Arc::new(inputs);
                }
                self.ports = ports;
                if self.refresh_port() {
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            Event::Setting { key, value } => {
                if let Some(item) = self.settings.get_mut(key) {
                    *item = match value {
                        Setting::Text(text) => json!({ "value": text }),
                        Setting::Boolean(enabled) => json!({ "value": enabled }),
                        Setting::Integer(token) => {
                            json!({ "value": Json::parse(token).ok_or(Fault::Invalid)? })
                        }
                        Setting::Missing => json!({ "issue": "Not reported" }),
                    };
                }
            }
        }
        self.control.health.received(now());
        Ok(())
    }

    fn advance(&mut self, wait_ms: u32) -> Result<()> {
        if !self.connected() {
            return Err(Fault::Closed);
        }
        self.control.maintain(now())?;
        if let Some(data) = self.control.receive(wait_ms)? {
            self.update(&data)?;
        }
        let at = now();
        if self.input.connected() {
            // Re-register both channels after losing the input socket.
            // The next owner needs a new app and port table as well.
            self.input.maintain(at)?;
            self.input.receive(0)?;
        }
        let buttons = self.on()
            && !self.reading.app.is_empty()
            && self.have_inputs
            && self.input.active(at)
            && self.input.health.pong.is_some();
        if self.reading.buttons != buttons {
            self.reading.buttons = buttons;
            self.revision = self.revision.wrapping_add(1);
        }
        if self.on() && !self.input.connected() && at >= self.next_input {
            self.next_input = at + 5000;
            self.send(Query::Pointer, "")?;
        }
        Ok(())
    }

    // Pongs carry this operation's serial. Probe both channels concurrently
    // on the device worker, leaving the dial free to respond to touch.
    fn ready(&mut self, button: bool, cancelled: &impl Fn() -> bool) -> bool {
        let route = self.revision;
        let deadline = now() + 450;
        if cancelled() || self.receiving() || !self.on() || (button && !self.reading.buttons) {
            return false;
        }
        if !self.poll(0) || self.receiving() || route != self.revision {
            return false;
        }
        if self.control.ping().is_err() || (button && self.input.ping().is_err()) {
            self.close();
            return false;
        }
        loop {
            if cancelled() || !self.poll(8) || self.receiving() || route != self.revision {
                return false;
            }
            if now() >= deadline {
                self.close();
                return false;
            }
            let replied = |ws: &WebSocket| ws.health.pong == Some(ws.health.serial);
            if replied(&self.control) && (!button || replied(&self.input)) {
                return self.on() && !cancelled();
            }
        }
    }

    pub fn poll(&mut self, wait_ms: u32) -> bool {
        if self.advance(wait_ms).is_ok() {
            return true;
        }
        self.close();
        false
    }
    pub fn press(&mut self, name: &str, cancelled: impl Fn() -> bool) -> Delivery {
        let mut packet = String::new();
        if Query::Press
            .write(&mut packet, name, 0, 0, bounded_json::quoted)
            .is_err()
        {
            return Delivery::Unavailable;
        }
        if !self.ready(true, &cancelled) {
            return Delivery::Unavailable;
        }
        if self.input.send(packet.into_bytes()).is_ok() {
            Delivery::Submitted
        } else {
            Delivery::Uncertain
        }
    }
    pub fn select_input(&mut self, id: &str, cancelled: impl Fn() -> bool) -> Delivery {
        // A port other than the current one can disappear without a
        // change of foreground app while probing the control channel.
        if !self.reading.inputs.contains_key(id)
            || !self.ready(false, &cancelled)
            || !self.reading.inputs.contains_key(id)
        {
            return Delivery::Unavailable;
        }
        if self.current() == id {
            return Delivery::Unchanged;
        }
        self.serial = self.serial.wrapping_add(1);
        self.switch_refused = false;
        if self.send(Query::Switch, id).is_ok() {
            let deadline = now() + 3000;
            while now() < deadline && self.poll(80) && self.on() {
                if self.switch_refused {
                    return Delivery::Refused;
                }
                if self.current() == id {
                    return Delivery::Confirmed;
                }
            }
        }
        Delivery::Uncertain
    }
    fn settings_batch(
        &mut self,
        query: Query,
        group: &str,
        deadline: u64,
        cancelled: &impl Fn() -> bool,
    ) -> Option<Json> {
        if cancelled() || now() >= deadline {
            return None;
        }
        let route = self.revision;
        self.serial = self.serial.wrapping_add(1);
        self.settings = Json::object();
        self.send(query, group).ok()?;
        self.collecting = format!("settings{}.", self.serial);
        while now() < deadline && self.settings.fields().any(|(_, v)| v.is_null()) {
            if cancelled() || !self.poll(80) || !self.on() || self.revision != route {
                self.collecting.clear();
                return None;
            }
        }
        self.collecting.clear();
        if let Json::Object(items) = &mut self.settings {
            for value in items.values_mut() {
                if value.is_null() {
                    *value = json!({ "issue": "Timed out" });
                }
            }
        }
        Some(mem::take(&mut self.settings))
    }

    pub fn picture(&mut self, group: &str, cancelled: impl Fn() -> bool) -> Option<Picture> {
        if self.reading.app.is_empty() || self.reading.power == "Screen Off" || !self.on() {
            return None;
        }
        // LG replies per key. Bracket the group with separate preset
        // requests under one timeout. Distinct serials exclude late replies.
        let start = now();
        let before = self.settings_batch(Query::Preset, group, start + 900, &cancelled)?;
        let mut settings = self.settings_batch(Query::Picture, group, start + 3000, &cancelled)?;
        let mut after = self.settings_batch(Query::Preset, group, start + 4000, &cancelled)?;
        if cancelled() || before != after {
            return None;
        }
        settings["pictureMode"] = after["pictureMode"].take();
        Some(Picture {
            model: self.reading.model.clone(),
            input: self.current().to_owned(),
            app: self.reading.app.clone(),
            sound: self.reading.sound.clone(),
            settings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_tracks_the_port_table_in_either_arrival_order() {
        const APP: &[u8] = br#"{"id":"foreground","payload":{"appId":"movie"}}"#;
        const PORTS: &[u8] = br#"{"id":"inputs","payload":{"devices":[{"id":"HDMI_2","appId":"movie","label":"Cinema"}]}}"#;
        const RENAME: &[u8] = br#"{"id":"inputs","payload":{"devices":[{"id":"HDMI_2","appId":"movie","label":"Disc"}]}}"#;
        for (first, second) in [(APP, PORTS), (PORTS, APP)] {
            let mut tv = Client::default();
            tv.update(first).unwrap();
            assert!(tv.reading.input.is_empty());
            tv.update(second).unwrap();
            assert_eq!(tv.reading.on, Some(true));
            assert_eq!(tv.reading.input, "HDMI_2");
            let route = tv.revision;
            let displayed = tv.reading.clone();
            tv.update(PORTS).unwrap();
            assert!(Arc::ptr_eq(&displayed.inputs, &tv.reading.inputs));
            tv.update(RENAME).unwrap();
            assert_eq!(tv.revision, route);
            assert_eq!(displayed.inputs["HDMI_2"], "Cinema");
            assert_eq!(tv.reading.inputs["HDMI_2"], "Disc");
            tv.update(br#"{"id":"power","payload":{"state":"Standby"}}"#)
                .unwrap();
            assert!(tv.reading.input.is_empty());
            assert_ne!(tv.revision, route);
            tv.update(br#"{"id":"power","payload":{"state":"Active"}}"#)
                .unwrap();
            assert_eq!(tv.reading.input, "HDMI_2");
            let active = tv.revision;
            tv.update(br#"{"id":"inputs","payload":{"devices":[]}}"#)
                .unwrap();
            assert_ne!(tv.revision, active);
            assert!(tv.reading.input.is_empty());
            tv.close();
            assert_eq!(tv.reading, Reading::default());
            assert!(tv.reading().is_none());
        }
    }

    #[test]
    fn conflicting_input_lists_never_choose_a_port_by_order() {
        const APP: &[u8] = br#"{"id":"foreground","payload":{"appId":"movie"}}"#;
        const KNOWN: &[u8] = br#"{"id":"inputs","payload":{"devices":[{"id":"HDMI_1","appId":"movie"},{"id":"HDMI_1","appId":"movie"}]}}"#;
        const BOTH: &[u8] = br#"{"id":"inputs","payload":{"devices":[{"id":"HDMI_1","appId":"movie"},{"id":"HDMI_2","appId":"movie"}]}}"#;
        const REVERSED: &[u8] = br#"{"id":"inputs","payload":{"devices":[{"id":"HDMI_2","appId":"movie"},{"id":"HDMI_1","appId":"movie"},{"id":"HDMI_1","appId":"movie"}]}}"#;
        let mut tv = Client::default();
        tv.update(APP).unwrap();
        assert!(tv.reading.input_unresolved);
        tv.update(KNOWN).unwrap();
        assert!(!tv.reading.input_unresolved);
        assert_eq!(tv.reading.input, "HDMI_1");
        let old = tv.revision;
        tv.update(BOTH).unwrap();
        assert_eq!(tv.reading.input, "");
        assert_eq!(tv.reading.app, "movie");
        assert!(tv.reading.input_unresolved);
        assert_eq!(tv.reading.inputs.len(), 2);
        assert_ne!(tv.revision, old);
        let conflict = tv.revision;
        tv.update(REVERSED).unwrap();
        assert_eq!(tv.reading.input, "");
        assert_eq!(tv.revision, conflict);
        tv.update(KNOWN).unwrap();
        assert_eq!(tv.reading.input, "HDMI_1");
        assert_ne!(tv.revision, conflict);
        assert!(!tv.reading.input_unresolved);

        // A complete table with no entry for this app resolves it as a TV app.
        let mut tv = Client::default();
        tv.update(BOTH).unwrap();
        tv.update(APP).unwrap();
        assert!(tv.reading.input_unresolved);
        let conflict = tv.revision;
        tv.update(br#"{"id":"inputs","payload":{"devices":[]}}"#)
            .unwrap();
        assert!(tv.reading.input.is_empty());
        assert!(!tv.reading.input_unresolved);
        assert_ne!(tv.revision, conflict);
    }

    #[test]
    fn old_pongs_and_local_probes_do_not_extend_the_deadline() {
        let mut h = Heartbeat::default();
        h.begin(50);
        let earlier = h.probe(50);
        let latest = h.probe(5_050);
        h.reply(6_000, earlier);
        assert_eq!(h.until, 15_050);
        assert_eq!(h.pong, None);
        h.reply(6_100, latest);
        assert_eq!(h.until, 21_100);
        let unanswered = h.probe(11_000);
        h.reply(21_100, unanswered);
        assert_eq!(h.pong, Some(latest));
        assert_eq!(h.until, 21_100);
    }

    #[cfg(not(target_os = "espidf"))]
    fn playing() -> Client {
        let mut tv = Client {
            key: Zeroizing::new("test".into()),
            ..Client::default()
        };
        for ws in [&mut tv.control, &mut tv.input] {
            ws.channel.active = true;
            ws.channel.echo = true;
            ws.health.begin(now());
        }
        tv.update(br#"{"id":"foreground","payload":{"appId":"movie"}}"#)
            .unwrap();
        assert!(tv.poll(0));
        assert!(!tv.reading.buttons);
        tv.update(br#"{"id":"inputs","payload":{"devices":[]}}"#)
            .unwrap();
        assert!(tv.poll(0));
        assert!(tv.reading.buttons);
        tv
    }

    #[test]
    fn a_pong_during_a_fragment_cannot_renew_the_lease_or_authorize_a_key() {
        let mut tv = playing();
        // Force the first 1024-byte read to end inside an app report.
        let mut app = vec![b' '; 1024];
        app.extend_from_slice(br#"{"id":"foreground","payload":{"appId":"next"}}"#);
        tv.control.channel.replies.push_back(app);
        assert!(tv.poll(0));
        let deadline = tv.control.health.until;
        tv.control.ping().unwrap();
        assert!(tv.poll(0));
        assert_ne!(tv.control.health.pong, Some(tv.control.health.serial));
        assert_eq!(tv.control.health.until, deadline);
        assert_eq!(tv.press("up", || false), Delivery::Unavailable);
        assert!(tv.input.channel.writes.is_empty());
        assert!(tv.poll(0));
        assert_eq!(tv.reading.app, "next");
        assert_eq!(tv.press("up", || false), Delivery::Submitted);
    }

    #[test]
    fn only_a_matching_negative_switch_reply_refuses_a_request() {
        let mut tv = playing();
        tv.serial = 7;
        for reply in [
            r#"{"type":"error","id":"switch6"}"#,
            r#"{"type":"error","id":"switch07"}"#,
            r#"{"type":"error","id":"switch+7"}"#,
            r#"{"type":"response","id":"switch7","payload":{"returnValue":true}}"#,
            r#"{"type":"response","id":"switch7","payload":{"returnValue":"false"}}"#,
            r#"{"id":"switch7","payload":{"returnValue":false}}"#,
        ] {
            tv.update(reply.as_bytes()).unwrap();
            assert!(!tv.switch_refused, "{reply}");
        }
        for reply in [
            r#"{"type":"error","id":"switch7"}"#,
            r#"{"type":"response","id":"switch7","payload":{"returnValue":false}}"#,
        ] {
            tv.switch_refused = false;
            tv.update(reply.as_bytes()).unwrap();
            assert!(tv.switch_refused, "{reply}");
            assert!(tv.connected());
        }
    }

    #[test]
    fn a_target_port_can_disappear_while_the_current_app_stays_put() {
        let mut tv = playing();
        tv.update(br#"{"id":"inputs","payload":{"devices":[{"id":"HDMI_2","label":"Disc","appId":"disc"}]}}"#).unwrap();
        assert!(tv.reading.inputs.contains_key("HDMI_2"));
        tv.control
            .channel
            .replies
            .push_back(br#"{"id":"inputs","payload":{"devices":[]}}"#.to_vec());
        assert_eq!(tv.select_input("HDMI_2", || false), Delivery::Unavailable);
        assert!(!tv.reading.inputs.contains_key("HDMI_2"));
        assert!(tv.control.channel.writes.is_empty());
    }

    #[test]
    fn a_key_needs_the_current_app_table_and_two_matching_replies() {
        let mut tv = playing();
        for mute_input in [true, false] {
            tv.input.channel.echo = !mute_input;
            tv.control.channel.echo = mute_input;
            let count = std::cell::Cell::new(0);
            assert_eq!(
                tv.press("up", || {
                    count.set(count.get() + 1);
                    count.get() >= 4
                }),
                Delivery::Unavailable
            );
            assert!(tv.input.channel.writes.is_empty());
        }
        tv.control.channel.echo = true;
        tv.input.channel.echo = true;
        assert_eq!(tv.press("up", || false), Delivery::Submitted);
        assert_eq!(tv.input.channel.writes, [b"type:button\nname:UP\n\n"]);
        tv.input.health.until = 0;
        assert_eq!(tv.press("up", || false), Delivery::Unavailable);
        assert!(tv.reading().is_none());
        assert_eq!(tv.input.channel.writes.len(), 1);
    }
}
