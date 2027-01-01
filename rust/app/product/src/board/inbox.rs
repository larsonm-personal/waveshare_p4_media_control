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
        let (server, fingerprint) = web::start(
            &Nvs,
            &mut settings.saved,
            &settings.media.station,
            move |session, command| client.request(session, command),
        )?;
        settings.fingerprint = fingerprint;
        Ok(server)
    })
}

impl Client {
    pub fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Room) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        self.call_named("work", work)
    }

    pub(super) fn call_named<T: Send + 'static>(
        &self,
        _name: &'static str,
        work: impl FnOnce(&mut Room) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        // Measure from submission, including the handoff between tasks.
        // A rejected or abandoned job must never look like completed work.
        #[cfg(feature = "timing")]
        let work = {
            let queued = crate::platform::micros();
            move |room: &mut Room| {
                let _span = timing::Span::after_wait(_name, queued);
                work(room)
            }
        };
        self.0.call(|| WAKE.signal(), work)
    }
    fn request(&self, session: BrowserId, work: Work) -> Answer<Payload> {
        // Large edits run on the HTTP task. Only the snapshot and commit
        // steps need access to the room.
        let command = match work {
            Work::Guide(form) => return self.guide(session, form),
            Work::Buttons(form) => return self.buttons(session, form),
            Work::Configuration(form) => return self.configuration(session, form),
            #[cfg(any(feature = "board", feature = "update-trial"))]
            Work::Firmware(form) => {
                return self
                    .call(move |room| room.update_request(session, form))
                    .map(Payload::Data);
            }
            #[cfg(any(feature = "board", feature = "update-trial"))]
            Work::Image {
                transfer,
                offset,
                bytes,
            } => return self.stage_block(session, transfer, offset, &bytes),
            #[cfg(not(any(feature = "board", feature = "update-trial")))]
            Work::Firmware(form) if form["action"] == "open" => {
                return Ok(Payload::Data(json!({"available":false})));
            }
            #[cfg(not(any(feature = "board", feature = "update-trial")))]
            Work::Firmware(_) | Work::Image { .. } => {
                return Err(Problem::new("Use a signed firmware build.", 403));
            }
            Work::VolumeLimit(form) => return self.limit(session, form),
            Work::Room(command) => command,
        };
        let name = match &command {
            Command::State => "state",
            Command::Dial(_) => "dial",
            Command::Input(_) => "input",
            _ => "api",
        };
        let reply = self.call_named(name, move |room| room.web_reply(session, command))?;
        reports::finish(reply)
    }
}
