# Reusing projects in the media puck

> Historical checkpoint. For current source paths, diagrams and verification,
> see [the application port](rust-cutover.md). Paths shown as code refer to this checkpoint.

**Keep the direct Denon module.** Windows uses WinHTTP and the [P4 adapter](../modules/denon/README.md#read-from-esp-idf) uses ESP-IDF's `esp_http_client`. They share Denon queries, response parsers, the command encoder and the final zone comparison. Both have passed a [guarded volume step](../modules/denon/README.md#guarded-commands-on-esp-idf) against a simulated receiver, including a lost reply.

The [physical puck backlog](backlog.md#physical-puck) tracks [the Waveshare build](../hardware/README.md) (BOARD-01a), the emulated Denon write (BOARD-03d) and checks over real Wi-Fi (BOARD-03).

Choose a dependency by the work it removes. A good fit owns a whole responsibility, can be called without its original UI or device inventory, and leaves the puck in charge of retries and scenes. For example, Beamhound (`modules/ir_picker/CMakeLists.txt`) supplies the picker's index and matching algorithm through a pinned set of C++ files. We can update it without carrying a fork. Prefer an upstream package when it covers the same work.

## Denon comparison

The portable part is small. controls.cpp and avr.cpp total 307 lines at review time. They already use TinyXML-2. windows.cpp handles WinHTTP. The useful comparison is whether an upstream client can remove receiver code while preserving the following behavior.

- One main-zone interface for power, mute, absolute half-dB level, input and sound mode. Dynamic Compression, Audyssey Dynamic Volume, Loudness Management and Dynamic EQ must remain distinct.
- Separate incoming audio format and sample rate, listening mode, HDMI input and output. Recheck the source before associating delayed diagnostics with it. Treat an unavailable setting as unknown.
- Direct operation with the PC and Home Assistant offline once the board is running. Keep the volume ceiling, plug timing, retry limit and scene changes in the application.

### Two isolated builds

I compiled two sets of unmodified upstream files as separate static libraries with Visual Studio 2022 on Windows x64. A local C++ test supplied 25 synthetic receiver messages. No application, socket, audio or receiver was involved. The two columns describe only the selected text parsers. The puck normally reads XML.

| Probe | [DenonControl serial parser](https://github.com/ThijsWithaar/DenonControl/blob/7e65bc1e04133fb521403a9480b49a1f17b670f4/lib/serial.cc) | [svc_denon codecs](https://github.com/lostonekz/denon-spotify-controller/tree/cb458015d7e167e99fbd48ac19dd6ed0b390355d/components/svc_denon/) |
| --- | --- | --- |
| `MV45` then `MV455` in Denon display units | 45, 45 | 45.0, 45.5 |
| `MVMAX 98` | No level event | Separate maximum report |
| Current input tokens recognized | 5 of 12, including MPLAY | 11 of 12, missing AUX2 |
| BD, MPLAY, SAT/CBL, BT | Only MPLAY | All four |
| Stereo, Direct, Pure Direct | All three | All three |
| `PSDRC MID`, `PSDYNVOL LIT`, `PSDYNEQ ON` | Three distinct callbacks | Outside the tables |
| `PSLOM ON` | No callback | Outside the tables |

A dial step changes the target by 0.5 dB. A real change could look like a missed command. The input counts describe parser coverage only. A decoder name can also come back after requesting Auto.

**[ThijsWithaar/DenonControl](https://github.com/ThijsWithaar/DenonControl/tree/7e65bc1e04133fb521403a9480b49a1f17b670f4)** (GPL-2.0). Its [library target](https://github.com/ThijsWithaar/DenonControl/blob/7e65bc1e04133fb521403a9480b49a1f17b670f4/lib/CMakeLists.txt) can be separated from Qt but uses C++20, Boost and threads. The test linked only `lib/serial.cc` and `lib/string.cc` with their public headers. The separate [HTTP interface](https://github.com/ThijsWithaar/DenonControl/blob/7e65bc1e04133fb521403a9480b49a1f17b670f4/lib/include/Denon/appInterface.h) has a double volume field, so the loss above applies to serial events. That interface would still need our signal and processing readback.

**[lostonekz/denon-spotify-controller](https://github.com/lostonekz/denon-spotify-controller/tree/cb458015d7e167e99fbd48ac19dd6ed0b390355d)** (Apache-2.0). The closest Beamhound-style candidate. Compile `denon_codec.c` and `denon_codec_tables.c` with the public includes of `svc_denon` and `core_types`. The C functions work from C++ without ESP-IDF. The code handles text events while the current volume endpoint accepts signed dB directly. The [full receiver service](https://github.com/lostonekz/denon-spotify-controller/blob/cb458015d7e167e99fbd48ac19dd6ed0b390355d/components/svc_denon/CMakeLists.txt) brings its own state, event bus, network layer and command handling. Revisit just the parsers if measured HTTP latency justifies receiving text events. Most receivers offer [a single Telnet connection](https://www.home-assistant.io/integrations/denonavr/), which an existing controller may occupy. Check ownership first.

### Other Denon options

- **[ol-iver/denonavr](https://github.com/ol-iver/denonavr/tree/a8209c44f036661b2ec3e908510464f7904263a2)** (MIT, Python) is a good desktop reference for receiver discovery, inputs, volume, modes and Audyssey. Its [AppCommand definitions](https://github.com/ol-iver/denonavr/blob/a8209c44f036661b2ec3e908510464f7904263a2/denonavr/appcommand.py) cover Dynamic EQ and Dynamic Volume. I found no equivalent for the puck's combined `GetAudioInfo`, `GetVideoInfo` and `GetSurroundParameter` read there. If an input label or Audyssey value disagrees during AVR-07, compare the two readers over HTTP. That needs no permanent Python process.
- **[Harmony-NG plugins](https://github.com/Harmony-NG/harmony-ng-plugins/tree/718c0c297570c6ea4307497ec7a3e89b2ac9012b)** (MIT, C) span Denon, LG, Android TV and Roku. The [receiver plugin](https://github.com/Harmony-NG/harmony-ng-plugins/blob/718c0c297570c6ea4307497ec7a3e89b2ac9012b/denon-avr/denon_avr.c) has a main loop, Hub inventory, Telnet and HTTP fallback. Its [shared utilities](https://github.com/Harmony-NG/harmony-ng-plugins/blob/718c0c297570c6ea4307497ec7a3e89b2ac9012b/common/wol.h) assume Linux facilities. Use these projects for protocol examples. Extracting the plugin would duplicate the puck's worker and require a host compatibility layer.
- **[Denon-AVR-control-ESP32](https://github.com/janphoffmann/Denon-AVR-control-ESP32/tree/caef681845253a07451ec444f9af1c857fec241f)** uses Arduino, AsyncTCP and serial or Telnet. **[DenonAVRStatus-IDF](https://github.com/dk307/DenonAVRStatus-IDF/blob/1ac9715c1101451104c5a7a0025ce8a124d9019a/main/CMakeLists.txt)** is an ESP-IDF UART and display project. Neither offers the LAN XML path used here.

## Where reuse pays off

| Area | Choice and next check |
| --- | --- |
| Board and display | The [hardware project](../hardware/README.md) uses the [board package](https://components.espressif.com/components/waveshare/waveshare_boards) and the display and wireless helpers from the [Waveshare examples](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/ESP-IDF). Check panel, touch and wireless setup on the board in BOARD-01. Test the separate CW and CCW pulses before choosing an encoder helper. |
| Network transport | BOARD-03a uses [ESP-IDF esp_http_client](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/protocols/esp_http_client.html) in a worker. The [emulated P4](../modules/denon/README.md#emulate-the-receiver-test) and Windows parser agree on the shared sample. Check the real network path during BOARD-03. Measure latency and peak memory before adding a push connection. |
| LG | Keep [aiowebostv](../modules/lg_webos/README.md) on Windows. Check whether HDMI-CEC already covers power and routing. [Smart Remote+ for CYD](https://github.com/griches/smart-remote-plus-cyd/blob/17d3c7a7cf5acb7265a043a2a51a1bc82389298a/include/lgtv.h) separates the TV from the touchscreen but still depends on Arduino, WebSocketsClient and its TV store. If a specific direct control is missing, evaluate [ESP WebSocket Client](https://components.espressif.com/components/espressif/esp_websocket_client) for transport. Pairing, saved keys and webOS requests would still need an adapter. |
| Shield and disc | Retain [androidtvremote2](../modules/android_tv/README.md), [PyChromecast](../modules/cast_status/README.md) and [panacotta](../modules/panasonic_bluray/README.md) for desktop use. [Android TV Remote v2 for ESP32](https://github.com/nguyluky/ESP32_android_tv_remote_v2/blob/3d58965bfdad03e4335f45d88eef0f0a52fd9917/platformio.ini) builds its device target under Arduino. Its separate native test configuration does not prove P4 support. [Remote v2 lacks playback status](https://www.home-assistant.io/integrations/androidtv_remote/), so a working remote still needs a playback source. |
| Athom | Keep [aioesphomeapi](../modules/closet_ir/README.md). If Windows needs to remove Python, [cpp-esphome-api](https://github.com/aurimasniekis/cpp-esphome-api/tree/73a5db91a4e781ee136a69cfcf9ac376d9823ffa) exports `esphome::api` for C++17 hosts. Its [schema](https://github.com/aurimasniekis/cpp-esphome-api/blob/73a5db91a4e781ee136a69cfcf9ac376d9823ffa/proto/api.proto) contains service responses and raw infrared timings. Test a service reply and a synthetic frame first. The project targets hosts, so its Asio client does not settle IR-04 on the P4. |
| BLE media keys | Use the [ESP-IDF HID host and device profiles](https://github.com/espressif/esp-idf/tree/v5.5.4/components/esp_hid) for the first tests. The [P4 check](../modules/hid_remote/README.md#check-the-p4-without-a-radio) initializes both and reads the local report map back. In the emulated P4 test, connecting the clicker last caused the device helper to address it on the next report. Use the [per-player output adapter](../modules/hid_remote/README.md#send-to-one-nimble-player) with NimBLE notifications for dual-role tests. Verify both orders on the real radio. Keep clicker mapping and the selected destination outside the stack. |
| Clicker input | The optional [input decoder](../modules/hid_remote/README.md#decode-an-external-clicker) uses [hid-report-parser](https://github.com/pasztorpisti/hid-report-parser/tree/2ec9b054decd44a7560d1554e56593e18b4df29b) (MIT) for report IDs, bit positions and usage arrays. CMake verifies a pinned archive. The parser stays private to the input target. The router can still be reused on its own. Tested with synthetic descriptors on Windows and the emulated P4. |
| Optional keypad | If USB host wiring and power check out under HID-01, use [Espressif's HID host component](https://components.espressif.com/components/espressif/usb_host_hid) for device and report handling. Keep media-key mapping in the puck. Sending keys to the Shield is a separate role. |
| Roku and plugs | A hub plugin does not resolve [Roku's restrictions on ECP commands](https://developer.roku.com/dev/docs/external-control-api). Keep ROKU-01 open. Leave the two existing Home Assistant switches alone. |

## When to change the decision

Reopen the receiver choice for a measured limitation, such as stale status during fast turns or missing diagnostics on the installed model. Run the same samples against a pinned candidate, then check standby, input changes, half-steps and missing fields with recorded XML. Adopt it if it removes more code than its adapter adds and works with the PC offline. A project that only solves desktop playback can remain an optional desktop dependency.

See the [hardware and receiver trials](backlog.md#direct-receiver) for what remains unverified.

## Firmware ideas from Roon Knob

**Plan the flash layout with the first physical build. Keep USB recovery independent of Wi-Fi.** These are design options for the puck. [HiPhi Dial](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/docs/usage/DIAL.md) uses an ESP32-S3 and a bridge. Our [Waveshare P4](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) needs its second ESP32 for Wi-Fi and Bluetooth. Keep that radio firmware separate from routine P4 updates.

### What to decide before the first installation

- **Reserve space for rollback.** HiPhi [needed a USB reflash](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/docs/usage/OTA_UPDATES.md#one-time-reflash-for-the-new-partition-table) to add update slots. Our [emulator settings](../src/tests/esp_idf/sdkconfig.defaults) use a single app and 4 MB flash. The [hardware layout](../hardware/README.md#flash-layout) uses [ESP-IDF's P4 partition support](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-guides/partition-tables.html) with two 6 MiB app slots, fixed NVS and OTA metadata. Bootloader rollback is enabled. The [OTA experiment](firmware-updates.md) now exercises transfer and rollback in ESP-EMU. Physical recovery and production signing remain open.
- **Identify the exact build.** Two local P4 test images reported `dial_check` version `1` to esptool but had different SHA-256 prefixes (`2d3d230e8198` and `d098935dfc27`). The hardware project is named `media_puck`. Borrow the idea of a [build record](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/scripts/firmware_artifact_cache.py#L47-L75) with board revision, app version, layout, settings schema and image digest. Show a short build ID in Settings and the boot log. Offer only the hardware build for installation.
- **Keep a tested USB recovery bundle.** For one puck, simplify [HiPhi's release channels](https://firmware.hiphi.audio/) to **Candidate** and **Last known good**. After a successful board trial, save the exact tested binaries, offsets and restore instructions together locally. [Waveshare's complete factory image](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Firmware-Flashing) clears settings. Label that operation separately from restoring [wheel defaults](../src/defaults/README.md). If a browser installer becomes useful, try [ESP Web Tools](https://esphome.github.io/esp-web-tools/) over HTTPS with a board-specific manifest. Verify the USB-C orientation on the unit.

### Uploads over LAN and USB

The [signed P4 simulator](../desktop/firmware/README.md#signed-firmware-updates) installs one app format with [embedded release details](firmware-updates.md#what-the-install-offer-shows) through loopback HTTPS, espp frames and a [virtual FAT drive](firmware-updates.md#usb-drive-mode). The physical adapter (`hardware/main/usb/device.cpp`) uses espp/usb_device for both vendor uploads and mass storage. Keep USB-to-UART for recovery. The [isolated probe](../tests/ota_probe/README.md) exercises the stock engine and USB message service with simulated flash. The [installer](../modules/firmware_update/README.md) handles release eligibility, exact byte counts and the activation decision.

1. Check the actual image target, size and version [before erasing the inactive slot](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/common/ota_update.c#L357-L410). Use [ESP-IDF signature verification](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/security/secure-boot-v2.html#signed-app-verification-without-hardware-secure-boot) before selecting it for boot. This option requires signing the initial USB installation too.
2. HiPhi [confirms after 45 seconds](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/common/ota_update.c#L603-L633) independently of the LAN. The project [has yet to verify rollback on hardware](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/docs/usage/OTA_UPDATES.md). For the puck, run a short [local self-test](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/ota.html) covering configuration load, display refresh and input processing. Keep deep sleep and equipment writes paused until confirmation. An unavailable network should never fail the self-test.
3. Keep the previous firmware's readable settings through a schema change. Stage migrations separately. After an update or rollback, observe the room before enabling controls, as in SCENE-12.

**Three board checks.** An interrupted upload should leave the running app selected. A reset before boot confirmation should bring back the previous working app. A healthy update should start with the router off. In each case verify a customized button and both private switch links survive. Check the output log for zero equipment commands during startup.

**One idea for everyday use.** HiPhi shares [connection details](https://github.com/muness/roon-knob/blob/4e2a6270136a0ab2969cc1ec0de67a206dad2e45/docs/connection-recovery.md#ownership) between the dial and web settings. Show the last successful read and next attempt per device from the same observations that enable each control. A missing outlet can explain a blocked shutdown while a healthy Denon still accepts volume.
