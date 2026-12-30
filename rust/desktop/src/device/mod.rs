pub mod assistant;
pub mod denon;
pub mod monitor;
pub mod step;
mod worker;

use super::*;
use media_clients::denon::Receiver;
use worker::Worker;

struct Connection {
    host: String,
    model: String,
    port: u16,
}
impl Connection {
    fn read(doc: &Json) -> Result<Self> {
        let device = &doc["denon"];
        let host = device["host"].text();
        let model = device["model"].text();
        if host.is_empty() || model.is_empty() {
            return Err("Set the Denon host and model.".into());
        }
        let port = match device.get("port") {
            Some(v) => v
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .filter(|n| *n != 0)
                .ok_or("Invalid Denon port.")?,
            None => 8080,
        };
        Ok(Self {
            host: host.into(),
            model: model.into(),
            port,
        })
    }
    fn open(&self) -> Receiver {
        Receiver::new(&self.host, &self.model, self.port)
    }
}
