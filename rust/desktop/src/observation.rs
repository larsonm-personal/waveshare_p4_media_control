//! The standalone dashboard's room layout and polling order.
//! These field names and device roles are specific to the desktop demo.
use assistant_client::{Entity, Outcome, server, switch, valid_id};
use json_values::{Json, JsonExt};
use media_transport::http::Server;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Receiver,
    Tv,
    Player,
    Plug,
}
pub struct Source {
    pub role: Role,
    pub entity: Entity,
}
pub struct Endpoint {
    pub server: Server,
    pub sources: Vec<Source>,
}
impl Endpoint {
    pub fn parse(ha: &Json) -> Result<Self, &'static str> {
        let origin = ha["origin"].text();
        let server = server(origin.strip_suffix('/').unwrap_or(origin), true)
            .ok_or("Set an HTTPS origin without a path or credentials.")?;
        if !server.tls && server.host != "127.0.0.1" {
            return Err("Use HTTPS for Home Assistant. Only 127.0.0.1 can use HTTP.");
        }
        if server.host == "homeassistant.example.test" {
            return Err("Set the Home Assistant origin in config.local.json.");
        }
        let mut sources = Vec::<Source>::new();
        let mut add = |role: Role, id: &str| {
            let valid = match role {
                Role::Plug => switch(id),
                Role::Receiver | Role::Tv | Role::Player => valid_id(id, "media_player."),
            };
            if !valid {
                return Err("Invalid Home Assistant entity ID.");
            }
            if role == Role::Plug && sources.iter().any(|s| s.entity.id == id) {
                return Err("Each subwoofer switch must have a distinct entity ID.");
            }
            sources.push(Source {
                role,
                entity: Entity::new(id),
            });
            Ok(())
        };
        add(Role::Receiver, ha["denon"].text())?;
        add(Role::Tv, ha["lg"].text())?;
        let player = ha["player"]
            .as_str()
            .ok_or("Invalid Home Assistant entity ID.")?;
        if !player.is_empty() {
            add(Role::Player, player)?;
        }
        let subs = ha["subwoofers"]
            .as_array()
            .filter(|v| v.len() <= 8)
            .ok_or("Expected up to eight subwoofer switches.")?;
        for v in subs {
            add(Role::Plug, v.text())?;
        }
        Ok(Self { server, sources })
    }
    pub fn next(&self, now: u64) -> Option<usize> {
        if self
            .sources
            .iter()
            .any(|s| s.entity.timer.outcome() == Outcome::StopSession)
        {
            return None;
        }
        self.sources
            .iter()
            .enumerate()
            .filter(|(_, s)| s.entity.timer.due(now))
            .min_by_key(|(_, s)| s.entity.timer.next_poll())
            .map(|(i, _)| i)
    }
}
