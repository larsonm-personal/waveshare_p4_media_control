use super::sdk::*;
use std::{ffi::CStr, net::Ipv4Addr};
pub struct Service {
    pub host: String,
    pub port: u16,
    pub instance: String,
    pub location: String,
    pub url: String,
}
pub fn query(service: &CStr) -> Option<Vec<Service>> {
    let mut found = Vec::new();
    let ctx = std::ptr::from_mut(&mut found);
    // SAFETY: The adapter calls media_mdns_found synchronously and never retains ctx.
    unsafe { media_mdns(ctx.cast(), service.as_ptr()) }.then_some(found)
}

impl Service {
    pub(super) fn from_query(
        ip: [u8; 4],
        port: u16,
        instance: Option<&CStr>,
        location: &[u8],
        url: &[u8],
    ) -> Self {
        Self {
            host: Ipv4Addr::from(ip).to_string(),
            port,
            instance: instance.unwrap_or_default().to_string_lossy().into_owned(),
            location: String::from_utf8_lossy(location).into_owned(),
            url: String::from_utf8_lossy(url).into_owned(),
        }
    }
}
