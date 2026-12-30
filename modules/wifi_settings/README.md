# Wi-Fi settings

[Try the USB drive](../../desktop/firmware/README.md#usb-wi-fi-setup) on the signed P4 simulator. One FAT volume handles firmware, wheel settings, Wi-Fi and [Home Assistant](../ha_enrollment/README.md#shared-account-settings). Both credential files use the same [blank form reset](../../rust/app/profiles/src/lib.rs). The emulated P4 runs the filesystem, parser, approval screen, encryption and private storage. Use only made-up credentials in the simulator.

## File format

Edit `wifi_password_entry.json` in the drive root. The puck creates it from the [blank template](wifi_password_entry.template.json). Fill in `ssid` and `password`, save and eject. Here is a [filled example](../../wifi.example.json).

```json
{
  "version": 1,
  "wifi": {
    "ssid": "Puck test network",
    "password": "sample-passphrase-only",
    "time_server": ""
  }
}
```

The optional `wifi.time_server` accepts an IPv4 address in dotted decimal.
Leave it empty or omit it to request an NTP server via DHCP option 42.
If the router supplies none, enter the address of a trusted NTP server,
for example a local server you maintain. Check the choice on the dial.
The board starts SNTP asynchronously after joining the network. It uses
no default Internet service. SNTP time replies are unauthenticated.
A bad clock can keep [Home Assistant HTTPS](../../docs/network-recovery.md#home-assistant-access)
offline while local controls continue to work.

The first format supports one personal network. Use UTF-8, at most 1 KiB, an SSID of 1-32 bytes and a passphrase of 8-63 bytes without control characters. The parser accepts a UTF-8 BOM. Unknown versions, missing or extra fields, duplicate fields and unusable encrypted records stop the import. Open networks, raw 64-digit keys and enterprise credentials are outside version 1.

| `wifi.password` | Meaning |
| --- | --- |
| A passphrase | Encrypt it on local approval. |
| `plain:` followed by a passphrase | Take the rest literally. For example, `plain:sealed:example` means the password begins with `sealed:`. |
| `sealed:v1:` followed by Base64 | Authenticate and decrypt with this puck's key and the exact SSID and clock choice. Re-encrypt on save. A missing key, different device, changed SSID, different time server or damaged record fails the import. |

## Drive ownership

The [drive worker](../../rust/app/storage/src/drive/mod.rs) gives the PC exclusive access between opening the drive and ejecting it. The [entry reader](../../rust/app/profiles/src/wifi.rs) works on the named file in an already mounted filesystem. It never scans other JSON files.

- **Before sharing**, restore the blank template if the file is missing or contains an interrupted edit. An unchanged template needs no write.
- **On clean eject**, read the entry into RAM and put the blank template back before the local decision. An entirely blank form means no Wi-Fi change. A partial or invalid edit shows an error. If resetting the file fails, stop before changing private settings.
- **On the dial**, check the network name and time source, then tap **Save Wi-Fi** to commit the encrypted record. Cancellation, timeout or restart discards the proposal. A Wi-Fi edit takes priority over firmware on that eject. Open the drive again for a separate firmware update.

The password is plaintext on the shared volume between saving and ejecting. If power or the connection is lost early, the edit can remain until the next drive session. Rewriting the file restores the visible template. It provides no guarantee that old flash sectors or editor backups are erased. The puck leaves any original file on the PC alone. Both `wifi_password_entry.json` and `*.local.json` are ignored by Git.

## Saved settings

The station needs to recover its passphrase after reboot. The [settings module](../../rust/app/profiles/src/wifi.rs) builds a fresh JSON document with the same SSID and a protected `password`. The [shared sealing code](../../rust/app/profiles/src/lib.rs) creates a random 256-bit symmetric key on the first approved save. It uses the SDK's PSA Crypto implementation of [authenticated encryption](https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html#modes) with AES-256-GCM. Each record contains a fresh 12-byte nonce, ciphertext and 16-byte authentication tag, encoded together after `sealed:v1:`. The visible SSID and any chosen time server are authenticated as associated data. Changing either needs a freshly entered passphrase.

The key and settings are separate NVS entries. Before committing the new JSON value, the module reopens it using the stored key and verifies the result. Loading a saved plaintext value fails. A key loss requires a fresh passphrase. Settings and keys never belong in wheel exports, logs or firmware updates.

The [webmin password](../local_admin/README.md#private-settings) stays a separate one-way hash. Changing Wi-Fi does not authorize web administration on a new network. The simulator uses a preset station for its existing LAN trials until a profile is saved. It then takes the SSID from the validated station configuration. A different SSID blocks the test listener. Restoring the sample makes that route available again.

## Device integration

The simulator uses ordinary virtual NVS. Anyone who can inspect its flash can read the test key. A device build of the key store refuses to operate without `CONFIG_NVS_ENCRYPTION`. The [ESP-IDF NVS encryption options](https://docs.espressif.com/projects/esp-idf/en/latest/esp32p4/api-reference/storage/nvs_encryption.html) include hardware-backed key protection. The project has not provisioned any eFuses or enabled encryption on a physical board.

- Initialize protected NVS and verify the [hardware entropy source](https://docs.espressif.com/projects/esp-idf/en/latest/esp32p4/api-reference/system/random.html) before first use. Keep the key with the puck across firmware updates and recovery.
- Share the existing [FAT partition](../../hardware/README.md#flash-layout) over USB mass storage on local request. Enable long filenames. Restore the [blank form](../../rust/app/profiles/src/lib.rs) before sharing and pass a proposal only after clean eject and exclusive local ownership. Discard interrupted edits before the next handover.
- The [radio adapter](../../rust/app/product/src/board/wireless.rs) loads the settings. The [driver bridge](../../rust/bridge/station.c) selects `WIFI_STORAGE_RAM`, applies the configuration and clears the temporary buffer. Verify [recovery](../../docs/network-recovery.md#on-the-board) on the actual radio and check for a second stored copy of the passphrase.
- Keep the USB drive reachable if the password is wrong. Saving confirms that the record can be read back. A successful network connection requires separate feedback.

The [setup checks](../../desktop/firmware/tests/updates/check_wifi.mjs) exercise the screen, drive and two emulated pucks. The [update checks](../../desktop/firmware/tests/updates/check_ota.mjs) exercise persistence through slot changes, rollback and serial repair. [Physical tests](../../docs/backlog.md#physical-puck) remain open.
