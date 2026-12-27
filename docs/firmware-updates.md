# Firmware uploads over the LAN and USB

**Recommendation.** Use one P4 update worker with `espp::Ota` as its flash writer. Accept one self-describing signed app through the temporary HTTPS administration page, a USB drive visible in Explorer or a local USB uploader. Ask for installation approval on the dial. Have the new firmware confirm its own boot after local checks. Keep the serial bootloader available even when the application cannot start.

**Try all three now.** Run `.\run.ps1 -Firmware -Ota` for the [signed board simulator](../desktop/firmware/README.md#signed-firmware-updates). The same [installer](../modules/firmware_update/README.md) accepts four signed simulator builds. A virtual PC supplies bytes through the emulated SD controller. The P4 itself runs the HTTPS loopback, espp frame parser, FAT drive, display, flash writes and boot checks. The PC and USB wiring are simulated. No real LAN listener or USB peripheral is started.

**Test first-boot recovery.** In the [signed simulator](../desktop/firmware/README.md#boot-history), choose **USB tool** and try a separate upload for each fault. A power cut halfway through writing leaves the original app selected. A power cut before confirmation exercises rollback. Losing touch on the first boot fails inside the Waveshare driver before the app reaches confirmation. [The test](../desktop/firmware/tests/updates/check_power.mjs) also damages app headers without modifying slot selection, then exercises fallback and [serial repair](../desktop/firmware/README.md#serial-recovery-rehearsal).

**Set up Wi-Fi.** Open [USB drive > Edit Wi-Fi](../desktop/firmware/README.md#usb-wi-fi-setup) to fill in `wifi_password_entry.json`. Save, eject and approve on the dial. The [settings module](../modules/wifi_settings/README.md#saved-settings) keeps the encrypted record and device key in private storage. The same USB drive accepts signed apps offline, even with no saved network.

**Rehearse the factory installation.** The [board release tool](../hardware/release/README.md) produces one signed app and a separate serial ZIP with the same bytes. The board profile starts without linked equipment or upload listeners. It shares the [release record and confirmation checks](../hardware/main/updates/signed_app.cpp) with the simulator. The ordinary [hardware build](../hardware/README.md#flash-layout) and [standalone experiment](../tests/ota_probe/README.md) remain unsigned.

## Where each part runs

- [The panel](../hardware/main/updates/panel.cpp) handles touch and knob input. [Session ownership](../hardware/main/updates/session.cpp) lasts from a local selection through the decision, including time between jobs. A worker runs one explicit operation at a time. [Only local approval](../hardware/main/updates/installation.cpp) requests installation.
- [Settings import](../hardware/main/settings/import.cpp) keeps its own drafts. The [drive reader](../hardware/main/usb/drive.cpp) chooses a review from the files on FAT. The [Webmin server](../hardware/main/webmin/server.cpp) waits for HTTPS handlers to stop before using a proposal or uploaded image.
- [Virtual clients](../tests/board/clients/), [peripherals](../tests/board/peripherals/), [equipment](../tests/board/equipment/) and [faults](../tests/board/faults/) link only into the OTA simulator. The browser fixture runs on the emulated chip to exercise the real loopback TLS connection. The [external Python client](../desktop/firmware/usb/README.md) runs on the PC.
- The factory build uses [espp/usb_device](../hardware/main/usb/device.cpp) for hardware. See [enabling USB](../hardware/release/README.md#physical-usb-configuration). Only the simulator provides a station, test credentials and HTTPS listener today.

## What it would feel like

| Situation | Proposed workflow |
| --- | --- |
| Updating from a PC on the trusted LAN | Open administration on the dial. Sign in, choose **Firmware**, and select the app file. Compare the current and proposed versions and build IDs on the PC and puck. Confirm on the dial. |
| Updating with Explorer alone | Choose [USB drive](#usb-drive-mode), copy the signed app, eject the drive and review the version details on the dial. |
| Updating with the offline USB tool | Plug in a data cable in the native USB orientation. Choose **Settings > Firmware > USB tool** and send the same file with the local uploader. Confirm on the dial. No admin server or wireless link is needed. |
| The new screen hangs before confirmation | A local watchdog or reset lets the bootloader return to the last working app. The failed candidate stays unconfirmed. |
| Neither app starts | Use the other cable orientation and the board's download mode with a saved recovery bundle. Normal uploads require a running app. |

An upload should never power the room on or off. Refuse to start during a scene, a guarded shutdown or an outstanding equipment write. Let the user finish that action and explicitly try again.

## Signed simulator results

The [board test](../desktop/firmware/tests/updates/check_ota.mjs) boots the signed P4 image through the ROM. It compares the device's [review](../modules/firmware_update/review.h) with the actual files, including the build IDs and whole-file SHA-256. It installs 1.1.0, downgrades to 1.0.0 and installs a distinct 1.0.0 rebuild. The `9999.9999.9999` sample exercises the longest version and the dial's Details page. A reset before confirmation restores the previous app. Saved display settings survive both installation and rollback.

- **LAN admin.** [Sign in](../desktop/firmware/README.md#temporary-lan-administration) with the preset test account. The loopback HTTPS client reads the comparison from HTTP 202. An interrupted transfer stops. Losing only the reply triggers a single authenticated GET. Losing the connection as well leaves the offer on the dial. The PC cannot approve either case.
- **USB tool.** Both parsers receive split frames. The first DATA frame ends at byte 288. A corrupted frame, an overstated length, an identical build and incompatible metadata stop the update. The tool can display a pending offer before the final acknowledgement. Unsigned and wrong-key files fail verification on approval.
- **USB drive.** The FAT volume holds a full 4 MiB file. After eject the P4 finds the file itself and checks the size and digest again during installation. Two binaries or changed bytes prevent activation. Disconnect after eject leaves the local review available. A successful install does not offer the same file again on restart.

Chrome exercised file selection and the three workflows in the offline HTML. Edge exercised the lost HTTPS reply, corrupt frame, second file and changed sector. These tests cover the [simulated endpoints](../desktop/firmware/README.md#signed-firmware-updates). The factory build has no upload listener or USB update interface yet.

The [separate PC uploader](../desktop/firmware/usb/README.md) ran against that same P4 receiver over a virtual cable. After a lost final reply, the PC reported an uncertain result and the board confirmed the proposed build. The [serial rehearsal](../desktop/firmware/README.md#serial-recovery-rehearsal) then demonstrated the other failure mode. With both app headers erased, only the bootloader ran. Restoring the four serial ranges preserved saved settings and the FAT volume.

## What the experiment established

I used ESP-IDF **6.1.0**, ESP-EMU **1.5.0**, [espp/ota 1.6.0](https://components.espressif.com/components/espp/ota), [espp/usb_device 1.6.0](https://components.espressif.com/components/espp/usb_device) and [esp_tinyusb 3.0.1](https://components.espressif.com/components/espressif/esp_tinyusb/versions/3.0.1/readme). The espp packages resolve to [the same tagged source](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota). ESP-IDF fetches them through a [test-only manifest](../tests/ota_probe/main/idf_component.yml).

The fixture copies its running test image (893,120 bytes in the recorded run) onto the other slot using the puck's [partition table](../hardware/partitions.csv). Both copies contain identical code. The test observes the actual running slot and bootloader state after each restart. This separates flash and rollback behavior from compatibility between two releases.

| Experiment | Observed result |
| --- | --- |
| Reset after writing 4,096 bytes, without cleaning up | Slot A still booted. |
| Offer an oversized image, then start two writers | Oversize rejected. A second start was refused in both directions. The USB service could not abort a transfer started directly on the writer. |
| Split header after byte 17, then deliver another 271 bytes | The app description became available at byte 288 for this SDK. |
| Signal a receive queue overflow during an active transfer | The service's overflow handler aborted its own session. A new start succeeded. |
| Finish with only the first 4 KiB | IDF rejected the truncated app. The selected slot stayed unchanged. |
| Finish a valid image and reset twice without confirming | Slot B started pending. The following reset returned to A. |
| Feed split USB protocol frames, then confirm locally | The service accepted the image. Slot B remained active across reset. |
| Send a complete app while declaring 16 extra bytes | **The writer accepted it and changed the boot slot.** Require exact length before calling `finish()`. A valid application and a complete transport request are separate checks. |
| Bind the HTTPS listener to `lo0` and send a binary body through the chip's own TCP stack | The fixture refused requests with a missing test marker or a wrong length. The complete transfer returned 200, booted pending and stayed selected after confirmation. |

**Limits.** The HTTPS client and server ran on the same virtual chip with public SDK example certificates. The test marker only exercises the rejection path. USB vendor support compiled and linked. Frames passed through the real service in memory. Physical enumeration, cable loss, Windows drivers, LAN access control, signing, NVS migration, power interruption on real flash and memory use alongside LVGL still need tests.

## Which parts to reuse

| Layer | Use | Reason |
| --- | --- | --- |
| [`espp::Ota`](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/ota.hpp) | Yes, privately inside the P4 writer | Handles one active transfer, bounded writes for a declared size, progress, cleanup, ESP-IDF validation and rollback calls. |
| [`espp::OtaService`](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/ota_service.hpp#L249-L367) | Reference and protocol tests | It starts erasing on `BEGIN`, can restart after `FINISH`, and accepts host decisions to confirm or reject a boot. Its hooks do not cover all the checks our upload paths need. |
| [USB framing](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/detail/ota_stream_protocol.hpp) and [host client](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/python/espp_ota/client.py) | Reuse the frame codec and compare behavior with the client | Keeps framing, checksums and split reads out of our code. A frame checksum only checks transfer integrity. |
| [Example web server](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/example/main/ota_example.cpp#L242-L281) | Study its binary streaming loop | It uses HTTP, an optional bearer token, an unbounded loop on receive timeouts and a restart after success. Our admin page already has a narrower trust and lifetime requirement. |
| [USB vendor function](https://github.com/esp-cpp/espp/blob/v1.6.0/components/usb_device/include/usb_device.hpp#L123-L151) | Board build, pending hardware test | Supplies WebUSB and Microsoft OS descriptors. Select either this interface or drive mode on the dial. Leave console traffic on the serial path. |

The OTA component alone resolved seven espp packages including its logging, dispatcher and framing dependencies. The USB option added `espp/usb_device`, `espp/xinput` and Espressif's TinyUSB component. This dependency on XInput does not require exposing a gamepad. The test used IDF's default GNU C++26 mode with exceptions disabled. Keep these headers private to the P4 adapter. The shared application can keep C++17.

**When to use native ESP-IDF instead.** [`finish()`](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/ota.hpp#L244-L276) calls `esp_ota_end` and `esp_ota_set_boot_partition` together. If we need to fully validate a file, keep it staged across reboots, and ask for approval later, use those two IDF calls separately. Avoid a fork of espp. For a single sitting with confirmation before activation, the wrapper fits.

## What the install offer shows

The dial should answer three questions at a glance. Is this firmware for my puck? What am I running? What would change? This example uses fictional release values.

```text
           Review update
     Media puck | Waveshare 1.75
       USB drive | Stable

 Current   1.3.2   8c64a92b51da
 New       1.4.0   17e2c68d309b
          2026-12-18 UTC

  Fixes volume after waking
  Signature check pending
  Details      Cancel
        Verify & install
```

The [P4 view](../hardware/main/updates/update_view.cpp) shows the board, versions and proposed build time on the first screen. Turn clockwise or tap **Details** for the profile, layout, settings compatibility, SDK version, byte count and file SHA-256. Turn back to review. The virtual admin page and uploader display the same device comparison. The USB review frame is a puck extension. Show the running version and build ID in Settings and the boot log so the user can confirm the result after a restart or rollback.

**One self-describing file.** Ship the same signed application `.bin` on every path. Embed the metadata at build time before signing. Renaming a file or copying it without a companion JSON file must leave the offer unchanged.

| Source | Proposed contents and use |
| --- | --- |
| [ESP-IDF app description](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/app_image_format.html) | Set `project_name` and an explicit release `version` (`PROJECT_VER`). Use the first 12 hex digits of `app_elf_sha256` for the displayed build ID. Read the installed descriptor with `esp_app_get_description()`. |
| [Custom descriptor](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/app_image_format.html#adding-a-custom-structure-to-an-application) | Add a small fixed record in `.rodata_custom_desc` immediately after the IDF descriptor. Include a magic value, record version and length, board ID, production or demo profile, release channel, layout ID, supported settings schema range, UTC build time and an optional one-line change summary. |
| Update worker | Supply the transport name, actual byte count, whole-file SHA-256 and verification state. Compare the file digest against the exact file approved. The ELF hash identifies the build. The file hash covers the delivered bytes including signing data. |

The five unsigned builds from the original survey all reported `media_puck` version `1`. I matched their embedded hashes to the corresponding ELF files. The standard build showed `dfd32ec46a48` and the Denon build showed `16057d48eeea`. A version alone cannot distinguish these builds.

**One reader and one decision.** Keep the descriptor reader independent of USB, HTTP and LVGL. Use one bounded format across the build tool, simulator and P4. Check the final signed file in the build so a missing linker section fails packaging. Buffer through the custom record even when the first chunk ends at byte 288. Check record bounds and supported versions, render only bounded plain text and map known IDs to local labels. Reject missing or malformed identity, a demo, a wrong board or an incompatible layout or settings schema with a specific reason. A missing change summary is fine. Compare the full build hashes to identify an already installed build. Short IDs are for display only. Flag an older version as a downgrade and a changed build at the same version as a rebuild. Show both IDs and require deliberate confirmation for either case. Compare version components numerically.

**Trust and timing.** The preview is provisional. With `espp::Ota` 1.6.0, **Verify & install** authorizes the final signature check and boot selection together. If verification fails, show the reason and leave the running slot selected. Only report success after the new boot passes its local checks. If the offer itself must carry a verified badge, separate [validation from boot selection](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/system/ota.html) using `esp_ota_end()` before the offer and `esp_ota_set_boot_partition()` after approval, with signed-app verification enabled. Keep that choice private to the writer.

## One worker for all upload paths

```text
Temporary HTTPS upload --+
USB tool ----------------+-> One update session -> espp::Ota -> inactive P4 slot
USB drive file ----------+                                      |
                                                                v
                                         ESP-IDF bootloader + local health check

USB-to-UART recovery ------> ROM download mode, independent of the app
```

**1. Decide who can install.** The dial arms one transport while idle. A single worker serializes writes, progress and cancellation. A session owns the writer from reservation through activation or abort. A second client gets Busy. Only the owner can submit bytes. The owner or the user at the dial can cancel. Block another transfer between successful `finish()` and reboot. Handle an expired session or lost cable with a bounded idle timeout and a fresh start from byte zero.

**2. Check the file before erasing.** Accept only a known-length application image that fits the inactive 4 MiB slot. Buffer the image header, first segment header, app descriptor and release record. Check image type, chip and revision, release identity and supported flash layout. The [engine erases in `begin`](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/ota.hpp#L119-L157) and reads the descriptor later. An unsuccessful upload can therefore cost the *older* fallback image even as the current app keeps running.

Sign only eligible releases with a distinct product identity and version. Exclude the RAM fixture, every demo, merged flash dumps, bootloader, partition table and radio firmware. The optional `reject_same_version` comparison cannot enforce those rules.

**3. Transfer and confirm.** Stream bounded chunks with progress and an end-to-end deadline. The engine [calls the progress callback under its mutex](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/ota.hpp#L69-L85), so publish a counter and let LVGL render it. Check the exact byte count. For streaming uploads, show the [install offer](#what-the-install-offer-shows) once the final byte is staged. Drive mode can offer the local file before writing and recheck its digest as it streams. Bind approval to this session and these bytes. Cancel or timeout aborts any active write. Call `finish()` only after the checks and approval. Report restart pending once IDF verifies the signed app and selects it. Allow the reply to leave before reboot. If that reply is lost, check the running build before offering another upload.

**4. Boot locally.** Use [ESP-IDF rollback](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/system/ota.html). During the pending boot, inhibit sleep and AV writes. Check that settings load, LVGL completes a frame and the input loop advances. Use `is_pending_verify()` to identify this trial. Call `mark_app_valid()` promptly on success and check the result. Reject a failed boot or let the watchdog reset a hang. Missing Wi-Fi, the PC, Home Assistant, TV or receiver must never cause rollback. Keep the previous settings readable until the new version is proven. Flash rollback leaves the shared NVS partition in place. Observe the room again before allowing equipment commands.

**Signing decision.** Both signed profiles use [signed application verification without hardware Secure Boot](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/security/secure-boot-v2.html#signed-app-verification-without-hardware-secure-boot). This requires a signed initial USB app as the trust anchor. It protects subsequent application updates while leaving physical serial recovery a separate trust boundary. Keep signing keys off the puck and out of the repo. The [release check](../hardware/release/tests/check_release.py) uses disposable keys. It makes no eFuse changes.

## LAN administration

**Working offline.** The [HTTPS server](../modules/local_admin/portal.cpp) opens on `lo0` for up to an hour. The [test network](../tests/board/peripherals/network.cpp) supplies a simulated Wi-Fi station and peer only after the socket passes a loopback check. The allowed subnet follows the station's /27 lease. Changing the network closes access. Test certificates, client presets and clock controls stay in the simulator.

Before sign-in, [compare the certificate](../desktop/firmware/README.md#compare-the-server-certificate) on the dial with the one the virtual PC received over TLS. This fingerprint identifies the HTTPS certificate. The firmware review separately shows the digest of the uploaded image.

The [webmin page](../modules/local_admin/README.md#display-theme) at `/` uses the dial's font, colors and sizes. The server supplies the time remaining and a local stylesheet. The virtual PC renders its test controls with the same stylesheet. The LAN test checks the page, styles, editor scripts and unauthenticated access in its own session. A typed sign-in sends one login request.

The [virtual PC](../tests/board/clients/browser.cpp) sends the typed test password or the preset through `POST /api/session`. The [webmin policy](../modules/local_admin/README.md#login-and-lifetime) uses one cooldown across clients. Failed attempts require waits of 1, 2, 4, 8, then 10 seconds. Early attempts get HTTP 429 before password verification. The [private configuration](../modules/local_admin/README.md#private-settings) uses a separate full-cost password hash.

One sign-in allows a [display change](../modules/local_admin/README.md#display-editor), a [button layout change](../modules/local_admin/README.md#page-buttons), a [scene edit](../modules/local_admin/README.md#scenes), a [room edit](../modules/local_admin/README.md#room) or a firmware upload. `POST /api/firmware` requires both `X-Puck-Session` and `X-Puck-Upload`. The client can still use the session for `GET /api/firmware` if it missed the comparison. Repeating the grant receives HTTP 403. In the simulator the session credentials stay inside the P4. A browser keeps them in page memory. The listener closes after the transfer and any immediate status check, before the dial asks for confirmation.

The [access checks](../desktop/firmware/tests/updates/check_lan.mjs) compare the inactive partition before and after refused writes. Serial records available internal heap and the largest free block at staging. This snapshot includes both ends of the connection in one emulator. Measure again on a board with a separate PC.

**Physical integration.** Extend [ADMIN-02 and ADMIN-03](backlog.md#optional-work) on the puck. Use the existing plan for an authenticated, temporary [HTTPS server](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/protocols/esp_https_server.html). A browser uploads a file directly. There is no need for a bridge, GitHub account, public URL, Home Assistant integration or Internet connection.

- **Open deliberately.** Keep the listener off on boot. A physical action opens the planned one-hour window with a visible countdown and immediate stop. Use a per-device HTTPS certificate. A self-signed certificate can be verified against a fingerprint on the dial. Close on interface change, logout, expiry or reboot.
- **Enforce the LAN boundary.** Bind [`httpd_config_t.if_name`](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/protocols/esp_http_server.html) to the selected station interface. Its default covers every interface. Check the configured Wi-Fi name and restrict the peer to the [station subnet](../modules/local_admin/README.md#network-boundary). An interface can carry routed traffic. Check IPv4, IPv6 and mapped addresses, denying unconfigured families. Keep guest networks and WAN access blocked at the router.
- **Reuse login.** Require a valid admin session, same-origin checks and [CSRF protection](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html) on writes. Require a fresh, one-use grant for firmware. A filename or the presence of a LAN address grants no authority.
- **Keep the API small.** Propose `POST /api/firmware` with a raw `application/octet-stream` body and explicit length. Return a pending result when ready for local review. Show progress, validation errors and both sides of the install offer through `GET /api/firmware`. Let the browser poll for status once the upload returns. The PC can finish sending before the puck finishes writing or booting. No remote confirm-boot endpoint.

## USB without Wi-Fi

[Waveshare's USB-C connection](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) routes one plug orientation to the P4 high-speed USB port and the other to the CH343P serial bridge. Flipping the plug can restart the board. Connect before arming and leave the plug in place until boot is confirmed.

For file copying, see [USB drive mode](#usb-drive-mode). The USB tool and recovery path remain available separately.

1. **USB tool.** The [local uploader](../desktop/firmware/usb/upload.py) uses the [espp Python client](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota/python) supplied by the IDF build. It observes the puck's pending comparison while the client waits for FINISH. On hardware, bind the high-speed vendor interface, verify Windows driver selection, check the device serial number and try the upload with the router off.
2. **Protocol boundary.** The [P4 adapter](../modules/firmware_update/README.md#usb-receiver) uses module 0 and the pinned espp parser. Allow one outstanding request and up to 4,096 payload bytes. The worker buffers the identity before erasing. Its module 1 review reply leaves FINISH pending until local approval and validation. The uploader waits up to 150 seconds. Boot confirmation remains local. The stock CLI has a different [rollback policy](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/python/espp_ota/cli.py#L170-L216).
3. **Recovery USB.** Keep a tested board-specific serial bundle with separate files and offsets. Follow the [Waveshare download procedure](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Firmware-Flashing) if the application no longer responds. Make any full erase an explicit separate operation. Verify the saved wheel and private assignments after an ordinary update.

## USB drive mode

One FAT volume holds the [live settings and templates](../desktop/firmware/README.md#usb-wheel-settings), [Wi-Fi entry](../modules/wifi_settings/README.md#drive-ownership), [Home Assistant enrollment](../modules/ha_enrollment/README.md) and firmware. Before handoff, refresh the wheel files including `pages/` and [`pages/setup/`](../src/defaults/README.md#maintenance-buttons), the public Home Assistant file and their read-only templates. Restore both one-use credential forms.

The [drive reader](../hardware/main/usb/drive.cpp) clears the read-only attribute on the Wi-Fi and Home Assistant entry files before reuse, including after an interrupted copy. The [settings reader](../hardware/main/usb/wheel_drive.cpp) keeps the Home Assistant document separate while checking the setup pages. On the next connection, the puck makes copied live files writable and rebuilds missing or altered reference files from their templates.

After clean eject, reset both credential files and check for Wi-Fi, Home Assistant or wheel changes. Setup button geometry and dial pages share one wheel review using the existing buttons. Wi-Fi and Home Assistant each require a separate edit. A change, invalid edit or comment-only wheel edit ends this session before firmware review. A firmware update needs a separate handoff.

The physical board should appear as a removable drive in Explorer. This uses USB Mass Storage Class (MSC) in device mode. For firmware updates the PC needs a data cable and the app file. It can be offline with no uploader installed.

1. Connect in the native USB orientation. Open setup with **PWR** on the configured board. Choose **USB drive** to expose only the dedicated `PUCKUPDATE` volume. Drive mode stays off at boot.
2. Copy one signed application `.bin` to the drive root. Eject it in Windows while leaving the cable connected. The puck waits for a clean eject and exclusive local ownership. A last write, idle period, disconnect or reboot never authorizes installation.
3. Stop USB sharing before reading. Ignore unrelated files and hidden OS metadata. Return to the menu if there is no change. For multiple candidate binaries, ask the user to leave just one. Never choose by filename, version or timestamp. Check size, target and the embedded release details. Hash the whole file while it is local and show the [install offer](#what-the-install-offer-shows) **before erasing either app slot**.
4. On approval, keep the drive private and stream that file to the shared worker. Match the received count and digest to the preview before `finish()`. Abort on any change. Cancellation before writing preserves both slots. A failed transfer leaves the running app selected. A later session needs a fresh review, even if an old file remains.

**Storage choice.** [Waveshare's factory firmware](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Instructions-For-Use) shares the internal microSD card as a drive. Sharing the card exposes its whole volume, including unrelated files. The simulator reserves a separate wear-levelled FAT data partition in the [board's 32 MB flash](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X). The [partition table](../hardware/partitions.csv) now allocates 8 MiB at `0x820000` after the existing slots. Keep NVS, boot data, application slots and the personal card inaccessible over MSC. The [drive mount](../hardware/main/usb/volume.cpp) checks the label, type, address and size before access. It enables formatting only when opening the drive for the host and every byte in that partition is erased.

If the dial shows **Drive unavailable**, check the [partition layout](../hardware/partitions.csv) before attempting a repair. An app-only update cannot add a missing partition. A nonblank drive that fails to mount stays private. The driver releases the wear-levelling handle even when FatFs fails before the filesystem is registered.

The [ESP-EMU drive check](../desktop/firmware/tests/updates/check_drive.mjs) runs with `.\desktop\firmware\build.ps1 -Ota -Check`. It boots the P4 with blank, partly erased, missing and damaged media, then checks a full drive, disconnect during copy and a retry through review and cancellation. Each case compares flash outside the USB volume, including both app slots. To include installed artwork, run the script directly and pass the [handset pack](full-remotes.md#esp-emu-measurements) after the emulator directory and merged image. The [simulator](../desktop/firmware/README.md#signed-firmware-updates) also offers **USB drive full** in the test conditions.

**Handset files.** The [factory handset compiler](../hardware/main/usb/compile_handsets.py) checks each original SVG against its profile and compresses them together. The six pairs use 43,652 bytes of app data before tables and code. The [drive publisher](../hardware/main/usb/handsets.cpp) expands one pair at a time. All 24 [handset files](full-remotes.md#handsets-on-the-p4-usb-drive) and their directories occupy 388 KiB at 4 KiB per cluster. Before creating a new folder it checks for the space needed by both copies plus a 4 MiB update. It reads back the staged files before renaming the folder. If space is tight or a name is occupied, the drive still opens for recovery. Make room and reconnect.

The [drive test](../desktop/firmware/tests/updates/check_drive.mjs) cut power during the first Denon folder write. Reopening produced all six complete folders. A file named `remotes` in place of the directory left the drive usable. In a separate ESP-EMU check, an unrelated file left 4 MiB plus 440 KiB free before setup. The puck published the wheel, both credential forms and two complete handset folders. The virtual PC then copied a full 4 MiB file without disturbing either app or the installed handset pack.

**USB space for remotes (REMOTE-02 and FW-05).** From the repository root with ESP-IDF 6.1 active and an existing [board build](../hardware/release/README.md), run `python -B -m unittest hardware.release.tests.test_drive_budget`. The [test](../hardware/release/tests/test_drive_budget.py) builds a FAT12 image in memory. It uses the board's 4 KiB sectors, two FATs, a 512-entry root and wear levelling. On the 8 MiB partition, 2,021 data clusters remain after formatting.

Both cases reserve 8 KiB apiece for the 72 public settings files and templates, both one-use forms at their individual limits, the six factory handset templates and one separate replacement pair. The update is a 4 MiB test pattern checked through its FAT chain.

| Editable handset pairs on the drive | Free after the update |
| --- | ---: |
| Six stock pairs at their shipped sizes and one private pair | 2,616 KiB |
| Six expanded stock pairs and four private pairs | 1,056 KiB |

Each expanded, private or staged pair uses a 64 KiB profile and 128 KiB image. These are test sizes. Comments can enlarge a source JSONC file beyond the compact layout limit. The generator also accepted an exact fit and refused a copy one cluster short. The [handset installer](full-remotes.md#storage-and-rendering) builds its candidate in RAM and checks the compressed size against the inactive 128 KiB bank. It uses no extra staging files on the update drive. Verify power loss, Explorer copy and eject on hardware.

**USB ownership.** The [board adapter](../hardware/main/usb/device.cpp) gives `espp/usb_device` one flash-backed medium with formatting disabled. Its callbacks report ownership changes. The worker requires a handoff to the host and a return to the application. It checks for a disconnect and releases the USB device before opening the files. An unplug may also return ownership, so the driver checks the detach signal as well. Actual event ordering on Windows still needs verification. The [mount helper](../hardware/main/usb/volume.cpp) permits formatting only after checking the partition location, size and every byte for erased flash.

**If using a separate thumb drive.** That reverses USB roles. The puck would act as host. First verify that this board revision supports the host role and can supply the stick with power while the puck runs independently. [Espressif's MSC host OTA example](https://components.espressif.com/components/espressif/esp_msc_ota/examples/usb_msc_ota) illustrates this other arrangement. If practical, use [Espressif's host storage driver](https://components.espressif.com/components/espressif/usb_host_msc) to read the file and pass it through the same reader and approval flow. Insertion alone must never start an update.

## Order of work

The simulator covers storage, release identity, local consent and A/B boots. The [release rehearsal](../hardware/release/README.md) covers signing and the serial package. Verify the board revision, recovery path and long-term key backup before the first installation. Test each USB mode with the router off, measure memory during transfers and provision the physical LAN listener independently. The [firmware backlog](backlog.md#firmware-updates) lists the acceptance checks.
