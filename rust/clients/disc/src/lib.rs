//! One explicitly selected Panasonic player. No remote commands,
//! discovery, redirects, credential handling or wake requests.
use media_transport::http::{Client, Request, Server};
use player_wire::disc::{Detail, MAX_REPLY, PATH, PLAYBACK, Playback, TITLE};
pub use player_wire::disc::{Reading, State};
use std::net::Ipv4Addr;

pub struct Observer {
    client: Client,
    limited: bool,
}

impl Observer {
    pub fn new(address: Ipv4Addr) -> Self {
        Self::at(address, 80)
    }

    fn at(address: Ipv4Addr, port: u16) -> Self {
        let server = Server::new(&address.to_string(), port, false);
        Self {
            client: Client::forms(server, c"MEI-LAN-REMOTE-CALL"),
            limited: false,
        }
    }

    fn query(&mut self, body: &'static str) -> Option<Vec<u8>> {
        let request = Request {
            path: PATH,
            body,
            token: None,
            limit: MAX_REPLY,
        };
        let reply = self.client.request(request, || {}).ok()?;
        (reply.status == 200).then_some(reply.body)
    }

    fn poll(&mut self) -> Option<Reading> {
        let player = Playback::parse(&self.query(PLAYBACK)?)?;
        let detail = if self.limited {
            Detail::Limited
        } else {
            let detail = Detail::parse(&self.query(TITLE)?)?;
            self.limited = detail == Detail::Limited;
            detail
        };
        Some(player.reading(detail))
    }

    /// At most two requests. Only a definite rejection of the optional
    /// title query selects elapsed-only mode. A failed read starts a new
    /// session on the caller's next poll, with no retained clock.
    pub fn read(&mut self) -> Option<Reading> {
        let result = self.poll();
        if result.is_none() {
            self.client.reset();
            self.limited = false;
        }
        result
    }
}

#[cfg(any(all(test, windows), feature = "fixtures"))]
mod tests;

#[cfg(feature = "fixtures")]
pub fn loopback() {
    tests::limited_observer_drops_elapsed_mode_after_a_disconnect();
    tests::failed_reads_never_reuse_the_last_title_or_report_power();
}
