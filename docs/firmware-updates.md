# Firmware uploads over the LAN and USB

The [Rust update worker](../rust/app/update/src/stream.rs) owns each transfer. The [board adapter](../rust/app/product/src/device/update/esp.rs) uses ESP-IDF for writing, verifying and selecting the image. Accept one self-describing signed app through a temporary grant in [live Webmin](#lan-administration), a USB drive visible in Explorer or a local USB uploader. Ask for installation approval on the dial. Have the new firmware confirm its own boot after local checks. Keep the serial bootloader available even when the application cannot start.

**Try all three now.** Run `.\run.ps1 -Firmware -Ota` for the [signed board simulator](../desktop/firmware/README.md#signed-firmware-updates). The same [installer](../modules/firmware_update/README.md) accepts four signed simulator builds. A virtual PC supplies bytes through the emulated SD controller. The P4 itself runs the HTTPS loopback, Rust parser for espp frames, FAT drive, display, flash writes and boot checks. The PC and USB wiring are simulated. No real LAN listener or USB peripheral is started.

**Test first-boot recovery.** In the [signed simulator](../desktop/firmware/README.md#boot-history), choose **USB tool** and try a separate upload for each fault. A power cut halfway through writing leaves the original app selected. A power cut before confirmation exercises rollback. Losing touch on the first boot fails inside the Waveshare driver before the app reaches confirmation. [The test](../desktop/firmware/tests/updates/check_power.mjs) also damages app headers without modifying slot selection, then exercises fallback and [serial repair](../desktop/firmware/README.md#serial-recovery-rehearsal).

**Set up Wi-Fi.** Use [a phone on the board](live-room.md#first-wi-fi-connection). In the USB rehearsal, open [USB drive > Edit Wi-Fi](../desktop/firmware/README.md#usb-wi-fi-setup) to fill in `wifi_password_entry.json`. Save, eject and approve on the dial. The [settings module](../modules/wifi_settings/README.md#saved-settings) keeps the encrypted record and device key in private storage. The same USB drive accepts signed apps offline, even with no saved network.

**Rehearse the factory installation.** The [board release tool](../hardware/release/README.md) produces one signed app and a separate serial ZIP with the same bytes. The board profile starts without linked equipment or an upload grant. It shares the [release record and confirmation checks](../rust/app/update/src/lib.rs) with the simulator. The ordinary [hardware build](../hardware/README.md#flash-layout) and [standalone experiment](../tests/ota_probe/README.md) remain unsigned.

## Where each part runs

- [The panel](../rust/app/product/src/device/maintenance/view.rs) handles touch and knob input. [Session ownership](../rust/app/update/src/stream.rs) lasts from a local selection through the decision, including time between jobs. A worker runs one explicit operation at a time. [Only local approval](../rust/app/product/src/device/maintenance/worker.rs) requests installation.
- [Settings import](../rust/app/profiles/src/wifi.rs) keeps its own drafts. The [drive reader](../rust/app/storage/src/drive/mod.rs) chooses a review from the files on FAT. The [trial Webmin server](../rust/app/product/src/trial/portal/server.rs) waits for HTTPS handlers to stop before using a proposal or uploaded image.
- [Virtual clients](../rust/app/product/src/trial/), test equipment and faults link only into the OTA simulator. The browser fixture runs on the emulated chip to exercise the loopback TLS connection. The [external Python client](../desktop/firmware/usb/README.md) runs on the PC.
- The factory build uses [TinyUSB](../rust/bridge/usb.c) and the [Rust link owner](../rust/app/product/src/device/usb/link.rs). See [enabling USB](../hardware/release/README.md#physical-usb-configuration). The loopback HTTPS upload trial is separate from the live Webmin controls.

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

The [board test](../desktop/firmware/tests/updates/check_ota.mjs) boots the signed P4 image through the ROM. It compares the device's [review](../rust/app/update/src/lib.rs) with the actual files, including the build IDs and whole-file SHA-256. It installs 1.1.0, downgrades to 1.0.0 and installs a distinct 1.0.0 rebuild. The `9999.9999.9999` sample exercises the longest version and the dial's Details page. A reset before confirmation restores the previous app. Saved display settings survive both installation and rollback.

- **LAN admin.** [Sign in](../desktop/firmware/README.md#temporary-lan-administration) with the preset test account. The loopback HTTPS client reads the comparison from HTTP 202. An interrupted transfer stops. Losing only the reply triggers a single authenticated GET. Losing the connection as well leaves the offer on the dial. The PC cannot approve either case.
- **USB tool.** Both parsers receive split frames. The first DATA frame ends at byte 288. A corrupted frame, an overstated length, an identical build and incompatible metadata stop the update. The tool can display a pending offer before the final acknowledgement. Unsigned and wrong-key files fail verification on approval.
- **USB drive.** The FAT volume holds a full 6 MiB file. After eject the P4 finds the file itself and checks the size and digest again during installation. Two binaries or changed bytes prevent activation. Disconnect after eject leaves the local review available. A successful install does not offer the same file again on restart.

Chrome exercised file selection and the three workflows in the offline HTML. Edge exercised the lost HTTPS reply, corrupt frame, second file and changed sector. These tests cover the [simulated endpoints](../desktop/firmware/README.md#signed-firmware-updates). The factory build has no upload listener or USB update interface yet.

The [separate PC uploader](../desktop/firmware/usb/README.md) ran against that same P4 receiver over a virtual cable. After a lost final reply, the PC reported an uncertain result and the board confirmed the proposed build. The [serial rehearsal](../desktop/firmware/README.md#serial-recovery-rehearsal) then demonstrated the other failure mode. With both app headers erased, only the bootloader ran. Restoring the four serial ranges preserved saved settings and the FAT volume.

## What the experiment established

The original C++ experiment used ESP-IDF **6.1.0**, ESP-EMU **1.5.0**, [espp/ota 1.6.0](https://components.espressif.com/components/espp/ota), [espp/usb_device 1.6.0](https://components.espressif.com/components/espp/usb_device) and [esp_tinyusb 3.0.1](https://components.espressif.com/components/espressif/esp_tinyusb/versions/3.0.1/readme). The espp packages resolve to [the same tagged source](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota). The current [board manifest](../hardware/main/usb/puck_usb/idf_component.yml) selects Espressif's TinyUSB integration. The espp Python client remains an optional host tool.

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
| [Update writer](../rust/app/update/src/stream.rs) | Rust with an ESP-IDF target | The portable writer owns the transfer, approval and progress. Only the target can erase, verify or select a slot. |
| [`espp::OtaService`](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/include/ota_service.hpp#L249-L367) | Reference and protocol tests | It starts erasing on `BEGIN`, can restart after `FINISH`, and accepts host decisions to confirm or reject a boot. Its hooks do not cover all the checks our upload paths need. |
| [USB framing](../rust/app/update/src/wire.rs) and [host client](../desktop/firmware/usb/upload.py) | Rust parser on the puck with an independent Python peer | Test the same split frames and checksums across implementations. A frame checksum only checks transfer integrity. |
| [Example web server](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/example/main/ota_example.cpp#L242-L281) | Study its binary streaming loop | It uses HTTP, an optional bearer token, an unbounded loop on receive timeouts and a restart after success. Our admin page already has a narrower trust and lifetime requirement. |
| [USB vendor function](../rust/bridge/usb.c) | TinyUSB on the board, pending hardware test | Supplies the endpoint and descriptors. Select either this interface or drive mode on the dial. Leave console traffic on the serial path. |

The C++ experiment resolved seven espp packages for OTA and added USB, XInput and TinyUSB for the cable. The Rust build uses the [SDK declarations](../rust/app/product/src/device/update/sdk.rs) and [release metadata](../rust/bridge/ota.c) directly. The [integration guide](../modules/firmware_update/README.md) describes the current interfaces.

The [target](../rust/app/product/src/device/update/esp.rs) calls `esp_ota_end` and `esp_ota_set_boot_partition` separately. It consumes the active handle once and only selects a partition after successful validation.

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

The [P4 view](../rust/app/product/src/device/maintenance/view.rs) shows the board, versions and proposed build time on the first screen. Turn clockwise or tap **Details** for the profile, layout, settings compatibility, SDK version, byte count and file SHA-256. Turn back to review. The virtual admin page and uploader display the same device comparison. The USB review frame is a puck extension. Show the running version and build ID in Settings and the boot log so the user can confirm the result after a restart or rollback.

**One self-describing file.** Ship the same signed application `.bin` on every path. Embed the metadata at build time before signing. Renaming a file or copying it without a companion JSON file must leave the offer unchanged.

| Source | Proposed contents and use |
| --- | --- |
| [ESP-IDF app description](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/app_image_format.html) | Set `project_name` and an explicit release `version` (`PROJECT_VER`). Use the first 12 hex digits of `app_elf_sha256` for the displayed build ID. Read the installed descriptor with `esp_app_get_description()`. |
| [Custom descriptor](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/app_image_format.html#adding-a-custom-structure-to-an-application) | Add a small fixed record in `.rodata_custom_desc` immediately after the IDF descriptor. Include a magic value, record version and length, board ID, production or demo profile, release channel, layout ID, supported settings schema range, UTC build time and an optional one-line change summary. |
| Update worker | Supply the transport name, actual byte count, whole-file SHA-256 and verification state. Compare the file digest against the exact file approved. The ELF hash identifies the build. The file hash covers the delivered bytes including signing data. |

The five unsigned builds from the original survey all reported `media_puck` version `1`. I matched their embedded hashes to the corresponding ELF files. The standard build showed `dfd32ec46a48` and the Denon build showed `16057d48eeea`. A version alone cannot distinguish these builds.

**One reader and one decision.** Keep the descriptor reader independent of USB, HTTP and LVGL. Use one bounded format across the build tool, simulator and P4. Check the final signed file in the build so a missing linker section fails packaging. Buffer through the custom record even when the first chunk ends at byte 288. Check record bounds and supported versions, render only bounded plain text and map known IDs to local labels. Reject missing or malformed identity, a demo, a wrong board or an incompatible layout or settings schema with a specific reason. A missing change summary is fine. Compare the full build hashes to identify an already installed build. Short IDs are for display only. Flag an older version as a downgrade and a changed build at the same version as a rebuild. Show both IDs and require deliberate confirmation for either case. Compare version components numerically.

The preview is provisional. **Verify & install** authorizes the final signature check and boot selection. If verification fails, show the reason and leave the running slot selected. Only report success after the new boot passes its local checks.

## One worker for all upload paths

```text
Temporary HTTPS upload --+
USB tool ----------------+-> One update session -> ESP-IDF ---> inactive P4 slot
USB drive file ----------+                                      |
                                                                v
                                         ESP-IDF bootloader + local health check

USB-to-UART recovery ------> ROM download mode, independent of the app
```

**1. Decide who can install.** The dial arms one transport while idle. A single worker serializes writes, progress and cancellation. A session owns the writer from reservation through activation or abort. A second client gets Busy. Only the owner can submit bytes. The owner or the user at the dial can cancel. Block another transfer between successful `finish()` and reboot. Handle an expired session or lost cable with a bounded idle timeout and a fresh start from byte zero.

**2. Check the file before erasing.** Accept only a known-length application image that fits the inactive 6 MiB slot. Buffer the image header, first segment header, app descriptor and release record. Check image type, chip and revision, release identity and supported flash layout. Only then does the target open a write to the inactive partition. An unsuccessful upload can therefore cost the *older* fallback image even as the current app keeps running.

Sign only eligible releases with a distinct product identity and version. Exclude the RAM fixture, every demo, merged flash dumps, bootloader, partition table and radio firmware. The optional `reject_same_version` comparison cannot enforce those rules.

**3. Transfer and confirm.** Stream bounded chunks with progress and an end-to-end deadline. The maintenance worker publishes progress for LVGL. Check the exact byte count. For streaming uploads, show the [install offer](#what-the-install-offer-shows) once the final byte is staged. Drive mode can offer the local file before writing and recheck its digest as it streams. Bind approval to this session and these bytes. Cancel or timeout aborts any active write. Call `Writer::install` only after the checks and approval. Report restart pending once IDF verifies the signed app and selects it. Allow the reply to leave before reboot. If that reply is lost, check the running build before offering another upload.

**4. Boot locally.** Use [ESP-IDF rollback](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/system/ota.html). During the pending boot, inhibit sleep and AV writes. Check that settings load, LVGL completes a frame and the input loop advances. Use `is_pending_verify()` to identify this trial. Call `mark_app_valid()` promptly on success and check the result. Reject a failed boot or let the watchdog reset a hang. Missing Wi-Fi, the PC, Home Assistant, TV or receiver must never cause rollback. Keep the previous settings readable until the new version is proven. Flash rollback leaves the shared NVS partition in place. Observe the room again before allowing equipment commands.

**Signing decision.** Signed profiles use [signed application verification without hardware Secure Boot](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/security/secure-boot-v2.html#signed-app-verification-without-hardware-secure-boot). This requires a signed initial USB app as the trust anchor. It protects subsequent application updates while leaving physical serial recovery a separate trust boundary. Keep signing keys off the puck and out of the repo. The [release check](../hardware/release/tests/check_release.py) uses disposable keys. It makes no eFuse changes.

## LAN administration

### Live Webmin

Use [Puck settings on the phone](live-room.md#firmware-updates). A signed
board uses the [existing HTTPS listener](../rust/app/product/src/admin/web.rs)
on the approved station. It reuses the device certificate, login, setup
window, subnet and same-origin checks. The [board adapter](../rust/bridge/web.c)
selects the station interface. The temporary access point for Wi-Fi setup
serves only the private network form. Neither the access point nor an
ordinary unsigned emulator accepts an update.

The [room](../rust/app/product/src/board/firmware.rs) requires an idle
controller, closed USB menu, valid settings and an unlocked browser.
The dial asks for local permission before any flash write. One grant
covers a single file. A second local decision binds the exact completed
file to installation. Closing setup, losing the lease or signing out
retires uncommitted work. Each permission, transfer and review gets at
most two minutes within the same five-minute setup window.
A completed local Install press survives a browser disconnect.

Webmin computes the selected file's SHA-256 in the HTTPS page before
requesting permission. The puck checks the completed bytes against that
length and digest before offering Install. If the phone receives a review,
it checks both values against the same file. If the file changed, select it
again and start a fresh request. File matching cannot establish who signed
the application.

The phone sends [bounded requests](../modules/local_admin/README.md#live-firmware-requests).
No endpoint lets the phone approve an install or confirm a first boot.
The writer erases only after reading a compatible prefix, including the
board's NVS profile. The comparison carries unverified metadata until the
normal ESP-IDF signature check runs. Only a verified image can become the
next boot slot. Local startup checks are independent of network availability.

### Signed live test

Run `node modules/local_admin/tests/check_firmware.mjs` for a quick
[phone rehearsal](../modules/local_admin/tests/firmware.mjs) with simulated
replies. The P4 `--case view` test repeats it with the scripts served over
HTTPS. Both cover a lost final reply when someone taps Install on the puck
before the phone can read status. Only the original request can advance.
The phone hides the upload controls and shows the verification result.
If the puck announces a restart, sign in again after it boots and check
the installed version.

With the [P4 build environment](../hardware/README.md) active and the
emulator's JavaScript dependencies installed, run from the repository root.

```powershell
python -m desktop.firmware.build_ota --live
python -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-live-update/board-merged.bin --updates
```

The builder uses two disposable signing keys and writes a separate
`live-trial` profile. The [test](../tests/standalone/check_firmware.mjs)
connects through the emulated network. It exercises the Webmin cookie,
access checks, missing or invalid file digests, a changed byte during transfer,
incomplete and out-of-order blocks, local review, rejection of a different
signer, restart and boot confirmation. A second transfer attempts a
downgrade. The test interrupts that boot before confirmation, then
checks the previous slot, login, certificate and saved configuration.
One test stops sending eight bytes before the end of the first 64 KiB
block. The receiver must report the [incomplete request](network-recovery.md#a-phone-stops-halfway-through-a-request)
without moving its offset. A fresh complete block must still work.
The test changes the display timeout and leaves the room checklist
unfinished before installation. Both must survive the update and rollback.
The virtual reset supplies new random bytes and retains the emulated
storage. Keep all test images off the board.
Follow [FW-04](backlog.md#firmware-updates) for real Wi-Fi, USB exclusion,
memory, display response and recovery.

### Isolated maintenance rehearsal

**Working offline.** The [HTTPS server](../rust/app/product/src/admin/mod.rs) opens on `lo0` for up to an hour. The [test network](../rust/app/product/src/board/cable.rs) supplies a simulated Wi-Fi station and peer only after the socket passes a loopback check. The allowed subnet follows the station's /27 lease. Changing the network closes access. Test certificates, client presets and clock controls stay in the simulator.

Before sign-in, [compare the certificate](../desktop/firmware/README.md#compare-the-server-certificate) on the dial with the one the virtual PC received over TLS. This fingerprint identifies the HTTPS certificate. The firmware review separately shows the digest of the uploaded image.

The [webmin page](../modules/local_admin/README.md#display-theme) at `/` uses the dial's font, colors and sizes. The server supplies the time remaining and a local stylesheet. The virtual PC renders its test controls with the same stylesheet. The LAN test checks the page, styles, editor scripts and unauthenticated access in its own session. A typed sign-in sends one login request.

The [virtual PC](../rust/app/product/src/trial/portal/browser.rs) sends the typed test password or the preset through `POST /api/session`. The [webmin policy](../modules/local_admin/README.md#login-and-lifetime) uses one cooldown across clients. Failed attempts require waits of 1, 2, 4, 8, then 10 seconds. Early attempts get HTTP 429 before password verification. The [live room](live-room.md#find-webmin-and-identify-the-build) generates a separate random password for each device.

One sign-in allows a [display change](../modules/local_admin/README.md#display-editor), a [button layout change](../modules/local_admin/README.md#page-buttons), a [scene edit](../modules/local_admin/README.md#scenes), a [room edit](../modules/local_admin/README.md#room) or a firmware upload. `POST /api/firmware` requires both `X-Puck-Session` and `X-Puck-Upload`. The client can still use the session for `GET /api/firmware` if it missed the comparison. Repeating the grant receives HTTP 403. In the simulator the session credentials stay inside the P4. A browser keeps them in page memory. The listener closes after the transfer and any immediate status check, before the dial asks for confirmation.

The [access checks](../desktop/firmware/tests/updates/check_lan.mjs) compare the inactive partition before and after refused writes. Serial records available internal heap and the largest free block at staging. This snapshot includes both ends of the connection in one emulator. Measure again on a board with a separate PC.

## USB without Wi-Fi

[Waveshare's USB-C connection](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) routes one plug orientation to the P4 high-speed USB port and the other to the CH343P serial bridge. Flipping the plug can restart the board. Connect before arming and leave the plug in place until boot is confirmed.

For file copying, see [USB drive mode](#usb-drive-mode). The USB tool and recovery path remain available separately.

1. **USB tool.** The [local uploader](../desktop/firmware/usb/upload.py) uses the [espp Python client](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota/python) supplied by the IDF build. It observes the puck's pending comparison while the client waits for FINISH. On hardware, bind the high-speed vendor interface, verify Windows driver selection, check the device serial number and try the upload with the router off.
2. **Protocol boundary.** The [P4 adapter](../modules/firmware_update/README.md#usb-receiver) uses module 0 and the Rust frame parser. Allow one outstanding request and up to 4,096 payload bytes. The worker buffers the identity before erasing. Its module 1 review reply leaves FINISH pending until local approval and validation. The uploader waits up to 150 seconds. Boot confirmation remains local. The stock CLI has a different [rollback policy](https://github.com/esp-cpp/espp/blob/v1.6.0/components/ota/python/espp_ota/cli.py#L170-L216).
3. **Recovery USB.** Keep a tested board-specific serial bundle with separate files and offsets. Follow the [Waveshare download procedure](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Firmware-Flashing) if the application no longer responds. Make any full erase an explicit separate operation. Verify the saved wheel and private assignments after an ordinary update.

## USB drive mode

One FAT volume holds the [live settings and templates](../desktop/firmware/README.md#usb-wheel-settings), [Wi-Fi entry](../modules/wifi_settings/README.md#drive-ownership), [Home Assistant enrollment](../modules/ha_enrollment/README.md) and firmware. Before handoff, refresh the wheel files including `pages/` and [`pages/setup/`](../src/defaults/README.md#maintenance-buttons), the public Home Assistant file and their read-only templates. Restore both one-use credential forms.

The [drive reader](../rust/app/storage/src/drive/mod.rs) clears the read-only attribute on the Wi-Fi and Home Assistant entry files before reuse, including after an interrupted copy. The [settings reader](../rust/app/product/src/device/usb/volume.rs) keeps the Home Assistant document separate while checking the setup pages. On the next connection, the puck makes copied live files writable and rebuilds missing or altered reference files from their templates.

After clean eject, reset both credential files and check for Wi-Fi, Home Assistant or wheel changes. Setup button geometry and dial pages share one wheel review using the existing buttons. Wi-Fi and Home Assistant each require a separate edit. A change, invalid edit or comment-only wheel edit ends this session before firmware review. A firmware update needs a separate handoff.

The physical board should appear as a removable drive in Explorer. This uses USB Mass Storage Class (MSC) in device mode. For firmware updates the PC needs a data cable and the app file. It can be offline with no uploader installed.

1. Connect in the native USB orientation. Open setup with **PWR** on the configured board. Choose **USB drive** to expose only the dedicated `PUCKUPDATE` volume. Drive mode stays off at boot.
2. Copy one signed application `.bin` to the drive root. Eject it in Windows while leaving the cable connected. The puck waits for a clean eject and exclusive local ownership. A last write, idle period, disconnect or reboot never authorizes installation.
3. Stop USB sharing before reading. Ignore unrelated files and hidden OS metadata. Return to the menu if there is no change. For multiple candidate binaries, ask the user to leave just one. Never choose by filename, version or timestamp. Check size, target and the embedded release details. Hash the whole file while it is local and show the [install offer](#what-the-install-offer-shows) **before erasing either app slot**.
4. On approval, keep the drive private and stream that file to the shared worker. Match the received count and digest to the preview before `finish()`. Abort on any change. Cancellation before writing preserves both slots. A failed transfer leaves the running app selected. A later session needs a fresh review, even if an old file remains.

**Interrupted or retained copies.** The [drive reader](../rust/app/update/src/drive.rs)
checks for whole 4 KiB sectors and the final signature sector expected by
the [release checker](../hardware/release/verify.py). A failed overwrite
can leave the new build ID and a complete signature sector from the old
file. The reader checks the sector marker, padding and signature block
CRC32. It compares the SHA-256 of all preceding sectors with the digest
in the block. A snapshot of the running hash allows this check without
another read. The digest shown for approval still covers the entire file,
including the last sector. ESP-IDF verifies the signature before boot
selection.

If the dial reports **Incomplete file**, replace the file with the full
signed application and eject again, even if the size looks right. If it
reports **File changed** after approval, the running slot stays selected.
Start a fresh review with a known good copy.

For a physical Explorer check, use a test puck with serial recovery ready.
Cancel a complete offer and restart with the file still present. Check that
booting and reopening the drive leave the current app alone. Eject without
copying anything. Check the build ID and digest again before approving.
After a successful reboot, eject the same file once more. The puck should
report **Already installed** and stay on the current slot.

**Storage choice.** [Waveshare's factory firmware](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Instructions-For-Use) shares the internal microSD card as a drive. Sharing the card exposes its whole volume, including unrelated files. The simulator reserves a separate wear-levelled FAT data partition in the [board's 32 MB flash](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X). The [partition table](../hardware/partitions.csv) now allocates 10 MiB at `0xc20000` after the existing slots. Keep NVS, boot data, application slots and the personal card inaccessible over MSC. The [drive mount](../rust/app/product/src/device/usb/volume.rs) checks the label, type, address and size before access. The initial mount can format a completely erased partition. A failed mount on nonempty media leaves the files alone.

If the dial shows **Drive unavailable**, check the [partition layout](../hardware/partitions.csv) before attempting a repair. An app-only update cannot add a missing partition. A nonblank drive that fails to mount stays private. The driver releases the wear-levelling handle even when FatFs fails before the filesystem is registered.

The [local panel](../rust/app/product/src/device/maintenance/mod.rs) checks
expiry before acting on a queued tap. A decision at or after two minutes
is too late. Opening Details does not extend the time. A direct USB
upload also needs the cable through approval. A cleanly ejected drive
already belongs to the puck and can be reviewed after unplugging.

The [ESP-EMU drive check](../desktop/firmware/tests/updates/check_drive.mjs) runs with `.\desktop\firmware\build.ps1 -Ota -Check`. It boots the P4 with blank, partly erased, missing and damaged media, then checks a full drive, truncated file, disconnect during copy and cancellation. It compares flash outside the USB volume, including both app slots, before approval. It also exercises fresh eject after reboot, installation of the retained image and refusal of the installed file. To include installed artwork, run the script directly and pass the [handset pack](full-remotes.md#esp-emu-measurements) after the emulator directory and merged image. The [simulator](../desktop/firmware/README.md#signed-firmware-updates) also offers **USB drive full** in the test conditions.

**Handset files.** The [factory handset compiler](../rust/app/storage/build.rs) checks each original SVG against its profile and compresses them together. The [drive publisher](../rust/app/storage/src/handsets.rs) expands one pair at a time. All 12 [handset files](full-remotes.md#handsets-on-the-p4-usb-drive) and their directories are included in the cluster measurements below. Before creating a new folder it checks for the space needed by one editable pair plus a 6 MiB update. It reads back the staged files before renaming the folder. If space is tight or a name is occupied, the drive still opens for recovery. Make room and reconnect.

The [drive test](../desktop/firmware/tests/updates/check_drive.mjs) cut power during the first Denon folder write. Reopening produced all six complete folders. A file named `remotes` in place of the directory left the drive usable. The test enumerates every file on the drive under each handset ID and checks write access, byte count and CRC against the factory sources.

**USB space for remotes (REMOTE-02 and FW-05).** From the repository root with ESP-IDF 6.1 active and an existing [board build](../hardware/release/README.md), run `python -B -m unittest hardware.release.tests.test_drive_budget`. The [test](../hardware/release/tests/test_drive_budget.py) builds a FAT12 image in memory. It uses the board's 4 KiB sectors, two FATs, a 512-entry root and wear levelling. On the 10 MiB partition, 2,529 data clusters remain after formatting.

Both cases reserve 8 KiB apiece for the 72 public settings files and templates, both one-use forms at their individual limits, and one separate replacement pair. The update is a 6 MiB test pattern checked through its FAT chain.

| Editable handset pairs on the drive | Free after the update |
| --- | ---: |
| Six stock pairs at their shipped sizes and one private pair | 2,768 KiB |
| Six expanded stock pairs and four private pairs | 1,220 KiB |

Each expanded, private or staged pair uses a 64 KiB profile and 128 KiB image. These are test sizes. Comments can enlarge a source JSONC file beyond the compact layout limit. The generator also accepted an exact fit and refused a copy one cluster short. The [handset installer](full-remotes.md#storage-and-rendering) builds its candidate in RAM and checks the compressed size against the inactive 128 KiB bank. It uses no extra staging files on the update drive. Verify power loss, Explorer copy and eject on hardware.

**USB ownership.** The [board adapter](../rust/app/product/src/device/usb/link.rs) gives TinyUSB one flash-backed medium with formatting disabled. The [mount helper](../rust/app/product/src/device/usb/volume.rs) permits formatting only after checking the partition location, size and every byte for erased flash. Before starting USB, the worker requires a successful local mount callback. The pinned SDK can acknowledge a mount request even when the filesystem needs formatting. A failed or out-of-order callback blocks review for that session.

The [TinyUSB adapter](../rust/bridge/usb.c) distinguishes two paths back from host ownership. On eject, the host returns the medium while USB is still configured. On unplug, TinyUSB clears the configuration and can return the medium before notifying the app of detachment. The worker accepts only the configured return, checks for disconnect and cancellation on both sides of the ownership query, then stops USB and releases the storage handle before reading files. Actual event ordering on Windows still needs verification.

**Explorer check.** Copy a signed test file with the router off. Leave the cable connected after eject and confirm that review appears only once and the volume is no longer shared. Cancel, reopen and repeat with an unplug during copying. No review should appear on unplug. Reconnect, start a new drive session and replace any partial file before ejecting. Verify that approval is required again.

### Separate USB stick

**Decision for FW-05a.** Keep stick support disabled until the PCB and adapter revision are known. Explorer works with the puck as a USB device. Reading a separate stick reverses that role. No host-mode driver or extra release dependency is enabled by this experiment.

- [Waveshare's connector description](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) routes one plug orientation to the CH343P serial bridge and the other to native P4 USB. Its drive example exposes the board's storage to a host. The [FAQ](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/FAQ) also lists models supplied without a battery.
- Espressif provides a [P4 host stack](https://docs.espressif.com/projects/esp-usb/en/latest/esp32p4/usb_host.html) and a [mass storage class driver](https://components.espressif.com/components/espressif/usb_host_msc). A host port also needs a [5 V VBUS supply](https://docs.espressif.com/projects/arduino-esp32/en/latest/libraries/usb_host.html).
- I found no confirmation of that output in the [published board resources](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Resources-And-Documents) or the pinned Waveshare board definition (0.3.9). The [AXP2101 example](https://github.com/waveshareteam/ESP32-P4-Knob-Touch-AMOLED-1.75/blob/626e5d78981c0c9f37ade9d3d12fad768be9a9f2/examples/esp-idf/05_axp2101/main/main.c) reports input power. Seeing VBUS while connected to a PC does not establish that the puck can power a stick.

**Offline preview.** The [Rust bench example](../rust/app/update/examples/inspect_drive.rs) uses the firmware's drive reader on an already mounted directory. From `rust/`, pass an existing application binary as the reference, a separate directory containing one different signed board application, and a P4 revision (301 models v3.1). Keep the reference outside the directory. Neither argument is a merged flash image.

```powershell
cargo run --offline --locked -p puck-update --example inspect_drive -- $currentApp $stickDirectory 301
```

Compare the proposed build, length and SHA-256 with the trusted release record. The example only previews. Signature verification stays pending and the target has no flash or boot-selection implementation. A temporary directory and a disposable-key signed 4,722,688-byte board image passed this check. The [removal test](../rust/app/update/tests/update.rs) models disconnect notification during the first, middle and last chunks and checks the previous inactive image and boot selection. Neither check exercises a physical USB bus.

**Removal and replacement.** The [stick reader](../rust/app/update/src/stick.rs) associates each preview with one `StickMount`. Creating the mount does no I/O. Start `preview` on a local request. Cancelling through the progress callback ends that request and allows a retry. On disconnect, call `remove` immediately, clear any displayed offer and wait for the reader to return before unmounting or reusing the path. Removal cancels at a read boundary. It cannot interrupt a blocked filesystem call. Query `describe` at display time and discard queued output for a removed mount. Use a new mount and a new request for the next stick, even at the same path.

The command above represents one request against a mounted directory. It does not listen for USB events. Run `cargo test --offline --locked -p puck-update stick_preview` from `rust/` to simulate removal before reading, at each sector boundary and after preview, plus cancellation and replacement with the same filename and size. In a separate bench check, `inspect_drive` matched the independent release reader's build IDs and a separate SHA-256 calculation for signed simulator rebuild and update images (3,870,720 bytes each). It rejected the current build.

**Board decision after [recovery](../hardware/bring-up.md).**

1. Record the exact PCB, adapter and battery configuration. Obtain a matching schematic or vendor confirmation of host-role selection, independent puck power and protected 5 V output with a current rating suitable for the test stick. If absent or undocumented, leave host mode disabled. Record the limitation separately from Explorer support.
2. Only with confirmed hardware support, try an isolated host build with the normal USB device driver stopped. Use the native orientation and a disposable FAT stick. Record enumeration, mount and removal events. Mount without formatting or writing settings or templates to the stick.
3. Require a local request to preview. Bind the reader to that mount session and cancel it on removal. A replacement stick needs a new preview. Compare the offer to the offline result, then confirm both slot hashes and the selected boot slot are unchanged after insertion, removal during reading, cancellation and reboot. Keep installation out of this experiment.

**Check the app slots after a stick trial.** Start from a confirmed boot.
Record the running slot and build from the boot log. Use the readback
procedure established for this unit in [BOARD-01](../hardware/bring-up.md)
to save two independent, complete 32 MiB raw flash captures starting at
address zero. Keep them private and outside the repository. They can
contain credentials. Use the same board and capture method throughout.
A build image or a padded recovery package cannot substitute for a readback.

First run a control with just the capture and restart sequence. Then
repeat with one event per pair of captures, covering insertion and removal
without a request, removal during preview, local cancellation and a normal
preview followed by removal. Confirm the running slot and build again after
each restart. Keep host mode disabled until the hardware decision above.

From the repository root with ESP-IDF active, set `$before` and `$after` to
the capture paths and run the [read-only comparison](../hardware/release/compare_slots.py).

```powershell
python -B -m hardware.release.compare_slots $before $after
```

Both partition tables must match layout 3. Record the three SHA-256
values for the full 6 MiB slots and both boot selection sectors together.
Any difference or invalid input returns a nonzero exit code. Stop and
investigate even if the same build still boots. Matching bytes establish
the final contents of these regions only. They cannot show transient
writes or identify the running slot independently of the boot log.

Run `python -B -m unittest hardware.release.tests.test_compare_slots` for
the [offline tests](../hardware/release/tests/test_compare_slots.py).
In ESP-EMU a reboot and a cancelled drive update left all three hashes
unchanged. An approved drive update changed `ota_1` and `otadata` and
booted slot 1. These are controls for the comparison tool. The physical
stick and host controller remain untested.

## Order of work

The simulator covers storage, release identity, local consent and A/B boots. The [release rehearsal](../hardware/release/README.md) covers signing and the serial package. Verify the board revision, recovery path and long-term key backup before the first installation. Test each USB mode with the router off, measure memory during transfers and test the live listener on the installed station. The [firmware backlog](backlog.md#firmware-updates) lists the acceptance checks.
