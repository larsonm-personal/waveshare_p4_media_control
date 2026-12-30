# Home Assistant discovery on ESP-IDF

Call [`ha_discovery::search()`](../../rust/runtime/src/assistant/discovery.rs) on a worker after the default Wi-Fi station has an IPv4 lease. It asks for `_home-assistant._tcp.local.` for 1.5 seconds, requesting at most eight service records. A failed search returns `std::nullopt`. A search with no replies returns an empty list. For example, a successful scan in the simulator can return `{"Cinema", "https://192.0.2.163:8444"}`.

[Espressif mDNS](https://components.espressif.com/components/espressif/mdns) (Apache-2.0) handles the query and DNS records. The [version catalog](../../third_party/versions.json) pins the component. This module filters the results to the station and its IPv4 subnet. It combines each local address with the service port. Only the scheme from [Home Assistant's announcement](https://github.com/home-assistant/core/blob/dev/homeassistant/components/zeroconf/__init__.py) is useful here. The URL itself might name a public server.

[Webmin](../local_admin/web/ha_editor.js) asks for suggestions without a Home Assistant token. Choosing a server fills the address. The separate [enrollment flow](../ha_enrollment/README.md) requires HTTPS, checks the token and waits for local approval before saving.

## Try it offline

The [virtual station](../../rust/app/product/src/trial/discovery.rs) answers the outgoing PTR query with compressed DNS-SD records over lwIP. Each peer also announces an address outside the station's /27. The HTTPS test peer runs on the emulated P4's loopback interface. Its simulated LAN address stays in the account so Webmin, USB and token reuse agree after a reboot.

Follow the [Webmin walkthrough](../../desktop/firmware/README.md#using-webmin). The [firmware test](../../desktop/firmware/tests/updates/check_ha_discovery.mjs) runs with `.\desktop\firmware\build.ps1 -Ota -Check`. The live PC controller still uses its host network. Physical Wi-Fi discovery remains a board check.
