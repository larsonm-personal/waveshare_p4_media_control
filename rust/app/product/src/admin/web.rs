//! Bind Webmin policy to the HTTPS task. The room receives only
//! authenticated work and explicit session termination notifications.
use super::sdk::{Interface, Request, Server};
use crate::platform::random;
use crate::prelude::*;
use puck_controller::view::Payload;
use puck_policy::approval::BrowserId;
use puck_policy::network::{Station, Subnet};
use puck_profiles::{Credentials, Store, devices::Devices};
use puck_webmin::{
    Answer, Authority, Command, Decision, Incoming, Post, Problem, Sessions, Ticket, Work,
};
use std::ffi::CStr;

pub const PORT: u16 = 18443;

// The isolated emulator forwards TLS unchanged. It has exactly one browser
// authority, separate from the guest address used by equipment clients.
pub fn authority(station: &Station) -> String {
    #[cfg(feature = "emulator")]
    if station.interface == "virtual-room" {
        return "127.0.0.1:18445".into();
    }
    format!("{}:{PORT}", station.host())
}

struct Asset {
    path: &'static str,
    mime: &'static CStr,
    body: &'static [u8],
}
include!(concat!(env!("OUT_DIR"), "/dashboard.rs"));

type Dispatch = Box<dyn FnMut(BrowserId, Work) -> Answer<Payload> + Send>;

struct Handler {
    auth: Credentials,
    dispatch: Dispatch,
}
impl Authority for Handler {
    fn verify(&self, password: &str) -> bool {
        self.auth.verify(password)
    }
    fn issue(&mut self) -> Ticket {
        Ticket::new(
            random::ticket::<24>(),
            BrowserId::new(random::bytes()),
            [
                u32::from_ne_bytes(random::bytes()),
                u32::from_ne_bytes(random::bytes()),
            ],
        )
    }
    fn revoke(&mut self, id: BrowserId) {
        let _ = (self.dispatch)(id, Work::Room(Command::Logout));
    }
}

struct Dashboard {
    host: String,
    subnet: Subnet,
    sessions: Sessions,
    handler: Handler,
}
pub fn start(
    store: &impl Store,
    devices: &mut Devices,
    station: &Station,
    dispatch: impl FnMut(BrowserId, Work) -> Answer<Payload> + Send + 'static,
) -> Result<(Server, String)> {
    let (auth, identity) = devices.webmin(store)?;
    let fingerprint = super::certificate::fingerprint(&identity.certificate)?;
    let subnet = station.lan(&auth.ssid).ok_or("Network not approved")?;
    let host = authority(station);
    let mut dashboard = Dashboard {
        host,
        subnet,
        sessions: Sessions::default(),
        handler: Handler {
            auth,
            dispatch: Box::new(dispatch),
        },
    };
    let server = Server::start(
        PORT,
        Interface::Station,
        identity,
        move |req| match dashboard.serve(req) {
            Ok(sent) => sent,
            Err(problem) => req.json(problem.status, &json!({ "error": problem.message })),
        },
    )?;
    Ok((server, fingerprint))
}

impl Dashboard {
    // This authority is selected by the validated emulator lease, never by
    // an incoming header. The monitor and the guest use different schemes.
    fn virtual_room(&self) -> bool {
        cfg!(feature = "emulator") && self.host == "127.0.0.1:18445"
    }

    fn serve(&mut self, req: &mut Request) -> Answer<bool> {
        req.set(c"X-Content-Type-Options", c"nosniff");
        if !self.virtual_room() {
            req.set(c"X-Frame-Options", c"DENY");
        }
        req.set(c"Cross-Origin-Resource-Policy", c"same-origin");
        if !self.subnet.allows(req.peer) || !req.same_origin(&self.host) {
            return Err(Problem::new("Use the Webmin address on this Wi-Fi.", 403));
        }
        let path = req.path.split('?').next().unwrap_or_default();
        if !req.post && !path.starts_with("/api/") {
            let file = ASSETS
                .iter()
                .find(|f| f.path == path)
                .ok_or_else(|| Problem::new("No such file.", 404))?;
            req.set(c"Content-Encoding", c"gzip");
            let policy = if self.virtual_room() {
                c"default-src 'self'; img-src 'self' data:; frame-ancestors http://127.0.0.1:18444; object-src 'none'; base-uri 'none'; form-action 'none'"
            } else {
                c"default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"
            };
            req.set(c"Content-Security-Policy", policy);
            req.set(
                c"Cache-Control",
                if path == "/" {
                    c"no-store"
                } else {
                    c"private, max-age=86400"
                },
            );
            return Ok(req.send(200, file.mime, file.body));
        }
        req.set(c"Cache-Control", c"no-store");
        let mut header = [0; 128];
        let action = path
            .strip_prefix("/api/")
            .filter(|_| req.header_into(c"X-Puck", &mut header) == "1")
            .ok_or_else(|| Problem::new("Open Webmin first.", 403))?;
        let build = req.header_into(c"X-Puck-Build", &mut header);
        if !build.is_empty() && build != VERSION {
            return Ok(req.json(409, &json!({ "reload": true })));
        }
        self.api(req, action)
    }

    fn api(&mut self, req: &mut Request, action: &str) -> Answer<bool> {
        let post = req.post.then(|| Post::named(action));
        let mut pages =
            (post == Some(Post::Buttons)).then(|| crate::device::timing::Span::new("pages"));
        let mut header = [0; 128];
        let incoming = if let Some(post) = post {
            let content_type = req.header_into(c"Content-Type", &mut header);
            if action == "firmware-image" {
                Incoming::image(req.len, content_type)?
            } else {
                post.receive(req.len, content_type, |limit| req.body(limit))?
            }
        } else {
            Incoming::get(action, || req.header_into(c"If-None-Match", &mut header))
        };
        if let Some(span) = &mut pages {
            span.acquired();
        }
        // Partition the virtual cookie by top-level site. The HTTPS relay
        // never sees plaintext and the parent cannot read the HttpOnly cookie.
        let attributes = if self.virtual_room() {
            "Path=/; HttpOnly; Secure; SameSite=None; Partitioned"
        } else {
            "Path=/; HttpOnly; Secure; SameSite=Strict"
        };
        let cookie = req.cookie(c"puck_session");
        match self
            .sessions
            .authorize(incoming, &cookie, now(), &mut self.handler)?
        {
            Decision::Ready => Ok(req.json(200, &json!({ "build": VERSION }))),
            Decision::SignedIn(id) => {
                req.value(c"Set-Cookie", format!("puck_session={id}; {attributes}"));
                Ok(req.json(200, &Json::object()))
            }
            Decision::SignedOut => {
                req.value(
                    c"Set-Cookie",
                    format!("puck_session=; Max-Age=0; {attributes}"),
                );
                Ok(req.json(200, &Json::object()))
            }
            Decision::Image(ticket) => {
                let transfer = req.header(c"X-Puck-Transfer");
                let offset = req
                    .header(c"X-Puck-Offset")
                    .parse()
                    .map_err(|_| "Missing firmware offset.")?;
                let bytes = req
                    .body(puck_webmin::IMAGE_BLOCK)
                    .ok_or("Incomplete firmware block.")?;
                let result = (self.handler.dispatch)(
                    ticket.owner(),
                    Work::Image {
                        transfer,
                        offset,
                        bytes,
                    },
                )?;
                Ok(req.respond(result))
            }
            Decision::Dispatch(ticket, work) => {
                let view = match &work {
                    Work::Room(Command::Dial(seen)) => Some((c"ETag", *seen)),
                    Work::Room(Command::State) => Some((c"X-Puck-Dial-Tag", None)),
                    _ => None,
                };
                #[cfg(feature = "timing")]
                let drain = matches!(work, Work::Room(Command::State))
                    && req.header(c"X-Puck-Timing") == "drain";
                #[cfg(feature = "timing")]
                if drain {
                    crate::device::timing::request_room_stack();
                }
                let result = (self.handler.dispatch)(ticket.owner(), work)?;
                #[cfg(feature = "timing")]
                if drain {
                    crate::device::timing::next_art(&req.header(c"X-Puck-Artwork"));
                    crate::device::timing::drain();
                }
                if let Some((name, seen)) = view {
                    let serial = match &result {
                        Payload::Unchanged => seen.ok_or("No current dial")?,
                        Payload::Dial(body) => body.serial,
                        _ => return Err("No current dial".into()),
                    };
                    req.value(name, ticket.tag(serial));
                }
                Ok(req.respond(result))
            }
        }
    }
}
