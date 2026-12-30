use super::{
    super::host::{Card, File, Selection},
    client::{Body, Client, Response},
    *,
};
use std::time::Duration;

// ESP-EMU may split a UART batch inside a UTF-8 character. Escape
// only the diagnostic copy. The actual HTTPS response stays UTF-8.
struct SerialJson<'a>(&'a str);
impl std::fmt::Display for SerialJson<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut tail = self.0;
        while let Some(index) = tail.find(|ch: char| !ch.is_ascii()) {
            f.write_str(&tail[..index])?;
            let ch = tail[index..].chars().next().unwrap();
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(f, "\\u{unit:04x}")?;
            }
            tail = &tail[index + ch.len_utf8()..];
        }
        f.write_str(tail)
    }
}
pub(super) struct Pc {
    shared: Arc<Shared>,
    commands: mpsc::Receiver<String>,
    preview: Arc<Mutex<String>>,
    session: Secret<String>,
    grant: Secret<String>,
    seconds: u32,
    retry: u32,
}
impl Pc {
    pub fn new(
        shared: Arc<Shared>,
        commands: mpsc::Receiver<String>,
        preview: Arc<Mutex<String>>,
    ) -> Self {
        Self {
            shared,
            commands,
            preview,
            session: Default::default(),
            grant: Default::default(),
            seconds: u32::MAX,
            retry: u32::MAX,
        }
    }
    fn client(&self, path: &str) -> Result<Client> {
        let mut client = Client::new(path)?;
        if !self.session.is_empty() {
            client.set(c"X-Puck-Session", &self.session)?;
        }
        Ok(client)
    }
    fn read(&self, path: &str) -> Result<Response> {
        self.client(path)?.request(&self.shared.session, Body::Get)
    }
    fn assets(&self) -> Result<()> {
        let page = self.read("/")?;
        let style = self.read("/webmin.css")?;
        if page.status != 200
            || !page.text.contains("id=\"password\"")
            || page.text.contains("@seconds@")
            || style.status != 200
            || !style.text.starts_with(":root{--fg:")
        {
            return Err("Missing page".into());
        }
        println!(
            "OTA HTTPS style {}",
            &style.text[6..style.text.find('}').ok_or("Missing theme")?]
        );
        for (name, field) in [
            ("display", "display"),
            ("room", "room"),
            ("scenes", "scene"),
            ("pages", "page"),
        ] {
            let script = self.read(&format!("/{name}.js"))?;
            if script.status != 200 || !script.text.contains(&format!("function {field}Fields(")) {
                return Err("Missing form".into());
            }
        }
        for section in [
            "live",
            "dial",
            "pages",
            "display",
            "scenes",
            "room",
            "ha",
            "ha-search",
            "ha-check",
        ] {
            println!(
                "OTA HTTPS private {section} {}",
                self.read(&format!("/api/{section}"))?.status
            );
        }
        Ok(())
    }
    fn login(&mut self, peer: &str) -> Result<Screen> {
        self.shared.gate.peer.store(
            match peer {
                "guest4" => 1,
                "guest6" => 2,
                "mapped" => 3,
                _ => 0,
            },
            Release,
        );
        if peer == "webtest" {
            self.assets()?;
        } else if peer == "guest4" {
            println!("OTA HTTPS guest page {}", self.read("/")?.status);
        }
        let mut bytes = Secret::new([0u8; 4096]);
        let password = match peer {
            "typed" => {
                Card::open(129)?.next(&mut bytes)?;
                if !(1..=128).contains(&bytes[0]) {
                    return Err("Invalid test password".into());
                }
                &bytes[1..=usize::from(bytes[0])]
            }
            "wrong" => &b"incorrect"[..],
            _ => PASSWORD.as_bytes(),
        };
        let response = self
            .client("/api/session")?
            .request(&self.shared.session, Body::Bytes(password))?;
        self.shared.session.state().login.progress.status = response.status.into();
        println!("OTA HTTPS login {}", response.status);
        match response.status {
            401 | 403 | 429 => Ok(Screen::Login),
            200 => {
                let body = Json::parse(response.text.as_bytes()).ok_or("Sign-in failed")?;
                self.session.push_str(body["session"].text());
                self.grant.push_str(body["grant"].text());
                if self.session.is_empty() || self.grant.is_empty() {
                    return Err("Sign-in failed".into());
                }
                Ok(Screen::Armed)
            }
            _ => Err("Sign-in failed".into()),
        }
    }
    fn send(&self, path: &str, file: &Selection, app: bool) -> Result<Response> {
        let mut client = self.client(path)?;
        if file.fault == "nosession" {
            client.set(c"X-Puck-Session", "")?;
        }
        if file.fault != "nogrant" {
            client.set(c"X-Puck-Upload", &self.grant)?;
        }
        client.set(
            c"Content-Type",
            if app {
                "application/octet-stream"
            } else {
                "application/json"
            },
        )?;
        let response = client.request(&self.shared.session, Body::Send(file))?;
        if response.status == 202 && file.fault == "replay" {
            drop(client);
            let mut again = self.client("/api/firmware")?;
            again.set(c"X-Puck-Upload", &self.grant)?;
            again.set(c"Content-Type", "application/octet-stream")?;
            let replay = again.request(&self.shared.session, Body::Bytes(&[0]))?;
            println!("OTA HTTPS replay {}", replay.status);
        }
        Ok(response)
    }
    fn upload(&self, file: &Selection) -> Result<Screen> {
        if !(1..=6 * 1024 * 1024).contains(&file.size) {
            return Err("Invalid size".into());
        }
        self.shared.session.show(Screen::Receiving);
        match self.send("/api/firmware", file, true) {
            Ok(r) if r.status == 202 => {
                println!("OTA HTTPS 202 application/json");
                *self.preview.lock().unwrap() = r.text.to_string();
            }
            Ok(r) if r.status == 401 => return Err("Session required".into()),
            Ok(r) if r.status == 403 => return Err("Upload refused".into()),
            Err(_) if file.fault != "offline" && !self.shared.session.cancelled() => {
                // A lost response permits one status read, never a second POST.
                if let Ok(r) = self.read("/api/firmware") {
                    println!("OTA HTTPS status {}", r.status);
                    if r.status == 200 {
                        *self.preview.lock().unwrap() = r.text.to_string();
                    }
                }
            }
            _ => {}
        }
        Ok(Screen::Review)
    }
    fn settings(&self, command: &str) -> Result<Screen> {
        if command == "denyha" {
            assistant::revoke();
            println!("OTA test account revoked");
            return Ok(Screen::Armed);
        }
        let (name, suffix) = command.split_once(' ').unwrap_or((command, ""));
        if (suffix.is_empty() || name == "ha-search")
            && matches!(
                name,
                "dial" | "display" | "pages" | "scenes" | "room" | "ha" | "ha-check" | "ha-search"
            )
        {
            self.shared.session.show(Screen::LoadingSettings);
            if name == "ha-search" {
                discovery::prepare(if suffix.is_empty() { "one" } else { suffix })?;
            }
            let r = self.read(&format!("/api/{name}"))?;
            if r.status != 200 || self.shared.session.cancelled() || !self.shared.gate.connected() {
                return Err("Settings unavailable".into());
            }
            println!("OTA {name} {}", SerialJson(r.text.as_str()));
            return Ok(Screen::Armed);
        }
        let preview = command.starts_with("draft ");
        let command = command.strip_prefix("draft ").unwrap_or(command);
        let (verb, data) = command.split_once(' ').unwrap_or((command, ""));
        let section = match verb {
            "view" => "display",
            "bind" => "pages",
            "tile" => "scenes",
            "room" => "room",
            "link" => "ha",
            _ => {
                println!("OTA busy");
                return Ok(Screen::Armed);
            }
        };
        let file = Selection::parse(&format!("file {data}"), Source::Lan)
            .ok_or("Settings edit refused")?;
        if file.file != File::App
            || file.size == 0
            || file.size > if section == "pages" { 16384 } else { 8192 }
        {
            return Err("Settings edit refused".into());
        }
        self.shared.session.show(Screen::CheckingSettings);
        let path = if preview {
            format!("/api/preview/{section}")
        } else {
            format!("/api/{section}")
        };
        let response = self.send(&path, &file, false);
        let status = response.as_ref().map_or(0, |r| r.status);
        if preview
            && let Ok(r) = response
            && status == 200
        {
            println!("OTA draft {}", SerialJson(r.text.as_str()));
        }
        println!(
            "OTA HTTPS {} {status}",
            if preview { "draft" } else { section }
        );
        if matches!(status, 200 | 422) && self.shared.gate.connected() {
            Ok(Screen::Armed)
        } else {
            Ok(Screen::WheelReview)
        }
    }

    fn refresh(&mut self) -> bool {
        let gate = &self.shared.gate;
        let left = gate.left();
        let retry = gate.retry();
        if gate.changed.load(Acquire) {
            println!("OTA LAN changed");
            return false;
        }
        if left == 0 {
            println!("OTA LAN expired");
            return false;
        }
        if left != self.seconds || retry != self.retry {
            let mut s = self.shared.session.state();
            s.login.progress.remaining = left;
            s.login.progress.retry = retry;
            if self.seconds != left {
                self.seconds = left;
                println!("OTA LAN time {left}");
            }
            if self.retry != retry {
                self.retry = retry;
                println!("OTA LAN retry {retry}");
            }
        }
        true
    }
    pub fn serve(&mut self) -> Result<Screen> {
        let mut screen = Screen::Login;
        self.shared.session.show(screen);
        loop {
            if self.shared.session.cancelled() || !self.refresh() {
                return Ok(Screen::Menu);
            }
            let command = match self.commands.recv_timeout(Duration::from_millis(50)) {
                Ok(cmd) => cmd,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Ok(Screen::Menu),
            };
            if command == "close" {
                return Ok(Screen::Menu);
            }
            if screen == Screen::Login {
                let Some(peer) = command.strip_prefix("login ") else {
                    println!("OTA busy");
                    continue;
                };
                if !matches!(
                    peer,
                    "pc" | "webtest" | "typed" | "guest4" | "guest6" | "mapped" | "wrong"
                ) {
                    continue;
                }
                self.shared.session.show(Screen::SigningIn);
                screen = self.login(peer)?;
                self.retry = u32::MAX;
            } else if command == "follow" {
                self.shared.session.show(Screen::Live);
                self.follow();
                return Ok(Screen::Room);
            } else if let Some(file) = Selection::parse(&command, Source::Lan) {
                return self.upload(&file);
            } else {
                screen = self.settings(&command)?;
                if screen != Screen::Armed {
                    return Ok(screen);
                }
            }
            self.shared.session.show(screen);
        }
    }
    fn follow(&mut self) {
        let mut frames = 0;
        let mut unchanged = 0;
        let Ok(mut client) = self.client("/api/live") else {
            return;
        };
        let mut tag = String::new();
        while !self.shared.session.cancelled() && self.refresh() {
            if let Ok(line) = self.commands.try_recv()
                && let Some(input) = line.strip_prefix("input ")
                && let Some((version, gesture)) = input.split_once(' ')
            {
                let mut submit = || -> Result<Response> {
                    client.set(c"If-None-Match", "")?;
                    client.set(c"X-Puck-Input", version)?;
                    client.set(c"X-Puck-Gesture", gesture)?;
                    client.live(true)
                };
                let Ok(r) = submit() else {
                    break;
                };
                println!("OTA input-status {} {}", r.status, r.version);
                if client.set(c"X-Puck-Input", "").is_err()
                    || client.set(c"X-Puck-Gesture", "").is_err()
                {
                    break;
                }
            }
            if client.set(c"If-None-Match", &tag).is_err() {
                break;
            }
            let start = now();
            let Ok(r) = client.live(false) else {
                break;
            };
            if self.shared.session.cancelled() || !self.shared.gate.connected() {
                break;
            }
            if !r.tag.is_empty() {
                tag = r.tag;
            }
            if r.status == 200 && !r.text.is_empty() {
                frames += 1;
                println!(
                    "OTA input-version {}",
                    if r.version.is_empty() {
                        "0"
                    } else {
                        &r.version
                    }
                );
                println!("OTA live {}", SerialJson(r.text.as_str()));
                println!(
                    "OTA frame {} bytes {} ms {} free",
                    r.text.len(),
                    now() - start,
                    sdk::esp_get_free_heap_size()
                );
            } else if r.status == 304 && r.text.is_empty() {
                unchanged += 1;
            } else {
                break;
            }
            task::pause(250);
        }
        println!("OTA live-end {frames} frames {unchanged} unchanged");
    }
}
