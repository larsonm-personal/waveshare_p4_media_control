use super::*;
use crate::value::Document;
use player_wire::webos::{Context, Event, Query, Stage};

#[derive(Default)]
pub struct Client {
    peer: Peer,
    control: WebSocket,
    input: WebSocket,
    pub key: String,
    model: String,
    power: String,
    app: String,
    sound: String,
    powered: Option<bool>,
    inputs: Json,
    ports: BTreeMap<String, String>,
    next_ping: u64,
    next_input: u64,
    serial: u32,
    pub revision: u32,
    collecting: String,
    settings: Json,
    scratch: Document,
}

impl Client {
    pub fn connected(&self) -> bool {
        self.control.connected() && !self.key.is_empty()
    }
    pub fn fingerprint(&self) -> &str {
        &self.peer.fingerprint
    }
    pub fn ports(&self) -> &Json {
        &self.inputs
    }
    pub fn close(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.input.close();
        self.control.close();
        self.key.clear();
        self.model.clear();
        self.power.clear();
        self.powered = None;
        self.app.clear();
        self.sound.clear();
        self.inputs = Json::object();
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
            match self.update(&data, mode)? {
                Event::Register => {
                    self.send(Query::Register, key)?;
                    mode = if key.is_empty() {
                        Stage::Pair
                    } else {
                        Stage::Resume
                    };
                    deadline = now() + if key.is_empty() { 120_000 } else { 8000 };
                }
                Event::Registered => {
                    if self.key.is_empty() {
                        self.key = key.into();
                    }
                    if self.key.is_empty() || self.key.len() > 512 {
                        return Err(Fault::Invalid);
                    }
                    self.next_ping = now() + 10_000;
                    self.next_input = now() + 5000;
                    return self.send(Query::Listen, "");
                }
                Event::Rejected => return Err(Fault::Rejected),
                _ => {}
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
        self.connected() && self.powered == Some(true)
    }
    fn current(&self) -> &str {
        if self.on() {
            self.ports
                .get(&self.app)
                .map(String::as_str)
                .unwrap_or_default()
        } else {
            ""
        }
    }
    fn update(&mut self, data: &[u8], stage: Stage) -> Result<Event> {
        let packet = self.scratch.read(data).ok_or(Fault::Invalid)?;
        let context = Context {
            stage,
            host: &self.peer.host,
            app: &self.app,
            power: &self.power,
            collecting: &self.collecting,
        };
        let mut inputs = Json::object();
        let mut ports = BTreeMap::new();
        let reply = context.accept(packet, |port| {
            inputs.set(port.id, port.label);
            if !port.app.is_empty() {
                ports.insert(port.app.to_owned(), port.id.to_owned());
            }
        });
        match reply.event {
            Event::Invalid => return Err(Fault::Invalid),
            Event::Registered => self.key = reply.value.into(),
            Event::Pointer => {
                let _ = self.input.open(&mut self.peer, reply.value);
            }
            Event::Power | Event::Foreground => {
                if reply.event == Event::Power {
                    self.power = reply.value.into();
                } else {
                    self.app = reply.value.into();
                }
                self.powered = reply.on;
                if reply.changed {
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            Event::System => self.model = reply.value.into(),
            Event::Sound => self.sound = reply.value.into(),
            Event::Inputs => {
                if self.powered == Some(true) && self.ports.get(&self.app) != ports.get(&self.app) {
                    self.revision = self.revision.wrapping_add(1);
                }
                self.inputs = inputs;
                self.ports = ports;
            }
            Event::Text | Event::Integer | Event::Boolean | Event::Missing
                if self.settings.contains(reply.key) =>
            {
                let item = match reply.event {
                    Event::Text => obj! {"value"=>reply.value},
                    Event::Boolean => obj! {"value"=>reply.enabled},
                    Event::Integer => {
                        obj! {"value"=>Json::parse(reply.value).ok_or(Fault::Invalid)?}
                    }
                    _ => obj! {"issue"=>"Not reported"},
                };
                self.settings.set(reply.key, item);
            }
            _ => {}
        }
        Ok(reply.event)
    }
    fn advance(&mut self, wait_ms: u32) -> Result<()> {
        if !self.connected() {
            return Err(Fault::Closed);
        }
        if let Some(data) = self.control.receive(wait_ms)? {
            self.update(&data, Stage::Live)?;
        }
        if self.input.connected() {
            let _ = self.input.receive(0);
        }
        let at = now();
        if self.on() && !self.input.connected() && at >= self.next_input {
            self.next_input = at + 5000;
            self.send(Query::Pointer, "")?;
        }
        if at >= self.next_ping {
            self.next_ping = at + 10_000;
            self.control.ping()?;
            if self.input.connected() {
                let _ = self.input.ping();
            }
        }
        Ok(())
    }
    pub fn poll(&mut self, wait_ms: u32) -> bool {
        if self.advance(wait_ms).is_ok() {
            return true;
        }
        self.close();
        false
    }
    pub fn observation(&self) -> Json {
        if !self.connected() {
            return obj! {"error"=>"TV disconnected. Power unknown."};
        }
        let mut view = obj! {"model"=>&self.model,"power"=>&self.power};
        if let Some(on) = self.powered {
            view.set("on", on);
        }
        if self.on() {
            if !self.app.is_empty() {
                view.set("app_id", self.app.as_str());
            }
            if !self.sound.is_empty() {
                view.set("sound_output", self.sound.as_str());
            }
            let source = self.current();
            if !source.is_empty() {
                view.set("input_id", source);
                view.set("input_label", self.inputs[source].clone());
            }
        }
        view
    }
    pub fn keys(&self) -> Json {
        if !self.on() || !self.input.connected() {
            return Json::array();
        }
        player_wire::webos::keys().collect::<Vec<_>>().into()
    }
    pub fn press(&mut self, name: &str) -> Delivery {
        if !self.on() || !self.input.connected() {
            return Delivery::Unavailable;
        }
        let mut packet = String::new();
        if Query::Press
            .write(&mut packet, name, 0, 0, bounded_json::quoted)
            .is_err()
        {
            return Delivery::Unavailable;
        }
        if self.input.send(packet.into_bytes()).is_ok() {
            Delivery::Submitted
        } else {
            Delivery::Uncertain
        }
    }
    pub fn select_input(&mut self, id: &str) -> Delivery {
        if !self.on() || !self.inputs.contains(id) {
            return Delivery::Unavailable;
        }
        if self.current() == id {
            return Delivery::Unchanged;
        }
        self.serial = self.serial.wrapping_add(1);
        if self.send(Query::Switch, id).is_ok() {
            let deadline = now() + 3000;
            while now() < deadline && self.poll(80) && self.on() {
                if self.current() == id {
                    return Delivery::Confirmed;
                }
            }
        }
        Delivery::Uncertain
    }
    pub fn picture(&mut self, group: &str) -> Option<Json> {
        if !self.on() || self.app.is_empty() || self.power == "Screen Off" {
            return None;
        }
        let app = self.app.clone();
        self.serial = self.serial.wrapping_add(1);
        self.settings = Json::object();
        self.send(Query::Picture, group).ok()?;
        self.collecting = format!("settings{}.", self.serial);
        let deadline = now() + 4000;
        while now() < deadline && self.settings.fields().any(|(_, v)| v.is_null()) {
            if !self.poll(100) || !self.on() || self.app != app {
                self.collecting.clear();
                return None;
            }
        }
        self.collecting.clear();
        if let Json::Object(items) = &mut self.settings {
            for value in items.values_mut() {
                if value.is_null() {
                    *value = obj! {"issue"=>"Timed out"};
                }
            }
        }
        let source = obj! {"model"=>&self.model,"input"=>self.current(),"app"=>&self.app,"sound"=>&self.sound};
        Some(obj! {"source"=>source,"settings"=>mem::take(&mut self.settings)})
    }
}
