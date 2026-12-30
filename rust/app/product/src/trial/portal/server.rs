use super::*;
use crate::admin::sdk::{Request, Server};
use crate::device::update::Esp;
use crate::platform::random::ticket;
use base64::{Engine, engine::general_purpose::STANDARD};
use editor::{Decision, Snapshot};
use puck_profiles::Credentials;
use puck_profiles::account::Enrollment;
use puck_update::Writer;

struct Asset {
    path: &'static str,
    mime: &'static CStr,
    gzip: bool,
    body: &'static [u8],
}
include!(concat!(env!("OUT_DIR"), "/dashboard.rs"));
const HTML: &str = include_str!("../../../../../../modules/local_admin/web/webmin.html");
const CSS: &str = include_str!("../../../../../../modules/local_admin/web/webmin.css");
struct Pending {
    writer: Writer<Esp>,
    account: Enrollment,
    edit: Option<Decision>,
    error: Option<String>,
}
pub(super) struct Service {
    shared: Arc<Shared>,
    storage: Settings,
    editor: Snapshot,
    css: String,
    credentials: Credentials,
    pending: Mutex<Pending>,
}
fn reply(req: &mut Request<'_>, code: u16) -> bool {
    req.send(code, c"application/json", b"{}")
}

impl Service {
    pub fn new(
        shared: Arc<Shared>,
        storage: Settings,
        editor: Snapshot,
        css: String,
    ) -> Result<Arc<Self>> {
        let credentials = Credentials::new(SSID, PASSWORD).ok_or("Test credentials unavailable")?;
        let pending = Pending {
            writer: Writer::new(Esp::default()),
            account: Default::default(),
            edit: None,
            error: None,
        };
        Ok(Arc::new(Self {
            shared,
            storage,
            editor,
            credentials,
            css: format!(":root{{{css}}}\n{CSS}"),
            pending: Mutex::new(pending),
        }))
    }
    pub fn open(self: &Arc<Self>) -> Result<Server> {
        network()?;
        let tls = identity();
        let pem = tls
            .certificate
            .lines()
            .skip(1)
            .take_while(|s| !s.starts_with("-----"))
            .collect::<String>();
        let der = STANDARD
            .decode(pem)
            .map_err(|_| "Bad simulated certificate")?;
        let fingerprint = fingerprint(&der)?;
        self.shared.gate.window.lock().unwrap().open(now());
        let this = self.clone();
        let server = Server::start(8443, true, tls, move |r| this.request(r))?;
        println!("OTA LAN opened on lo0");
        let mut leaf = vec![0; 4096];
        // SAFETY: Copies only the verified peer leaf into the provided buffer.
        let n = unsafe { sdk::media_peer_leaf(leaf.as_mut_ptr(), leaf.len()) };
        let peer = super::fingerprint(&leaf[..n])?;
        println!("OTA HTTPS certificate {peer}");
        let mut s = self.shared.session.state();
        s.login.endpoint = HOST.into();
        s.login.fingerprint = fingerprint;
        s.login.progress.remaining = self.shared.gate.left();
        s.login.progress.retry = self.shared.gate.retry();
        Ok(server)
    }
    pub fn finish(&self, work: &mut Work, outcome: Screen) -> Result<Screen> {
        let mut p = self.pending.lock().unwrap();
        let session = &self.shared.session;
        match outcome {
            Screen::WheelReview => {
                let edit = p.edit.take().ok_or("Settings edit refused")?;
                editor::finish(work, session, edit, mem::take(&mut p.account))
            }
            Screen::Review => {
                if let Some(e) = p.error.take() {
                    return Err(e);
                }
                if session.state().review.is_none() {
                    return Err("Upload failed".into());
                }
                mem::swap(&mut p.writer, &mut work.writer);
                Ok(Screen::Review)
            }
            _ => Ok(outcome),
        }
    }
    fn asset(&self, r: &mut Request<'_>) -> Option<bool> {
        let path = r.path;
        if path == "/" {
            r.set(
                c"Content-Security-Policy",
                c"default-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
            );
            let html = HTML.replace("@seconds@", &self.shared.gate.left().to_string());
            return Some(r.send(200, c"text/html; charset=utf-8", html.as_bytes()));
        }
        if path == "/webmin.css" {
            return Some(r.send(200, c"text/css", self.css.as_bytes()));
        }
        let entry = ASSETS.iter().find(|a| a.path == path)?;
        if entry.gzip {
            r.set(c"Content-Encoding", c"gzip");
        }
        Some(r.send(200, entry.mime, entry.body))
    }
    fn login(&self, r: &mut Request<'_>) -> bool {
        let gate = &self.shared.gate;
        if !gate.window.lock().unwrap().can_sign_in(gate.time()) {
            return reply(r, 409);
        }
        if !r.post || !(1..=128).contains(&r.len) {
            return reply(r, 400);
        }
        let retry = gate.retry();
        if retry != 0 {
            r.value(c"Retry-After", retry.to_string());
            return reply(r, 429);
        }
        let Some(data) = r.body(128) else {
            return false;
        };
        let valid = std::str::from_utf8(&data).is_ok_and(|s| self.credentials.verify(s));
        gate.limit.lock().unwrap().record(now(), valid);
        if !valid {
            r.value(c"Retry-After", gate.retry().to_string());
            return reply(r, 401);
        }
        let key = ticket::<16>();
        let grant = ticket::<16>();
        if !gate.connected()
            || !gate
                .window
                .lock()
                .unwrap()
                .sign_in(gate.time(), &key, &grant)
        {
            return reply(r, 403);
        }
        r.json(200, &json!({"session":key,"grant":grant}))
    }
    fn settings(&self, r: &mut Request<'_>, section: &str, key: &str, preview: bool) -> bool {
        let gate = &self.shared.gate;
        if !r.post {
            if preview {
                return reply(r, 404);
            }
            let Ok(data) = self.editor.read(&self.storage, section) else {
                return reply(r, 500);
            };
            if !gate.connected() || self.shared.session.cancelled() {
                return reply(r, 403);
            }
            return r.respond(data);
        }
        if matches!(section, "dial" | "ha-check" | "ha-search") {
            return reply(r, 404);
        }
        let grant = r.header(c"X-Puck-Upload");
        let allowed = || {
            gate.connected()
                && !self.shared.session.cancelled()
                && gate
                    .window
                    .lock()
                    .unwrap()
                    .permits(gate.time(), key, &grant)
        };
        if !allowed() {
            return reply(r, 403);
        }
        if r.header(c"Content-Type") != "application/json" {
            return reply(r, 400);
        }
        let Some(mut body) = r.body(if section == "pages" { 16384 } else { 8192 }) else {
            return reply(r, 400);
        };
        let Ok(text) = String::from_utf8(mem::take(&mut *body)) else {
            return reply(r, 422);
        };
        let mut pending = self.pending.lock().unwrap();
        let decision = self.editor.edit(
            &self.storage,
            &mut pending.account,
            section,
            Secret::new(text),
            preview,
        );
        if !allowed() {
            return reply(r, 403);
        }
        match decision {
            Err(_) => reply(r, 422),
            Ok(Decision::Preview(data)) => r.respond(data),
            Ok(offer) => {
                if !gate.window.lock().unwrap().claim(gate.time(), key, &grant) {
                    return reply(r, 403);
                }
                pending.edit = Some(offer);
                reply(r, 202)
            }
        }
    }
    fn stage(&self, r: &mut Request<'_>, writer: &mut Writer<Esp>) -> Result<()> {
        writer.begin(r.len, Source::Lan)?;
        println!("OTA HTTPS staging {} bytes", r.len);
        let s = &self.shared.session;
        let mut block = [0; 4096];
        while writer.received() < r.len {
            let n = r.read(&mut block).ok_or("Disconnected")?;
            if !self.shared.gate.connected() || s.cancelled() {
                return Err("Transfer cancelled".into());
            }
            writer.write(&block[..n])?;
            s.progress(writer.received(), r.len)?;
        }
        if !self.shared.gate.connected() {
            return Err("Disconnected".into());
        }
        let review = writer.complete()?;
        s.state().review = Some(Arc::new(review));
        Ok(())
    }
    fn request(&self, r: &mut Request<'_>) -> bool {
        let gate = &self.shared.gate;
        r.set(c"Cache-Control", c"no-store");
        r.set(c"X-Content-Type-Options", c"nosniff");
        if !gate.trusted(r.peer) || !r.same_origin(HOST) {
            return reply(r, 403);
        }
        if !r.post
            && let Some(result) = self.asset(r)
        {
            return result;
        }
        if r.path == "/api/session" {
            return self.login(r);
        }
        let key = r.header(c"X-Puck-Session");
        if !gate.window.lock().unwrap().authenticated(gate.time(), &key) {
            return reply(r, 401);
        }
        if r.path == "/api/live" {
            return viewer::serve(&self.shared, r);
        }
        if self.shared.frame.lock().unwrap().revision != 0 {
            return reply(r, 403);
        }
        let Some(path) = r.path.strip_prefix("/api/") else {
            return reply(r, 404);
        };
        let name = path.strip_prefix("preview/").unwrap_or(path);
        if matches!(
            name,
            "display" | "pages" | "scenes" | "room" | "ha" | "ha-search" | "ha-check" | "dial"
        ) {
            return self.settings(r, name, &key, name != path);
        }
        if name != "firmware" || name != path {
            return reply(r, 404);
        }
        if r.post {
            if !gate
                .window
                .lock()
                .unwrap()
                .claim(gate.time(), &key, &r.header(c"X-Puck-Upload"))
            {
                return reply(r, 403);
            }
            if r.header(c"Content-Type") != "application/octet-stream" || r.len == 0 {
                return reply(r, 400);
            }
            let mut p = self.pending.lock().unwrap();
            if let Err(e) = self.stage(r, &mut p.writer) {
                p.writer.abort();
                p.error = Some(e);
                return false;
            }
        }
        let review = self.shared.session.state().review.clone();
        let Some(offer) = review else {
            return reply(r, 404);
        };
        r.json(if r.post { 202 } else { 200 }, &offer.describe())
    }
}
