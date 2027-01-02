# Wi-Fi settings

[Try the USB drive](../../desktop/firmware/README.md#usb-wi-fi-setup) on the signed P4 simulator. One FAT volume handles firmware, wheel settings, Wi-Fi and [Home Assistant](../ha_enrollment/README.md#shared-account-settings). Both credential files use the same [blank form reset](../../rust/app/profiles/src/lib.rs). The emulated P4 runs the filesystem, parser, approval screen, encryption and private storage. Use only made-up credentials in the simulator.

## Phone setup

Follow [First Wi-Fi connection](../../docs/live-room.md#first-wi-fi-connection).
The Waveshare BSP uses [ESP-Extconn 0.3.3](https://components.espressif.com/components/espressif/esp-extconn/versions/0.3.3/readme).
The board uses SoftAP mode with one client and a fresh WPA2 passphrase.
Normal Webmin and the equipment clients disconnect first. The dial accepts
**Cancel** while waiting up to ten seconds for the interface address and
DHCP server. The private form opens only after both are ready. Reboot
returns the radio to station mode. There is no bridge from the setup
network to the household network.

The [phone page](phone/setup.html) uses a temporary, same-origin cookie
and the device certificate. Only the form, static assets and `/api/wifi`
exist during setup. A single pending request holds the literal passphrase
in memory until local approval, refusal or expiry. The phone sends a new
24-digit hexadecimal request number in `X-Puck-Request` for each submission.
A status read returns a pending comparison code only for that request.
A different form sees a conflict even if it shares the setup cookie.
No response contains the network name or password.

**Check the result** reads status without resending the form. A reload
in the same tab can also recover the code when session storage is enabled.
Only the random request number goes into session storage. If the tab
lost the number, cancel on the puck and reopen setup. Check the actual
network name, clock source and code before approving.

Phrases starting with `plain:` or `sealed:` are literal here.
The [USB parser](../../rust/app/profiles/src/wifi.rs) owns the file syntax.
The same protected store checks the saved record after a phone or USB edit.

[Simulation checks](../../tests/standalone/check_provision.mjs) run the
firmware listener and dial against the isolated test wire. They cover
rejection, cancellation, a new network name and restart. With the
[recovery image](../../docs/network-recovery.md#all-six-clients-during-two-lease-interruptions),
append `--case provision` to run the phone check alone.

The test also removes the station lease before opening setup. In this
image only, PWR on the awake, offline dial goes straight to the access
menu. The setup listener uses the virtual cable while Webmin stays down.
The test cancels once, checks the temporary password changes on reopening,
and saves a different passphrase for the same network. A fresh station
lease on the approved SSID is required before Webmin returns. This models
an unavailable connection. The simulated radio cannot check a passphrase
or exercise DHCP.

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

The key and settings are separate NVS entries. Before committing the new JSON value, the module reopens it using the stored key and verifies the result. After writing, both phone and USB setup read back the protected record and compare the SSID, time server and password with the approved values. This also checks password-only changes. If verification fails, the puck cannot confirm the save. The write might already have taken effect. Reopen setup and submit the intended credentials again. Loading a saved plaintext value fails. A key loss requires a fresh passphrase. Settings and keys never belong in wheel exports, logs or firmware updates.

The [room firmware](../../rust/app/product/src/board/network.rs) starts
Webmin only after the station joins the configured Wi-Fi. Saving a new
network on the puck keeps the [Webmin login](../local_admin/README.md#private-settings).
A network name reported by the radio alone cannot change that approval.
The separate [USB simulator](../../rust/app/product/src/trial/portal/mod.rs)
has a fixed test SSID for its listener. Restore the sample network to use it.

### Check a network change on the board

Use two isolated test networks, A and B, with the same subnet. Leave room
equipment disconnected. Record only the test labels and outcomes.

1. Save A on the puck and sign in from a phone. Switch off A and leave
   B available. Network info should lose its Webmin address. Confirm the
   puck has no lease on B. Restore A and check that a fresh login works.
2. Submit B through phone setup and tap **Cancel** on the puck. Check that
   A returns. Submit B again and tap **Save**. Join B on the phone, check
   the certificate against the puck and sign in again.
3. Restart with only A available. Check that A stays unused. Restore B
   and verify the puck rejoins B with the same Webmin identity.
4. Change only the password on test network B. Restart the puck and
   verify Network info has no Webmin address. With the display awake,
   press **PWR** and choose **Phone setup > Set Wi-Fi > Start**. Submit
   the replacement password, then cancel on the puck. Check the puck
   remains offline. Reopen setup and join with the new temporary
   password. Submit again and save locally. Verify that the phone can
   sign in on B, then repeat after a restart. Record no passwords.

## Device integration

The simulator uses ordinary virtual NVS. Anyone who can inspect its flash can read the test key. A device build of the key store refuses to operate without `CONFIG_NVS_ENCRYPTION`. The [ESP-IDF NVS encryption options](https://docs.espressif.com/projects/esp-idf/en/latest/esp32p4/api-reference/storage/nvs_encryption.html) include hardware-backed key protection. The project has not provisioned any eFuses or enabled encryption on a physical board.

- Initialize protected NVS and verify the [hardware entropy source](https://docs.espressif.com/projects/esp-idf/en/latest/esp32p4/api-reference/system/random.html) before first use. Keep the key with the puck across firmware updates and recovery.
- Share the existing [FAT partition](../../hardware/README.md#flash-layout) over USB mass storage on local request. Enable long filenames. Restore the [blank form](../../rust/app/profiles/src/lib.rs) before sharing and pass a proposal only after clean eject and exclusive local ownership. Discard interrupted edits before the next handover.
- The [radio adapter](../../rust/app/product/src/board/wireless.rs) loads the settings. The [driver bridge](../../rust/bridge/station.c) selects `WIFI_STORAGE_RAM`, applies the configuration and clears the temporary buffer. Verify [recovery](../../docs/network-recovery.md#on-the-board) on the actual radio and check for a second stored copy of the passphrase.
- Keep the USB drive reachable if the password is wrong. Saving confirms that the record can be read back. A successful network connection requires separate feedback.

The [drive tests](../../rust/app/storage/tests/activation/drive.rs) exercise a stale password, a failed read after commit and a successful retry without a radio. The [setup checks](../../desktop/firmware/tests/updates/check_wifi.mjs) exercise the screen, drive and two emulated pucks. The [update checks](../../desktop/firmware/tests/updates/check_ota.mjs) exercise persistence through slot changes, rollback and serial repair. [Physical tests](../../docs/backlog.md#physical-puck) remain open.
