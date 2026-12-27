# Signed board application and serial recovery

Run these commands at the repository root in the [hardware build environment](../README.md#build-without-connecting-a-device). Use ESP-IDF 6.1, its Python environment and the Waveshare board selection. The tested tools include esptool and espsecure 5.7.0. All commands here run without a connected board.

The board profile starts the display, touch and knob with no equipment linked. It loads the same public wheel as the simulator. It starts with USB maintenance off. Test clients, simulated equipment, example certificates and the LAN listener are excluded. Use the [simulator](../../desktop/firmware/README.md#signed-firmware-updates) to exercise all three paths offline.

## Physical USB configuration

The [USB driver](../main/usb/device.cpp) is part of the board build. ESP-IDF resolves [espp/usb_device and TinyUSB](../main/usb/puck_usb/idf_component.yml) for this profile only. The driver uses the P4 high-speed controller. Its vendor and mass storage functions never enumerate together.

1. Run the release rehearsal once to configure `hardware/build-release`. From `hardware`, run `idf.py -B build-release menuconfig`. Under **Media puck USB**, enter your assigned vendor ID and a distinct product ID for each enabled mode. A zero vendor ID disables both modes. A zero product ID disables that mode. Keep test IDs out of distributed images. These settings live in `build-release/sdkconfig.board`.
2. Rebuild through the release tool. On a configured board with the screen awake, press **PWR** to open setup. The dial must finish its boot checks first. Choose **USB tool** for the [PC client](../../desktop/firmware/usb/README.md#physical-interface) or **USB drive** for the [shared settings and update volume](../../docs/firmware-updates.md#usb-drive-mode).
3. Keep the cable connected during review. Confirm the identity on the dial. Firmware activation requires a local tap. Return to the dial to leave setup.

The offline board profile can save a Wi-Fi entry but does not join a network. Home Assistant discovery requires a connected station. Allow for hardware testing of PWR, plug orientation, enumeration, ejection and recovery before relying on this flow.

## Rehearse without a signing key

With Node and the [ESP-EMU directory](../../desktop/firmware/README.md) set up, run the following command.

```powershell
python -B -m hardware.release.tests.check_release
```

This builds the board profile, signs with a disposable key and checks the final application after renaming it. It tries a wrong key, unsigned and altered apps, an oversized file, the merged flash image and any local preview, demo and default builds. It checks the serial ZIP and merges its files **only for ESP-EMU**. The [virtual board test](../../desktop/firmware/tests/updates/check_release.mjs) boots from ROM, saves a display setting, restarts and restores defaults. Two additional boots start with test slot data marking the same signed app as new in the second slot. The real bootloader and shared startup checks handle confirmation and rollback.

The test also erases the first sector of each virtual app. After the bootloader rejects both slots, the [serial model](../../desktop/firmware/emulator/recovery.mjs) restores only the four ranges from the extracted package. The P4 boots again and reads the saved display setting. This tests the flash contents after repair. The physical download handshake, serial bridge and driver still need a board. [Try the same failure in the browser](../../desktop/firmware/README.md#serial-recovery-rehearsal) with simulator files.

The temporary keys and test packages are discarded. The unsigned intermediate in `hardware/build-release` is unsuitable for installation. Ignore the generic flash command printed by IDF.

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

Keep both outputs printed by the tool under `hardware/build-release/releases`.

| File | Use |
| --- | --- |
| `media-puck-VERSION-BUILD.bin` | A single signed application usable with either USB mode. LAN upload still needs the physical station and Webmin provisioning. |
| `media-puck-VERSION-BUILD-serial.zip` | The same signed app plus bootloader, partition table, initial slot data, `flash_args` and `SHA256SUMS`. Use a trusted local copy for first installation or serial recovery. |

## Check a file independently

Supply only the application and the public key you trust. The file can be renamed. The example assumes a copy named `update.bin`.

```powershell
python -B -m hardware.release.verify .\update.bin --public-key $public
```

The verifier checks image structure, the [embedded descriptors](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/app_image_format.html#adding-a-custom-structure-to-an-application), board and profile, slot size, SDK checksum and digest, and the [app signature](https://docs.espressif.com/projects/esptool/en/latest/esp32p4/espsecure/index.html#verifying-the-signed-image). Compare the version, short ELF ID and UTC time with the running build. The whole-file SHA-256 also covers the signature sector.

## Inspect the serial package

Extract the ZIP into an empty folder. Check its `SHA256SUMS` for copy errors and verify `media_puck.bin` independently using the trusted public key. The signature covers the application only. Keep the whole ZIP in trusted storage.

| Offset | File | Purpose |
| --- | --- | --- |
| `0x2000` | `bootloader/bootloader.bin` | Bootloader with rollback enabled |
| `0x8000` | `partition_table/partition-table.bin` | Layout 2 |
| `0x1d000` | `ota_data_initial.bin` | Reset slot selection |
| `0x20000` | `media_puck.bin` | Signed application in the first slot |

The extracted `flash_args` uses paths relative to that folder. It deliberately omits NVS and the update volume. A merged image would fill gaps with erased bytes and could wipe saved settings. The serial package resets boot selection and writes the first slot, so reserve it for initial setup or recovery.

Before flashing anything, verify the actual board revision, 32 MB flash, backup and serial download path in [BOARD-01](../../docs/backlog.md#physical-puck). Physical recovery, the USB orientations and a real upload still need board checks in [FW-03 to FW-05](../../docs/backlog.md#firmware-updates).
