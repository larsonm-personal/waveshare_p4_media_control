//! The TLS task has no access to the display. It can request a short
//! operation on the controller and then work on an owned snapshot.
use super::*;
use crate::admin::{sdk::Server, web};
use puck_controller::view::Payload;
use puck_webmin::inbox;
use puck_webmin::{Command, Work};

pub(super) type Dashboard = inbox::Inbox<Room, Server>;
pub(super) type Listener = inbox::Listener<Dashboard>;
pub(super) struct Client(inbox::Client<Room>);

pub(super) fn open(settings: &mut Settings) -> Result<Dashboard> {
    Dashboard::open(|sender| {
        let client = Client(sender);
        web::start(
            &Nvs,
            &mut settings.saved,
            &settings.media.station,
            move |session, command| client.request(session, command),
        )
    })
}

impl Client {
    pub fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Room) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        self.0.call(|| WAKE.signal(), work)
    }
    fn request(&self, session: BrowserId, work: Work) -> Answer<Payload> {
        // Large edits run on the HTTP task. Only the snapshot and commit
        // steps need access to the room.
        let command = match work {
            Work::Buttons(form) => return self.buttons(session, form),
            Work::VolumeLimit(form) => return self.limit(session, form),
            Work::Room(command) => command,
        };
        let name = match &command {
            Command::State => "state",
            Command::Dial(_) => "dial",
            Command::Input(_) => "input",
            _ => "api",
        };
        let reply = self.call(move |room| {
            let mut span = timing::Span::new(name);
            span.acquired();
            room.web_reply(session, command)
        })?;
        reports::finish(reply)
    }
}
