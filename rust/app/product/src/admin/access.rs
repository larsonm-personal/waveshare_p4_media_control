//! The live station's lease and the address of the accepted socket are
//! authoritative. Browser-supplied forwarding headers have no effect.
use std::net::{Ipv4Addr, Ipv6Addr};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};
#[derive(Default, Clone, Copy, Debug)]
pub struct Subnet {
    pub network: [u8; 4],
    pub prefix: u32,
}
impl Subnet {
    pub fn allows(self, peer: &[u8]) -> bool {
        if !(1..=32).contains(&self.prefix) {
            return false;
        }
        let ip = match peer.len() {
            4 => u32::from_be_bytes(peer.try_into().unwrap()),
            16 => {
                let bytes: [u8; 16] = peer.try_into().unwrap();
                let Some(v4) = Ipv6Addr::from(bytes).to_ipv4_mapped() else {
                    return false;
                };
                u32::from(v4)
            }
            _ => return false,
        };
        (ip ^ u32::from_be_bytes(self.network)).leading_zeros() >= self.prefix
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Station {
    pub interface: String,
    pub ssid: String,
    pub address: [u8; 4],
    pub mask: [u8; 4],
}
impl Station {
    pub fn lan(&self, configured: &str) -> Subnet {
        if self.interface.is_empty()
            || self.ssid.is_empty()
            || self.ssid != configured
            || matches!(self.address[0], 0 | 127 | 224..=255)
        {
            return Subnet::default();
        }
        let mask = u32::from_be_bytes(self.mask);
        let prefix = mask.leading_ones();
        if prefix + mask.trailing_zeros() != 32 {
            return Subnet::default();
        }
        Subnet {
            network: self.address,
            prefix,
        }
    }
    pub fn host(&self) -> String {
        Ipv4Addr::from(self.address).to_string()
    }
    pub fn local(&self, host: &str) -> bool {
        let Ok(ip) = host.parse::<Ipv4Addr>() else {
            return false;
        };
        self.address != ip.octets() && self.lan(&self.ssid).allows(&ip.octets())
    }
}
pub struct LoginLimit {
    next: u64,
    delay: u64,
}
impl Default for LoginLimit {
    fn default() -> Self {
        Self { next: 0, delay: 1 }
    }
}
impl LoginLimit {
    pub fn retry_after(&self, now: u64) -> u32 {
        self.next.saturating_sub(now).div_ceil(1000) as u32
    }
    pub fn record(&mut self, now: u64, accepted: bool) {
        if accepted {
            self.delay = 1;
        }
        self.next = now.saturating_add(self.delay * 1000);
        if !accepted {
            self.delay = (self.delay * 2).min(10);
        }
    }
}
pub fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

#[derive(Default)]
pub struct Window {
    deadline: u64,
    session: Zeroizing<String>,
    permission: Zeroizing<String>,
}
impl Window {
    pub const SECONDS: u32 = 3600;
    pub fn open(&mut self, now: u64) {
        self.close();
        self.deadline = now.saturating_add(u64::from(Self::SECONDS) * 1000);
    }
    pub fn close(&mut self) {
        *self = Self::default();
    }
    pub fn remaining(&self, now: u64) -> u32 {
        self.deadline.saturating_sub(now).div_ceil(1000) as u32
    }
    pub fn can_sign_in(&self, now: u64) -> bool {
        self.remaining(now) > 0 && self.session.is_empty()
    }
    pub fn sign_in(&mut self, now: u64, key: &str, grant: &str) -> bool {
        if !self.can_sign_in(now) || key.is_empty() || grant.is_empty() || key == grant {
            return false;
        }
        self.session.push_str(key);
        self.permission.push_str(grant);
        true
    }
    pub fn authenticated(&self, now: u64, key: &str) -> bool {
        self.remaining(now) > 0 && !self.session.is_empty() && same(&self.session, key)
    }
    pub fn permits(&self, now: u64, key: &str, grant: &str) -> bool {
        self.authenticated(now, key) && !self.permission.is_empty() && same(&self.permission, grant)
    }
    pub fn claim(&mut self, now: u64, key: &str, grant: &str) -> bool {
        if !self.permits(now, key, grant) {
            return false;
        }
        self.permission.zeroize();
        true
    }
}

/// High-entropy device tokens only. Human-chosen passwords must not use
/// this verifier. The clear token belongs exclusively on the local panel.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
pub struct Credentials {
    pub ssid: String,
    digest: Zeroizing<[u8; 32]>,
}
impl Credentials {
    pub fn generate(random: &[u8; 20]) -> Zeroizing<String> {
        let mut text = Zeroizing::new(String::with_capacity(23));
        for (i, &b) in random.iter().enumerate() {
            if i > 0 && i % 5 == 0 {
                text.push('-');
            }
            text.push(ALPHABET[(b & 31) as usize] as char);
        }
        text
    }
    fn digest(value: &str) -> Option<Zeroizing<[u8; 32]>> {
        if value.len() > 48 {
            return None;
        }
        let mut buf = Zeroizing::new([0; 20]);
        let mut used = 0;
        for b in value.bytes().filter(|b| !matches!(b, b'-' | b' ')) {
            let b = b.to_ascii_uppercase();
            if !ALPHABET.contains(&b) {
                return None;
            }
            *buf.get_mut(used)? = b;
            used += 1;
        }
        if used != buf.len() {
            return None;
        }
        #[cfg(target_os = "espidf")]
        let data = media_clients::lan::hash(&buf[..])?;
        #[cfg(not(target_os = "espidf"))]
        let data = {
            use sha2::{Digest, Sha256};
            Sha256::digest(&buf[..]).into()
        };
        Some(Zeroizing::new(data))
    }
    pub fn new(ssid: &str, text: &str) -> Option<Self> {
        if !(1..=32).contains(&ssid.len()) {
            return None;
        }
        Some(Self {
            ssid: ssid.into(),
            digest: Self::digest(text)?,
        })
    }
    pub fn verify(&self, text: &str) -> bool {
        Self::digest(text).is_some_and(|d| bool::from(d[..].ct_eq(&self.digest[..])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn station_leases_and_socket_families() {
        let lan = Subnet {
            network: [192, 0, 2, 128],
            prefix: 25,
        };
        let peer = [192, 0, 2, 129];
        assert!(lan.allows(&peer) && !lan.allows(&[192, 0, 2, 127]));
        assert!(lan.allows(&Ipv4Addr::from(peer).to_ipv6_mapped().octets()));
        assert!(
            !lan.allows(&[32, 1, 13, 184, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 2, 129])
                && !Subnet::default().allows(&peer)
        );
        let wifi = Station {
            interface: "st1".into(),
            ssid: "Room".into(),
            address: [10, 0, 0, 161],
            mask: [255, 255, 255, 224],
        };
        let local = [10, 0, 0, 190];
        assert!(wifi.lan("Room").allows(&local) && !wifi.lan("Room").allows(&[10, 0, 0, 159]));
        assert!(!wifi.lan("Guest").allows(&local) && !Station::default().lan("").allows(&local));
        let mut other = wifi.clone();
        other.address[3] += 1;
        assert_ne!(wifi, other);
        for mask in [[255, 0, 255, 0], [0; 4]] {
            other.mask = mask;
            assert!(!other.lan("Room").allows(&local));
        }
    }
    #[test]
    fn typed_tokens_and_shared_cooldown() {
        let code = Credentials::generate(&[1; 20]);
        let auth = Credentials::new("Room", &code).unwrap();
        assert_eq!(*code, "BBBBB-BBBBB-BBBBB-BBBBB");
        assert!(auth.verify(&code.to_lowercase().replace('-', " ")));
        assert!(!auth.verify("BBBBB-BBBBB-BBBBB-BBBBX") && !auth.verify(&"b".repeat(21)));
        let mut limit = LoginLimit::default();
        let mut t = 500;
        for wait in [1, 2, 4, 8, 10, 10] {
            assert_eq!(limit.retry_after(t), 0);
            limit.record(t, false);
            assert_eq!(limit.retry_after(t), wait);
            t += u64::from(wait) * 1000;
            assert_eq!(limit.retry_after(t - 1), 1);
        }
        limit.record(t, true);
        assert_eq!(limit.retry_after(t + 999), 1);
        assert_eq!(limit.retry_after(t + 1000), 0);
        limit.record(t + 1000, false);
        assert_eq!(limit.retry_after(t + 1000), 1);
    }
    #[test]
    fn one_claim_per_window() {
        let mut w = Window::default();
        let start = 1234;
        let end = start + 3600000;
        assert!(!w.sign_in(start, "one", "a"));
        w.open(start);
        assert_eq!(w.remaining(start), 3600);
        assert_eq!(w.remaining(end - 1), 1);
        assert!(w.sign_in(end - 1, "one", "a") && !w.sign_in(end, "three", "c"));
        assert!(!w.claim(end, "one", "a") && !w.authenticated(end, "one"));
        w.open(end);
        assert!(w.sign_in(end, "two", "b") && !w.sign_in(end, "three", "c"));
        assert!(!w.claim(end, "one", "a") && !w.claim(end, "two", "a"));
        assert!(w.permits(end, "two", "b") && !w.permits(end, "two", "a"));
        assert!(w.claim(end, "two", "b"));
        assert!(
            !w.claim(end, "two", "b") && !w.permits(end, "two", "b") && w.authenticated(end, "two")
        );
        w.close();
        assert!(!w.authenticated(end, "two"));
    }
}
