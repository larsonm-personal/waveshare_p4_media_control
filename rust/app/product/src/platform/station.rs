use super::sdk::media_wifi_read;
use crate::admin::Station;
use std::ffi::CStr;

pub fn current() -> Option<(Station, i32)> {
    let mut name = [0u8; 8];
    let mut ssid = [0u8; 33];
    let mut rssi = 0;
    let mut sta = Station::default();
    // esp_netif supplies the interface name. The adapter copies a maximum
    // length SSID (32 bytes), both IPv4 values and the signed RSSI.
    if !unsafe {
        media_wifi_read(
            name.as_mut_ptr().cast(),
            ssid.as_mut_ptr(),
            sta.address.as_mut_ptr(),
            sta.mask.as_mut_ptr(),
            &mut rssi,
        )
    } {
        return None;
    }
    sta.interface = CStr::from_bytes_until_nul(&name)
        .ok()?
        .to_str()
        .ok()?
        .into();
    sta.ssid = CStr::from_bytes_until_nul(&ssid)
        .ok()?
        .to_str()
        .ok()?
        .into();
    Some((sta, rssi))
}
pub fn bars(rssi: i32) -> i32 {
    [-85, -75, -65, -55]
        .into_iter()
        .filter(|&min| rssi >= min)
        .count() as i32
}
