//! A scan has two views. Webmin receives the public fields. The dial
//! shows a short label and returns an opaque, one-use selection.
use super::Endpoint;
use crate::prelude::*;
use puck_policy::approval::Window;
use std::net::Ipv4Addr;

pub struct Candidate {
    pub device: Endpoint,
    pub host: String,
    pub name: String,
}

#[derive(Default)]
pub struct Discoveries {
    pub devices: Vec<Candidate>,
    pub servers: BTreeMap<String, String>,
    pub failed: Vec<Endpoint>,
}

impl Discoveries {
    pub fn add(&mut self, device: Endpoint, host: &str, label: &str) {
        if !self
            .devices
            .iter()
            .any(|r| r.device == device && r.host == host)
        {
            self.devices.push(Candidate {
                device,
                host: host.to_owned(),
                name: label.to_owned(),
            });
        }
    }

    pub fn public(self) -> Json {
        let mut rows = Vec::with_capacity(self.devices.len() + self.servers.len());
        for c in self.devices {
            let mut row = json!({"device":c.device.key(),"host":c.host,"name":c.name});
            if c.device == Endpoint::Denon {
                row.set("model", c.name);
            }
            rows.push(row);
        }
        for (origin, name) in self.servers {
            rows.push(json!({"device":"home_assistant","origin":origin,"name":name}));
        }
        let mut result = Json::object();
        result["devices"] = Json::Array(rows);
        result["failed"] = Json::Array(
            self.failed
                .into_iter()
                .map(|v| Json::from(v.key()))
                .collect(),
        );
        result
    }
}

/// The local picker has no need for the full address or an API session.
pub struct CandidateLabel<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub last_octet: u8,
}

struct Issued {
    id: String,
    candidate: Candidate,
    last_octet: u8,
}

/// Keep each group of tickets with the settings and setup window that
/// produced it. A local search outlives a browser session.
#[derive(Default)]
pub struct Candidates {
    generation: u64,
    window: Option<Window>,
    entries: Vec<Issued>,
}

impl Candidates {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.window = None;
    }

    pub fn close_window(&mut self, window: Window) {
        if self.window == Some(window) {
            self.clear();
        }
    }

    pub fn replace(
        &mut self,
        results: Discoveries,
        generation: u64,
        window: Option<Window>,
        mut ticket: impl FnMut() -> String,
    ) {
        self.clear();
        self.generation = generation;
        self.window = window;
        for candidate in results.devices {
            let Ok(address) = candidate.host.parse::<Ipv4Addr>() else {
                continue;
            };
            let id = ticket();
            if id.is_empty() || self.entries.iter().any(|issued| issued.id == id) {
                continue;
            }
            self.entries.push(Issued {
                id,
                candidate,
                last_octet: address.octets()[3],
            });
        }
    }

    pub fn labels(&self) -> impl ExactSizeIterator<Item = CandidateLabel<'_>> {
        self.entries.iter().map(|entry| CandidateLabel {
            id: &entry.id,
            name: &entry.candidate.name,
            last_octet: entry.last_octet,
        })
    }

    pub fn take(
        &mut self,
        id: &str,
        device: &str,
        generation: u64,
        window: Option<Window>,
    ) -> Option<Candidate> {
        // Slots are consumed even when the next ownership check fails.
        // The display owns the order, so removal need not shift the list.
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        let result = self.entries.swap_remove(index).candidate;
        if self.generation != generation
            || (self.window.is_some() && self.window != window)
            || result.device.key() != device
        {
            return None;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64) -> Window {
        Window {
            owner: puck_policy::approval::BrowserId::new([7; 16]),
            id,
            deadline: 6000,
        }
    }

    fn search() -> Discoveries {
        let mut matches = Discoveries::default();
        matches.add(Endpoint::Denon, "192.0.2.1", "Main");
        matches.add(Endpoint::Denon, "192.0.2.2", "Other");
        matches
    }

    #[test]
    fn only_the_current_search_issues_one_use_choices() {
        let mut choices = Candidates::default();
        let mut sequence = 0;
        let mut issue = || {
            sequence += 1;
            sequence.to_string()
        };
        choices.replace(search(), 5, Some(window(10)), &mut issue);
        let old = choices.labels().next().unwrap().id.to_owned();
        choices.replace(search(), 5, Some(window(10)), issue);
        let rows: Vec<_> = choices.labels().map(|entry| entry.id.to_owned()).collect();
        assert_eq!(rows.len(), 2);
        assert!(choices.take(&old, "denon", 5, Some(window(10))).is_none());
        for (row, expected) in rows.iter().zip(["192.0.2.1", "192.0.2.2"]) {
            let selected = choices.take(row, "denon", 5, Some(window(10))).unwrap();
            assert_eq!(selected.host, expected);
            assert!(choices.take(row, "denon", 5, Some(window(10))).is_none());
        }
    }

    #[test]
    fn only_named_tickets_for_ipv4_devices_reach_the_picker() {
        let mut found = search();
        found.add(Endpoint::Tv, "not.an.address", "Invalid");
        found.add(Endpoint::Tv, "192.0.2.3", "TV");
        let mut tickets = ["one", "", "three"].into_iter();
        let mut choices = Candidates::default();
        choices.replace(found, 5, None, || tickets.next().unwrap().into());
        let shown = choices
            .labels()
            .map(|r| (r.id, r.name, r.last_octet))
            .collect::<Vec<_>>();
        assert_eq!(shown, [("one", "Main", 1), ("three", "TV", 3)]);
        assert!(choices.take("", "denon", 5, None).is_none());
    }

    #[test]
    fn a_repeated_ticket_cannot_select_two_hosts() {
        let mut choices = Candidates::default();
        choices.replace(search(), 5, Some(window(10)), || "same".into());
        assert_eq!(choices.labels().len(), 1);
        assert_eq!(
            choices
                .take("same", "denon", 5, Some(window(10)))
                .unwrap()
                .host,
            "192.0.2.1"
        );
        assert!(choices.take("same", "denon", 5, Some(window(10))).is_none());
    }

    #[test]
    fn rejected_choices_cannot_be_retried_after_a_context_change() {
        for (device, generation, grant) in [
            ("tv", 5, Some(window(10))),
            ("denon", 6, Some(window(10))),
            ("denon", 5, Some(window(11))),
        ] {
            let mut choices = Candidates::default();
            let mut tickets = ["first", "last"].into_iter();
            choices.replace(search(), 5, Some(window(10)), || {
                tickets.next().unwrap().into()
            });
            let id = "first";
            assert!(choices.take(id, device, generation, grant).is_none());
            assert!(choices.take(id, "denon", 5, Some(window(10))).is_none());
        }
    }

    #[test]
    fn closing_a_window_only_cancels_its_own_search() {
        let mut choices = Candidates::default();
        for (owner, valid) in [
            (Some(window(7)), false),
            (None, true),
            (Some(window(8)), true),
        ] {
            let mut tickets = ["first", "last"].into_iter();
            choices.replace(search(), 2, owner, || tickets.next().unwrap().into());
            choices.close_window(window(7));
            assert_eq!(
                choices.take("first", "denon", 2, Some(window(8))).is_some(),
                valid
            );
            choices.clear();
            assert!(choices.take("last", "denon", 2, Some(window(8))).is_none());
        }
    }

    #[test]
    fn discovery_preserves_the_first_label_per_device_and_host() {
        let mut found = Discoveries::default();
        found.add(Endpoint::Denon, "192.0.2.1", "AVR");
        found.add(Endpoint::Denon, "192.0.2.1", "Other");
        found.add(Endpoint::Tv, "192.0.2.1", "TV");
        found
            .servers
            .insert("http://192.0.2.2:8123".into(), "Home".into());
        found.failed.push(Endpoint::Shield);
        assert_eq!(
            found.public(),
            json!({
                "devices":[
                    {"device":"denon","host":"192.0.2.1","name":"AVR","model":"AVR"},
                    {"device":"tv","host":"192.0.2.1","name":"TV"},
                    {"device":"home_assistant","origin":"http://192.0.2.2:8123","name":"Home"}
                ],"failed":["shield"]
            })
        );
    }
}
