use super::*;
use serde::de::{Deserializer, SeqAccess, Visitor};
use std::fmt;

#[derive(Debug, Clone)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub state: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choices {
    Switches,
    Emitters,
}

impl<'de> Visitor<'de> for Choices {
    type Value = Result<Vec<Choice>, &'static str>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of Home Assistant states")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut choices = Vec::new();
        let emitters = self == Choices::Emitters;
        let mut too_many = false;
        // Parse and release one HA state at a time. No whole-house DOM.
        while let Some(item) = seq.next_element::<Json>()? {
            if !item.is_object() {
                return Ok(Err("Invalid state list"));
            }
            let id = item["entity_id"].text();
            let attrs = &item["attributes"];
            if emitters {
                if !remote(id) || id.starts_with("infrared.") && attrs["device_class"] != "emitter"
                {
                    continue;
                }
            } else if !accessory(id) && !scene(id) {
                continue;
            }
            if choices.len() == 128 {
                too_many = true;
                continue;
            }
            let mut name = attrs["friendly_name"].text();
            if name.len() > 96 {
                name = "";
            }
            let state = item["state"].text();
            let state = if emitters || scene(id) {
                if state == "unavailable" {
                    "unavailable"
                } else {
                    "ready"
                }
            } else if matches!(state, "on" | "off") {
                state
            } else {
                "unavailable"
            };
            choices.push(Choice {
                id: id.into(),
                name: name.into(),
                state: state.into(),
            });
        }
        Ok(if too_many {
            Err("Too many HA choices")
        } else {
            Ok(choices)
        })
    }
}

impl Choices {
    pub fn parse(self, data: &[u8]) -> Result<Vec<Choice>, &'static str> {
        let mut stream = serde_json::Deserializer::from_slice(data);
        let rows = (&mut stream)
            .deserialize_seq(self)
            .map_err(|_| "Invalid state list")??;
        stream.end().map_err(|_| "Invalid state list")?;
        Ok(rows)
    }
    pub fn discover(self, server: Server, token: &str) -> Result<Vec<Choice>, &'static str> {
        let tls = server.tls;
        let result = Client::new(server).request(
            Request {
                path: "/api/states",
                body: "",
                token: Some(token),
                limit: 2 * 1024 * 1024,
            },
            || {},
        );
        match result {
            Ok(r) if r.status == 200 => self.parse(&r.body),
            Ok(r) if matches!(r.status, 401 | 403) => Err("Authorization refused"),
            Err(http::Error::Large) => Err("State list too large"),
            _ if tls => Err("Check HTTPS address and certificate"),
            _ => Err("Check the HA address"),
        }
    }
}
