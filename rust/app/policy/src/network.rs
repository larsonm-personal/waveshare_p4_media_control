//! Station identity and the local addresses approved by the current
//! lease. The socket peer is authoritative. Forwarding headers have no
//! effect. The association scheduler is independent of HTTP and the SDK.
mod association;
pub use association::{Association, Connection};
use std::net::{Ipv4Addr, Ipv6Addr};

/// A validated IPv4 network with a nonzero prefix.
#[derive(Clone, Copy, Debug)]
pub struct Subnet {
    network: u32,
    prefix: u32,
}

impl Subnet {
    pub fn host(address: [u8; 4]) -> Self {
        Self {
            network: u32::from_be_bytes(address),
            prefix: 32,
        }
    }

    pub fn allows(self, peer: &[u8]) -> bool {
        let address = if let Ok(bytes) = <[u8; 4]>::try_from(peer) {
            u32::from_be_bytes(bytes)
        } else if let Ok(bytes) = <[u8; 16]>::try_from(peer) {
            let Some(v4) = Ipv6Addr::from(bytes).to_ipv4_mapped() else {
                return false;
            };
            u32::from(v4)
        } else {
            return false;
        };
        (address ^ self.network).leading_zeros() >= self.prefix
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
    pub fn lan(&self, configured: &str) -> Option<Subnet> {
        if self.interface.is_empty()
            || self.ssid.is_empty()
            || self.ssid != configured
            || matches!(self.address[0], 0 | 127 | 224..=255)
        {
            return None;
        }
        let mask = u32::from_be_bytes(self.mask);
        let prefix = mask.leading_ones();
        if prefix == 0 || prefix + mask.trailing_zeros() != 32 {
            return None;
        }
        Some(Subnet {
            network: u32::from_be_bytes(self.address),
            prefix,
        })
    }
    pub fn host(&self) -> String {
        Ipv4Addr::from(self.address).to_string()
    }
    pub fn local(&self, host: &str) -> bool {
        let Ok(ip) = host.parse::<Ipv4Addr>() else {
            return false;
        };
        let host_mask = !u32::from_be_bytes(self.mask);
        let host_id = u32::from(ip) & host_mask;
        self.address != ip.octets()
            && host_id != 0
            && host_id != host_mask
            && self
                .lan(&self.ssid)
                .is_some_and(|lan| lan.allows(&ip.octets()))
    }
}

#[cfg(test)]
mod tests;
