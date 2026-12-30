use super::*;
use crate::platform::discovery;
use denon_client::Receiver;
use std::{
    net::{Ipv4Addr, UdpSocket},
    time::Duration,
};

pub(super) struct Search;
impl Search {
    fn mdns(results: &mut Discoveries, shield: bool) {
        let (service, kind) = if shield {
            (c"_androidtvremote2", Endpoint::Shield)
        } else {
            (c"_home-assistant", Endpoint::Assistant)
        };
        let Some(rows) = discovery::query(service) else {
            results.failed.push(kind);
            return;
        };
        for row in rows {
            if !super::super::local(&row.host) {
                continue;
            }
            if shield {
                if row.port == 6466 {
                    results.add(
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
            results.servers.entry(origin).or_insert(label);
        }
    }
    fn ssdp(results: &mut Discoveries, tv: bool, denon: bool, check: &Check) {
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
            results.failed.push(Endpoint::Tv);
        }
        if denon && !ask("urn:schemas-denon-com:device:AiosDevice:1") {
            results.failed.push(Endpoint::Denon);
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
                results.add(Endpoint::Tv, &host, "LG webOS");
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
                results.add(Endpoint::Denon, &host, &model);
            }
        }
    }
}
impl Driver for Search {
    fn reset(&mut self, _: &Subscription) {}
    fn period(&self) -> u32 {
        0
    }
    fn run(&mut self, job: &Job, _: &mut Sample, check: &Check) -> Response {
        let Op::Discover(kind) = job.op else {
            return Response::default();
        };
        let want = |id| kind.is_none_or(|k| k == id);
        let mut results = Discoveries::default();
        if want(Endpoint::Tv) || want(Endpoint::Denon) {
            Self::ssdp(
                &mut results,
                want(Endpoint::Tv),
                want(Endpoint::Denon),
                check,
            );
        }
        if want(Endpoint::Shield) && !check.cancelled() {
            Self::mdns(&mut results, true);
        }
        if want(Endpoint::Assistant) && !check.cancelled() {
            Self::mdns(&mut results, false);
        }
        Response::reply(Reply::Found(Box::new(results)))
    }
}
