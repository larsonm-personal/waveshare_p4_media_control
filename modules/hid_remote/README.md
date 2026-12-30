# HID media remote

[media-keys](../../rust/libs/media-keys/) handles media buttons,
navigation pulses and keyboard edges. [hid-input](../../rust/hid/)
compiles peer report maps and handles one subscription per player
characteristic. Firmware owns Bluetooth and dispatch. Both libraries
are usable without a room model or UI.

In the full checkout, `.\run.ps1 -Firmware -HidDemo` opens the [Waveshare emulator](../../desktop/firmware/README.md#bluetooth-media-keys). The Windows and P4 simulations share [HidDial](../../rust/app/product/src/sim/hid.rs). Its [pairing menu](../../rust/app/policy/src/rehearsal/hid/pair.rs) supplies synthetic peers and example codes. The P4 simulator sends sample reports through the same decoder as Windows. Actual radio pairing and GATT delivery remain separate hardware work.

## Try both roles on Windows

In the full media puck checkout run `.\run.ps1 -HidDemo`. In the extracted Windows bundle run `.\puck.exe --hid-demo`. The mode uses the example room and starts in Phone. Devices, codes, links, playback, receiver and buttons are simulated. Everything resets on exit.

1. Select **Phone** on the dial. The puck is now a discoverable HID device in the simulation. Click **Choose puck** in the right panel to act as the phone. Compare the two numbers and tap **Codes match**. For a negative test use **Wrong code** and **Reject**. Back or a 60-second timeout cancels setup.
2. Select **Clicker > Media clicker**. Try **Volume +** on the right. The test stays open and asks for a media key. Choose **Previous**. This identifies the physical button and assigns it to Play/Pause. The setup press never reaches the phone.
3. Select **Player**. Tap the center, then **Clicker tap**. Both send Play/Pause to the phone. The side panel now presses the physical key you chose. Turn the wheel or tap mute to change only the simulated receiver. The player supplies the track and time. HID sends buttons and has no way to confirm that playback changed.
4. Open **Bluetooth > Clicker**. **Button action** shows the physical key followed by the action it sends. Tap to cycle Play/Pause, Next and Previous. **Change button** learns a new key while keeping the action. **Cancel** keeps both settings. Use **Back** to return to the device list. The center always sends Play/Pause. Disconnect keeps the pairing, and Forget asks before removing it.
5. Pair **Shield** from the same list. Return to Player and hold the clicker with **Hold key**. Select **Shield scene**. The previous key releases to Phone and new input waits for the simulated receiver to confirm the input. Release the clicker and tap again. Only Shield receives the new press.
6. Try **Drop player** while holding a key. An unreachable peer cannot receive the release, so the counters can differ. **Link player** never replays the action. Release before pressing again. **Drop clicker** tests the opposite direction.

## Try phone control without the LAN

With a paired phone, choose **Player > Drop LAN**. The demo stops polling the room and clears the automatic key destination immediately. The simulator distinguishes a saved identity, a connected output and an explicitly selected destination.

- Use **Connect Phone** if needed, then **Control Phone**. Neither action sends Play/Pause. Only the following tap or clicker press sends a key.
- The dial can show which key it sent. It has no observation of the actual playback state. Turning the dial, pressing mute or requesting a scene cannot queue changes for later.
- Try **Exit remote**, Bluetooth setup, phone disconnection or **Restore LAN**. Each ends direct control. Reconnecting a phone alone cannot resume forwarding during the outage.
- Start from a Shield scene and repeat. The panel shows a key addressed to Phone. Only the room's attached player has a playback sample, so an off-source phone key has no visible playback result. Restore the LAN to check the Shield stayed unchanged.

In a host application, call `route(None)` when room confirmation is lost, even if the old Bluetooth connection survives. Choose a new token only after a deliberate user action or fresh room confirmation. Release the old route when switching between these modes, even when they select the same player.

## Roles

| Connection | Puck role | Other end | Payload |
| --- | --- | --- | --- |
| Clicker to puck | HID host, BLE central, GATT client | Clicker exposes a HID service | Recognized button changes |
| Keyboard to puck | HID host, BLE central, GATT client | Keyboard exposes a HID service | Plain key and shortcut reports |
| Puck to selected player | HID device, BLE peripheral, GATT server | Phone or Shield is the HID host | Media report 1, plus navigation report 2 for Shield |
| Phone to receiver | Outside the puck | Phone sends A2DP audio directly to the AVR | Audio |

The phone can stay paired with its audio receiver while the puck acts as a small media remote. Test simultaneous connections and the intended app on the actual phone. [Android media-button dispatch](https://developer.android.com/media/legacy/media-buttons) can select a foreground app or a media session. A key cannot name an app.

## Use the Rust libraries

- See the [clicker example](../../rust/libs/media-keys/examples/clicker.rs)
  for a press and release, and the [keyboard example](../../rust/libs/media-keys/examples/keyboard.rs)
  for neutral startup and a single shortcut edge. These need only
  `media-keys`.
- The [input and connection guide](../../rust/hid/README.md) covers
  external descriptors, map ownership, destination tokens and the
  neutral first report. Use [the HID tests](../../rust/hid/src/tests.rs)
  to check an alternative descriptor. Generate navigation ticks from
  a monotonic clock. Release before changing routes.
- The [P4 probe](../../rust/probes/src/hid/mod.rs) connects
  `player::Player` to a [NimBLE adapter](tests/esp_idf/main/adapter.c).
  The production board transport needs the separate Bluedroid work below.

## Check the P4 without a radio

Prepare the [Rust toolchain](../../rust/README.md) and activate the ESP-IDF environment. From `tests/esp_idf` run

```sh
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o hid-merged.bin
```

In [ESP-EMU](https://espressif.github.io/esp-emulator/) select **ESP32-P4**, load the merged firmware and run with networking off. Expect **HID offline check passed** and a clean return from `app_main`. The test-only controller interface in `main/offline.c` aborts on outbound traffic. The NimBLE host task never starts. Keep that file out of hardware builds.

The emulated P4 ran both SDK initializers, registered a local GATT service and read the report map back byte for byte. The clicker decoder recognized Play/Pause and ignored volume on a second synthetic layout.

The connection tests use the registered ESP-IDF device callback. Test-only linker wrappers provide connection descriptors and capture the destination handle, attribute and byte passed to NimBLE. The connection events, identities, bonds, encryption flags and subscriptions are synthetic. No packet reaches a radio. Keep the wrappers and controller substitute confined to this test image.

| Simulated sequence | ESP-IDF 5.5.4 device helper | `player::Player` |
| --- | --- | --- |
| Phone connects, then clicker | Addresses the next report to the clicker | Addresses it to the phone |
| Clicker disconnects with the phone present | Reports the device disconnected | Releases the held key to the phone and accepts a local tap |
| Clicker connects, then phone | Addresses the next report to the phone | Addresses it to the phone |

The adapter also waited for encryption after a restored subscription, ignored the wrong identity and role, and started a reconnected phone with all keys up. A report for the previous connection was rejected even when the BLE handle was reused.

The navigation test finds the two distinct GATT value handles from the registered service. With a phone, Shield and keyboard present, the keyboard's Right press reaches only Shield. Losing the keyboard releases Right on the same characteristic. Reusing the Shield connection handle starts with a neutral report and rejects the previous token.

## Which host works with the board transport?

HID-03 uses the [board build environment](../../hardware/README.md#build-without-connecting-a-device). The [link test](tests/extconn/main/check.c) keeps the actual Wi-Fi, external controller, HID host and HID device entry points in a P4 ELF. It never calls them. The [test project](tests/extconn/CMakeLists.txt) takes the SDIO settings from Waveshare's `knob_wireless` defaults and uses the already installed board component. It disables dependency downloads and keeps its configuration in the test build directory.

| ESP-IDF 6.1 with esp-extconn 0.3.3 | Result |
| --- | --- |
| Bluedroid, BLE client and server | Linked both HID roles and Wi-Fi. The ELF contains `esp_ble_hidh_init`, `esp_ble_hidd_dev_init`, `esp_bluedroid_attach_hci_driver`, `esp_extconn_trans_bt_init` and `esp_extconn_trans_wifi_init`. |
| NimBLE, BLE central and peripheral | The test entry points compile. The external controller's `src/trans_bt.c` requires `esp_bluedroid_hci.h` and registers Bluedroid callbacks. This configuration fails to compile the transport. |

Start the physical single-player trial with Bluedroid. Keep the earlier NimBLE test for its routing checks. Its notification adapter depends on NimBLE handles. Enabling Bluetooth in the board image alone cannot connect that adapter to this transport.

From the checkout root, after [preparing the board](../../hardware/README.md), use an activated ESP-IDF 6.1 environment with `WAVESHARE_KNOB_DIR` set. Build just the ELF. Do not flash this test.

```powershell
$test = "modules/hid_remote/tests/extconn"
cmake -S $test -B build/hid-bluedroid -G Ninja -DPUCK_HID_STACK=bluedroid
cmake --build build/hid-bluedroid --target hid_stack.elf --parallel 2
riscv32-esp-elf-nm build/hid-bluedroid/hid_stack.elf | Select-String "esp_ble_hid|esp_bluedroid_attach|esp_extconn_trans"
```

To repeat the NimBLE comparison after changing the dependency, configure with `-DPUCK_HID_STACK=nimble` in a separate `build/hid-nimble` directory. Use the same ELF target.

For HID-04, the SDK's `components/esp_hid/src/ble_hidd.c` stores one connection ID. Its disconnect handler clears the connected flag without comparing the departing ID. The sender uses that stored connection and the selected report's subscription. Check which events reach that service in both connection orders on the board. Verify peer identity and a neutral first report per subscription before routing any key. Keep dual-role output disabled until the surviving player and subscription are proven.

### Compare the report maps on a PC

For HID-01 and KBD-04, the Bluedroid host reads the ID from the Report Reference descriptor. Its `ESP_HIDH_INPUT_EVENT` carries `report_id`, `map_index`, `length` and the value bytes separately. Use the map for that trusted device and map index. Pass the ID separately to the decoder. The same report number can mean volume on one device and Play/Pause on another.

The [Rust map checks](../../rust/hid/src/bin/hid_maps.rs) read an
unnumbered eight-byte keyboard, a numbered 14-byte keyboard, a clicker
and the puck descriptor. The [tests](../../rust/hid/src/tests.rs)
also check every outgoing media and navigation bit against the descriptor.
Run these commands from the checkout root.

```powershell
cargo test --manifest-path rust/Cargo.toml --offline -p hid-input -p media-keys
cargo run --manifest-path rust/Cargo.toml --offline -p hid-input --features fixtures --bin hid_maps
```

To inspect a trusted keyboard, append `-- REPORT_MAP.bin` with a local
path to the binary Report Map characteristic alone. Keep the file outside the checkout. Do not record keypresses, pairing codes or addresses. The tool lists input IDs, byte counts, usage groups and which decoders accepted the map. Acceptance cannot establish a trusted connection.

For HID-02, compare the [keyboard mapping](../../rust/app/policy/src/routing.rs), [outgoing reports](../../rust/libs/media-keys/src/lib.rs) and [Android TV short keys](../android_tv/tests/test_android_tv.py) against the launcher and a playback app separately. Consumer values are hexadecimal usages on page 0x0C. Each press on report 2 has a one-byte payload followed by zero.

| Key | Keyboard usage | Consumer usage | Payload | Android TV |
| --- | --- | --- | --- | --- |
| Up | 52 | 42 | 01 | DPAD_UP |
| Down | 51 | 43 | 02 | DPAD_DOWN |
| Left | 50 | 44 | 04 | DPAD_LEFT |
| Right | 4F | 45 | 08 | DPAD_RIGHT |
| Enter | 28 | 41 | 10 | DPAD_CENTER |
| Escape | 29 | 224 | 20 | BACK |
| Home | 4A | 223 | 40 | HOME |

In particular, check whether Home reaches the launcher or moves the cursor. Report decoding says nothing about app behavior, wake, pairing, the installed radio or its firmware.

### What needs hardware

ESP-IDF 5.5.4's [host adapter](https://github.com/espressif/esp-idf/blob/v5.5.4/components/esp_hid/src/nimble_hidh.c#L872-L899) and [device adapter](https://github.com/espressif/esp-idf/blob/v5.5.4/components/esp_hid/src/nimble_hidd.c#L635-L722) both assign the sync callback. The host callback is empty in this build. The [device listener](https://github.com/espressif/esp-idf/blob/v5.5.4/components/esp_hid/src/nimble_hidd.c#L481-L535) tracks one handle. Use the explicit player adapter for dual-role notifications and keep connection state per peer. The test leaves SDK sources untouched.

Verify the transport and actual pairing method on the board. Try each role alone, then repeat both link orders with Wi-Fi active. Check that subscription restoration after sleep produces a neutral report and that only the intended phone app responds to a new press. Confirm the behavior with a locked phone and with the phone still streaming audio directly to the receiver. The emulator cannot establish any of these radio or app behaviors.
