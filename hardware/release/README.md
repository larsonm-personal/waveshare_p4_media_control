# Signed board application and serial recovery

Run these commands at the repository root in the [hardware build environment](../README.md#build-without-connecting-a-device). Use ESP-IDF 6.1, its Python environment and the Waveshare board selection. The tested tools include esptool and espsecure 5.7.0. All commands here run without a connected board.

The board profile starts the display, touch and knob with no equipment linked. It loads the same public wheel as the simulator. First use opens local setup for Wi-Fi. The [room](../../docs/live-room.md) provides HTTPS on the configured LAN and uses its own credentials. Test clients, simulated equipment and example certificates are excluded. Use the [simulator](../../desktop/firmware/README.md#signed-firmware-updates) to exercise all three paths offline.

## Physical USB configuration

The [USB controller](../../rust/app/product/src/device/usb/) is part of the board build. ESP-IDF resolves [TinyUSB](../main/usb/puck_usb/idf_component.yml) for this profile only. The driver uses the P4 high-speed controller. Its vendor and mass storage functions never enumerate together.

1. Run the release rehearsal once to configure `hardware/build-release`. From `hardware`, run `idf.py -B build-release menuconfig`. Under **Media puck USB**, enter your assigned vendor ID and a distinct product ID for each enabled mode. A zero vendor ID disables both modes. A zero product ID disables that mode. Keep test IDs out of distributed images. These settings live in `build-release/sdkconfig.board`.
2. Rebuild through the release tool. On a configured board with the screen awake, press **PWR** to open setup. The dial must finish its boot checks first. Choose **USB tool** for the [PC client](../../desktop/firmware/usb/README.md#physical-interface) or **USB drive** for the [shared settings and update volume](../../docs/firmware-updates.md#usb-drive-mode).
3. Keep the cable connected during review. Confirm the identity on the dial. Firmware activation requires a local tap. Return to the dial to leave setup.

A [graphics trial](../../docs/p4-graphics.md#comparing-builds) uses its own
`sdkconfig.graphics` in the same build directory. Run `menuconfig` after
selecting the intended variant. Confirm the USB IDs in that profile before
using the cable. Returning to the ordinary build restores `sdkconfig.board`.

The live board profile starts the station from approved Wi-Fi settings.
The default release rehearsal leaves `CONFIG_NVS_ENCRYPTION` disabled.
In that configuration the [key store](../../rust/app/product/src/platform/store.rs)
refuses to create or open credentials. Provision protected storage under
[BOARD-03f](../../docs/backlog.md) before testing a household account.
The rehearsal does not provision a board. Follow the [protected build workflow](#protected-storage) for household use.
[ESP-IDF NVS encryption](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/storage/nvs_encryption.html)
can permanently program an empty eFuse block at initialization when the
HMAC scheme is selected. Do not use that setting for a casual trial.
Test USB power, orientation,
enumeration, ejection and recovery on the physical device.

The live settings select `PUCK_ROOM_CLOCK`, including when an older
`sdkconfig.board` has both underlying options off. Reconfigure with the
release tool to pick it up. The build and signing checks require mbedTLS
certificate date verification and DHCP time server requests. See
[Wi-Fi setup](../../modules/wifi_settings/README.md#file-format) for a
manual time server and [network qualification](../../docs/network-recovery.md#on-the-board).

## Rehearse without a signing key

With Node and the [ESP-EMU directory](../../desktop/firmware/README.md) set up, run the following command.

```powershell
python -B -m hardware.release.tests.check_release
```

This builds the board profile, signs with a disposable key and checks the final application after renaming it. It tries a wrong key, unsigned and altered apps, an oversized file, the merged flash image and any local preview, demo and default builds. It checks the serial ZIP and merges its files **only for ESP-EMU**. The [virtual board test](../../desktop/firmware/tests/updates/check_release.mjs) boots from ROM, saves a display setting, restarts and restores defaults. Two additional boots start with test slot data marking the same signed app as new in the second slot. The real bootloader and shared startup checks handle confirmation and rollback.

In the [signed board check](../../desktop/firmware/tests/updates/check_release.mjs)
an unprovisioned release refuses to open the phone setup listener. A separate
factory reset with a damaged virtual USB drive restores the active settings
and leaves the damaged volume unformatted. Saving a new display setting and
rebooting confirms that the reset ran only once.

The test also erases the first sector of each virtual app. After the bootloader rejects both slots, the [serial model](../../desktop/firmware/emulator/recovery.mjs) restores only the four ranges from the extracted package. The P4 boots again and reads the saved display setting. This tests the flash contents after repair. The physical download handshake, serial bridge and driver still need a board. [Try the same failure in the browser](../../desktop/firmware/README.md#serial-recovery-rehearsal) with simulator files.

The temporary keys and test packages are discarded. The unsigned intermediate in `hardware/build-release` is unsuitable for installation. Ignore the generic flash command printed by IDF.

## Check an existing board build offline

From the repository root in the IDF environment, run `python -B -m unittest discover -s hardware/release/tests`. These tests use the existing `hardware/build-release` artifacts without rebuilding, flashing or running a simulator. They check the [serial package](tests/test_bundle.py) with disposable keys and the [USB drive budget](../../docs/firmware-updates.md#usb-drive-mode) with a full 6 MiB file.

For FW-04 the [packager](build.py) rejects project test sources,
the simulator's embedded example certificates and key and the [recovery
trial](../../docs/network-recovery.md#all-six-clients-during-two-lease-interruptions)
CA. It checks the Rust features and required board configuration before
signing. The [regression tests](tests/test_board_inputs.py) exercise those
checks on copied manifests and check the unsigned app for known test
credentials, listeners and trial markers.

## Protected storage

Use one consistent, already provisioned HMAC_UP slot on each board.
Never use a slot assigned to another feature. The firmware and release
tools have no step that programs the slot. Physical security and key
provisioning remain a separate manufacturing operation. A signed build
alone cannot establish whether a board was provisioned.

1. Before first installation, identify the board and its allocated slot
   in the manufacturing records. An authorized provisioning operator must
   have assigned a unique random HMAC_UP key there, read and write protected
   the key and locked its purpose. Follow the [P4 NVS guide](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/storage/nvs_encryption.html)
   and the manufacturing key policy. Stop on any conflict or missing record.
   A change of key or storage scheme cannot recover previous settings.
2. Add `--hmac-slot N` to the release command below, substituting the
   assigned number from 0 through 5. This selects a separate
   `hardware/build-release-hmac-N` directory. The signed app profile
   `board-hmac-N` must match on every subsequent update. The normal
   `board` image is for the unprotected rehearsal. Use a fresh installation
   with blank settings for the first protected build. Never force a
   conversion over an existing user profile.
3. In the SDK environment, run the [offline check](storage.py) from the
   repository root. For a slot 0 build the command is
   `python -B -m hardware.release.storage hardware/build-release-hmac-0/config/sdkconfig.json --hmac-slot 0`.
   To compare a previously obtained private `espefuse summary --format json`
   file, add `--summary PATH`. Keep this file outside the checkout. It may
   contain private data from other slots. The command only checks config,
   purpose and protection metadata. It opens no ports and prints no key
   material. Compare the report with the physical board identity separately.
4. Install the matching signed package using the controlled process below.
   [Startup](../../rust/bridge/storage.c) checks the physical purpose and
   protection bits, reads the configured security provider and uses
   `nvs_flash_secure_init`. Missing or unexpected keys stop setup without
   automatic key generation or an erase. On a storage fault inspect the
   provisioning record before any recovery attempt.
5. Use [phone setup](../../docs/live-room.md#first-wi-fi-connection) with
   an isolated test network. Verify reconnect after power loss and an
   update, rejection of the wrong profile, and blank USB entry files.
   Record only the board revision, slot number and pass or failure.
   Check factory reset forgets the test network and keeps the HMAC slot.
   Do not store customer credentials in an unqualified device.

## Build with your own key

The application uses [ESP-IDF signed updates without hardware Secure Boot](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/security/secure-boot-v2.html#signed-app-verification-without-hardware-secure-boot). The first signed application establishes which public key the next update must match. Physical access to flash is a separate trust boundary. This profile leaves hardware Secure Boot and flash encryption disabled and does not provision eFuses.

Use an external RSA-3072 PEM key pair. For a **new** installation only, the following example creates a pair in an existing private directory outside the repository. Keep a protected backup and reuse the same pair for subsequent releases. The generated private PEM is unencrypted. Keep it off the puck and out of source control and file shares.

```powershell
$private = 'D:\puck-keys\signing.pem'
$public = 'D:\puck-keys\trusted-public.pem'
python -m espsecure generate-signing-key --version 2 $private
python -m espsecure extract-public-key --version 2 --keyfile $private $public
```

Build with three numeric version components, each at most four digits. The optional summary accepts up to 59 printable ASCII characters. The build checks that the supplied key matches the trusted public key. The private key stays outside CMake, the release files and the flash image.

```powershell
python -B -m hardware.release.build 0.1.0 --note "Initial board bring-up" --key $private --public-key $public
```

Keep both outputs printed by the tool. The directory is
`hardware/build-release/releases` for a rehearsal or
`hardware/build-release-hmac-N/releases` for the chosen protected profile.

| File | Use |
| --- | --- |
| `media-puck-VERSION-BUILD.bin` | A single signed application for the matching board and storage profile. Use [live Webmin](../../docs/live-room.md#firmware-updates) with a provisioned board or an enabled USB mode. |
| `media-puck-VERSION-BUILD-serial.zip` | The same signed app plus bootloader, partition table, initial slot data, `flash_args` and `SHA256SUMS`. Use a trusted local copy for first installation or serial recovery. |

For a deliberate [display comparison](../../docs/p4-graphics.md), append
`--graphics 50` for an instrumented reference. The optional `96-ppa`,
`direct` and other trial profiles use separate output folders. Omitting
the option resets the graphics profile and removes the counters.

### Bluetooth variants

Append `--ble input`, `--ble output` or `--ble dual-experimental` to the same command. Use a distinct version and note for each physical trial. The tool checks the linked source list, role features and CMake selection before signing. Keep the storage slot identical to the installed profile. These builds share `hardware/build-ble` or `hardware/build-ble-hmac-N`. Each signed pair goes under `bluetooth-ROLE`. Switching roles replaces the intermediate ELF and unsigned binary. Build one role at a time. ESP-IDF also updates the shared managed components when switching between emulator and board configurations.

Omit the option to return to the ordinary release. Keep graphics instrumentation separate. See the [offline measurements and radio checks](../../modules/hid_remote/README.md#bluedroid-board-trials).

## Check a file independently

Supply only the application and the public key you trust. The file can be renamed. The example assumes a copy named `update.bin`.

```powershell
python -B -m hardware.release.verify .\update.bin --public-key $public
```

The verifier checks image structure, the [embedded descriptors](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/app_image_format.html#adding-a-custom-structure-to-an-application), board and profile, slot size, SDK checksum and digest, and the [app signature](https://docs.espressif.com/projects/esptool/en/latest/esp32p4/espsecure/index.html#verifying-the-signed-image). Compare the version, short ELF ID and UTC time with the running build. The whole-file SHA-256 also covers the signature sector.

## Inspect the serial package

Use the activated ESP-IDF environment and your trusted public key to inspect a saved serial ZIP before extracting it. The [package reader](bundle.py) checks the file inventory, sizes, `SHA256SUMS`, bootloader image, partition table, fresh slot selection data, exact recovery instructions and application signature. It lists the four write ranges without opening a serial port or writing files. The signature covers the application only. Keep the whole ZIP in trusted storage.

```powershell
python -B -m hardware.release.bundle .\recovery-serial.zip --public-key $public
```

Compare the reported application identity and whole-file hash with the matching standalone release. This build expects all seven [partition entries](../partitions.csv), including the 256 KiB remote store. A six-entry table requires a new board build. Extract a checked package into an empty directory only when needed.

| Offset | File | Purpose |
| --- | --- | --- |
| `0x2000` | `bootloader/bootloader.bin` | Bootloader with rollback enabled |
| `0x8000` | `partition_table/partition-table.bin` | Layout 2 |
| `0x1d000` | `ota_data_initial.bin` | Reset slot selection |
| `0x20000` | `media_puck.bin` | Signed application in the first slot |

The extracted `flash_args` uses paths relative to that folder. It deliberately omits NVS, PHY data, the second application slot, the update volume and the remote store. A merged image would fill gaps with erased bytes and could wipe saved settings. The serial package resets boot selection and writes the first slot, so reserve it for initial setup or recovery.

### Check an existing board build offline

For BOARD-01 and FW-03, use `python -B -m unittest hardware.release.tests.test_bundle` after building the board profile. These [tests](tests/test_bundle.py) reuse the unsigned files in `hardware/build-release`, sign a temporary copy with a disposable key and check the package and its four ranges. They need no emulator, board or personal signing key. The temporary merged binary is for checking offsets only.

An earlier C++ rehearsal used ESP-IDF 6.1, Waveshare boards 0.3.9, ESP Board Manager 0.7.5, esp-extconn 0.3.3, LVGL 9.5.0, esp_lvgl_adapter 0.7.3, espp/usb_device 1.6.0 and esp_tinyusb 3.0.1. Both image headers targeted ESP32-P4 v3.1 through v3.99 with 32 MB flash. The bootloader occupied 22,416 of 24,576 bytes. The combined board app filled 4 MiB before signing. Both slots provide 6 MiB on layout 3. See [the Rust release measurements](../../docs/rust-cutover.md) for the current image. Physical boot and cable checks are still needed.

Before flashing anything, verify the actual board revision, 32 MB flash, backup and serial download path in [BOARD-01](../../docs/backlog.md#physical-puck). Physical recovery, the USB orientations and a real upload still need board checks in [FW-03 to FW-05](../../docs/backlog.md#firmware-updates).
