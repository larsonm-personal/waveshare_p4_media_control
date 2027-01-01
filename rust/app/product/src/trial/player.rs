//! A synthetic GATT peer for the signed simulator only. Use the product
//! storage implementation and a fresh connection for every subscription.
use super::{Nvs, Result};
use hid_input::{
    Identity,
    media_keys::{LinkId, Report},
    output::Handles,
    player::Link,
};
use puck_profiles::devices::{
    Devices,
    output::{Candidate, Output, Target},
};

const MEDIA: Handles = Handles {
    value: 21,
    descriptor: 22,
};
const NAV: Handles = Handles {
    value: 23,
    descriptor: 24,
};

#[derive(Default)]
struct Adapter {
    trusted: Option<Identity>,
    sent: Vec<(u16, u8)>,
}

impl Link for Adapter {
    fn trusted(&self, handle: u16, peer: Identity) -> bool {
        handle == 5 && self.trusted == Some(peer)
    }
    fn notify(&mut self, handle: u16, attribute: u16, value: u8) -> bool {
        assert_eq!(handle, 5);
        self.sent.push((attribute, value));
        true
    }
}

fn address(target: Target) -> Identity {
    Identity {
        kind: 1,
        address: [if target == Target::Phone { 93 } else { 94 }; 6],
    }
}

pub struct Trial {
    output: Output,
    adapter: Adapter,
}

impl Trial {
    pub fn open(devices: &Devices) -> Result<Self> {
        Ok(Self {
            output: Output::open(devices, &Nvs, MEDIA, Some(NAV))?,
            adapter: Adapter::default(),
        })
    }

    pub fn empty(&mut self) {
        assert!(self.output.server(Target::Phone).is_none());
        assert!(self.output.server(Target::Shield).is_none());
    }

    pub fn bind(&mut self, devices: &mut Devices, target: Target) -> Result<()> {
        let invite = self.output.begin(target, 0).unwrap();
        let candidate = Candidate {
            identity: address(target),
            token: LinkId::new(1).unwrap(),
            handle: 5,
        };
        self.adapter.trusted = None;
        assert!(
            self.output
                .review(&invite, candidate, &self.adapter, 1)
                .is_none()
        );
        self.adapter.trusted = Some(candidate.identity);
        let prompt = self
            .output
            .review(&invite, candidate, &self.adapter, 5)
            .unwrap();
        assert!(!self.output.advertising(6));
        self.output
            .confirm(prompt, devices, &Nvs, candidate, &self.adapter, 10)?;
        assert!(self.output.server(target).unwrap().media().is_none());
        Ok(())
    }

    pub fn connect(&mut self, target: Target) -> LinkId {
        let nav = target == Target::Shield;
        let other = if nav { Target::Phone } else { Target::Shield };
        assert!(self.output.server(other).is_none());
        let server = self.output.server(target).unwrap();
        let connection = server.connect(5, true).unwrap();
        let link = &mut self.adapter;
        link.trusted = Some(address(other));
        server.security(link, connection, true);
        assert_eq!(
            server.subscribe(link, connection, NAV.descriptor, &[1, 0]),
            nav
        );
        if !nav {
            assert!(server.subscribe(link, connection, MEDIA.descriptor, &[1, 0]));
        }
        assert!(link.sent.is_empty());
        link.trusted = Some(address(target));
        server.security(link, connection, true);
        if nav {
            server.navigation().unwrap()
        } else {
            server.media().unwrap()
        }
    }

    pub fn send(&mut self, target: Target, link: LinkId, usage: u16) {
        let server = self.output.server(target).unwrap();
        assert!(server.send(&mut self.adapter, Report { link, usage }));
    }

    pub fn released(&self, target: Target, key: u8) {
        let attr = if target == Target::Phone {
            MEDIA.value
        } else {
            NAV.value
        };
        assert_eq!(self.adapter.sent, [(attr, 0), (attr, key), (attr, 0)]);
    }

    pub fn forget(&mut self, devices: &mut Devices, target: Target) -> Result<()> {
        let prompt = self.output.review_forget(100).unwrap();
        assert_eq!(
            self.output
                .forget(prompt, devices, &Nvs, &mut self.adapter, 110)?,
            address(target)
        );
        self.empty();
        Ok(())
    }
}
