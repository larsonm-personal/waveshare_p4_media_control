//! The TLS task has no access to the display. It can request a short
//! operation on the controller and then work on an owned snapshot.
use super::*;
use crate::admin::{sdk::Server, web};
use std::sync::mpsc::{self, Receiver, SyncSender};
type Call = Box<dyn FnOnce(&mut Room) + Send>;

pub(super) struct Dashboard {
    // Drop in this order. Cancelling queued calls releases any handler
    // waiting for a reply before Server joins the TLS task.
    requests: Receiver<Call>,
    _server: Server,
}
pub(super) struct Client(SyncSender<Call>);
impl Dashboard {
    pub fn open(settings: &mut Settings) -> Result<Self> {
        let (sender, requests) = mpsc::sync_channel(1);
        let client = Client(sender);
        let server = web::start(
            &Nvs,
            &mut settings.saved,
            &settings.media.station,
            move |session, action, form, post| client.request(session, action, form, post),
        )?;
        Ok(Self {
            requests,
            _server: server,
        })
    }
    pub fn process(&self, room: &mut Room) -> bool {
        let Ok(call) = self.requests.try_recv() else {
            return false;
        };
        call(room);
        true
    }
}
impl Client {
    pub fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Room) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        let unavailable = |_| Problem::new("Webmin unavailable. Check network settings.", 503);
        let (tx, rx) = mpsc::sync_channel(1);
        self.0
            .send(Box::new(move |room| {
                let _ = tx.send(f(room));
            }))
            .map_err(unavailable)?;
        WAKE.signal();
        rx.recv().map_err(|_| Problem::new("Webmin closed.", 503))?
    }
    fn request(&self, session: &str, action: &str, form: Json, post: bool) -> Answer<web::Payload> {
        if action == "buttons" && post {
            return self.buttons(session.into(), form).map(web::Payload::Data);
        }
        if action == "volume-limit" && post {
            return self.limit(session.into(), form);
        }
        let name = match action {
            "state" => "state",
            "dial" => "dial",
            "input" => "input",
            _ => "api",
        };
        let session = session.to_owned();
        let action = action.to_owned();
        let reply = self.call(move |room| {
            let mut span = timing::Span::new(name);
            span.acquired();
            let browser = room.authorize_browser(session, &action, &form, post)?;
            match (action.as_str(), post) {
                ("scene-history", false) => return Ok(room.history_reply()),
                ("dial", false) => return room.dial_reply(&browser, form.text()),
                _ => {}
            }
            let data = room.api(&browser, &action, form, post)?;
            room.reply(data)
        })?;
        reply.finish()
    }
}
