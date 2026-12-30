use super::*;
use crate::platform::discovery;
use media_clients::denon::Receiver;
use std::{
    net::{Ipv4Addr, UdpSocket},
    time::Duration,
};

#[derive(Default)]
struct Results {
    devices: Vec<Json>,
    failed: Vec<&'static str>,
}
impl Results {
    fn add(&mut self, kind: &str, host: &str, label: &str) {
        if self
            .devices
            .iter()
            .any(|r| r["device"] == kind && r["host"] == host)
        {
            return;
        }
        let mut row = json!({"device":kind,"host":host,"name":label});
        if kind == "denon" {
            row.set("model", label);
        }
        self.devices.push(row);
    }
    fn mdns(&mut self, shield: bool) {
        let (service, kind) = if shield {
            (c"_androidtvremote2", "shield")
        } else {
            (c"_home-assistant", "home_assistant")
        };
        let Some(rows) = discovery::query(service) else {
            self.failed.push(kind);
            return;
        };
        let mut servers = BTreeMap::new();
        for row in rows {
            if !super::super::local(&row.host) {
                continue;
            }
            if shield {
                if row.port == 6466 {
                    self.add(
                        kind,
                        &row.host,
                        if row.instance.is_empty() {
                            "Android TV"
                        } else {
                            &row.instance
                        },
                    );
                }
                continue;
            }
            // The advertised URL supplies a scheme hint only. Always use
            // the responding station address and advertised service port.
            let mut label = if row.location.is_empty() {
                row.instance
            } else {
                row.location
            };
            if label.is_empty() || label.len() > 96 {
                label = "Home Assistant".into();
            }
            let tls = row.url.starts_with("https://") || row.url.is_empty() && row.port == 443;
            let scheme = if tls { "https" } else { "http" };
            let origin = format!("{scheme}://{}:{}", row.host, row.port);
            servers.entry(origin).or_insert(label);
        }
        for (origin, name) in servers {
            self.devices
                .push(json!({"device":kind,"origin":origin,"name":name}));
        }
    }
    fn ssdp(&mut self, tv: bool, denon: bool, check: &Check) {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok();
        let ask = |target: &str| {
            let query = format!(
                "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n"
            );
            socket.as_ref().is_some_and(|s| {
                s.send_to(query.as_bytes(), (Ipv4Addr::new(239, 255, 255, 250), 1900))
                    .ok()
                    == Some(query.len())
            })
        };
        if tv && !ask("urn:lge-com:service:webos-second-screen:1") {
            self.failed.push("tv");
        }
        if denon && !ask("urn:schemas-denon-com:device:AiosDevice:1") {
            self.failed.push("denon");
        }
        ask("urn:schemas-upnp-org:device:MediaRenderer:1");
        let Some(socket) = socket else { return };
        if socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .is_err()
        {
            return;
        }
        let mut candidates = BTreeSet::new();
        let deadline = now() + 2500;
        let mut buf = [0; 1500];
        while !check.cancelled() && now() < deadline {
            let Ok((n, peer)) = socket.recv_from(&mut buf) else {
                continue;
            };
            let host = peer.ip().to_string();
            if !super::super::local(&host) {
                continue;
            }
            let text = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
            if !text.starts_with("http/1.1 200") {
                continue;
            }
            if tv
                && ["lge-com", "webos", "lg tv", "lg smart"]
                    .iter()
                    .any(|s| text.contains(s))
            {
                self.add("tv", &host, "LG webOS");
            }
            if denon && text.contains("denon") && candidates.len() < 8 {
                candidates.insert(host);
            }
        }
        drop(socket);
        for host in candidates {
            if check.cancelled() {
                return;
            }
            if let Some(model) = Receiver::probe(&host)
                && (3..=48).contains(&model.len())
                && model
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'-'))
            {
                self.add("denon", &host, &model);
            }
        }
    }
}
pub(super) struct Search;
impl Driver for Search {
    fn reset(&mut self, _: &Json) {}
    fn period(&self) -> u32 {
        0
    }
    fn run(&mut self, job: &Job, _: &mut Sample, check: &Check) -> Response {
        if job.op != Op::Discover {
            return Response::default();
        }
        let kind = job.data["device"].text();
        let want = |name: &str| kind == "all" || name == kind;
        let mut results = Results::default();
        if want("tv") || want("denon") {
            results.ssdp(want("tv"), want("denon"), check);
        }
        if want("shield") && !check.cancelled() {
            results.mdns(true);
        }
        if want("home_assistant") && !check.cancelled() {
            results.mdns(false);
        }
        Response::data(obj!("devices"=>results.devices,"failed"=>results.failed))
    }
}
