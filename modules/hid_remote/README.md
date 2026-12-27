# HID media remote

Small C++17 routers for media and navigation keys. The portable core has no Bluetooth stack, UI, OS, network or room dependency. The optional input decoders read the clicker or keyboard's own report layout. The optional ESP-IDF output adapter targets one subscribed player. The ESP32-P4 test uses ESP-IDF's own HID profiles. No driver or SDK code is vendored here.

In the full checkout, `.\run.ps1 -Firmware -HidDemo` opens the [Waveshare emulator](../../desktop/firmware/README.md#bluetooth-media-keys). The Windows and P4 simulations share [HidDial](../hid_sim/hid_dial.h). Its [pairing menu](../hid_sim/hid_pairing.cpp) supplies synthetic peers and example codes. The P4 simulator sends sample reports through the same decoder as Windows. Actual radio pairing and GATT delivery remain separate hardware work.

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

In a host application, call `route(0)` when room confirmation is lost, even if the old Bluetooth connection survives. Choose a new token only after a deliberate user action or fresh room confirmation. Release the old route when switching between these modes, even when they select the same player.

## Roles

| Connection | Puck role | Other end | Payload |
| --- | --- | --- | --- |
| Clicker to puck | HID host, BLE central, GATT client | Clicker exposes a HID service | Recognized button changes |
| Keyboard to puck | HID host, BLE central, GATT client | Keyboard exposes a HID service | Plain key and shortcut reports |
| Puck to selected player | HID device, BLE peripheral, GATT server | Phone or Shield is the HID host | Media report 1, plus navigation report 2 for Shield |
| Phone to receiver | Outside the puck | Phone sends A2DP audio directly to the AVR | Audio |

The phone can stay paired with its audio receiver while the puck acts as a small media remote. Test simultaneous connections and the intended app on the actual phone. [Android media-button dispatch](https://developer.android.com/media/legacy/media-buttons) can select a foreground app or a media session. A key cannot name an app.

## Embed the router

Build and test just this directory, or use `add_subdirectory` and link the `hid_remote` target. ESP-IDF applications can list the folder under `EXTRA_COMPONENT_DIRS` and require `hid_remote`. Only the test app depends on Bluetooth.

```sh
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

```cpp
#include <media_keys.h>

media_keys::Router keys;
keys.route(1);  // A ready application link. Zero disables output.
auto reports = keys.tap(media_keys::Key::playPause); // press, release
auto down = keys.keypad(media_keys::Key::next);
auto up = keys.keypad(media_keys::Key::up);
```

- Call from one task. Assign a nonzero token per output connection. A raw BLE handle can be zero. Route only to an identified, encrypted peer after it has subscribed. Start a new subscription with all keys up.
- Pass each nonempty result, including a release from `route()`, to the link in the result. Ignore results for a link that has gone away. A valid release has a zero **payload** and a nonzero **link**. Preserve report order. Never queue a failed Play/Pause to retry later.
- Decode an input peer's own report descriptor and report ID before calling `keypad()`. Pass one mapped Consumer usage or `Key::up` for its release. Call `keypad(Key::up)` if the input device disappears. This router handles one held button. It ignores repeats and does not interleave a tap with a hold.
- `reportMap` describes the **outgoing** HID over GATT service. Report ID 1 selects the report separately from its one-byte value. Bits 0, 1 and 2 mean Play/Pause, Next and Previous on Consumer page 0x0C. No keyboard, typing, power or volume reports are present. See the [HID usage tables](https://www.usb.org/sites/default/files/hut1_12.pdf) and [HID over GATT profile](https://www.bluetooth.com/specifications/specs/hid-over-gatt-profile/).

## Send navigation

Include `navigation_keys.h`. Report ID 2 uses a separate Consumer Control input characteristic. Its single byte encodes Up, Down, Left, Right, Select, Back and Home as bits 0 through 6 respectively. Zero releases all buttons. The [report map](media_keys.h) and [navigation test](tests/navigation_test.cpp) are independent of the simulator.

- Pass the chosen subscription token to `NavigationKeys::route`. Deliver any returned release to its original link if still connected.
- Call `press(key, now)` once per fresh press and `release()` on key-up, cancellation or keyboard disconnect. For a touch tap, send the press and release in order.
- Call `tick(now)` with monotonic milliseconds. The [router](navigation_keys.cpp) releases each pulse after 55 ms. A held arrow repeats after 500 ms and then every 180 ms. Late ticks skip missed taps. Select, Back and Home never repeat. These timings are provisional until tested on Shield.
- After losing the output link, clear the route and wait for a fresh press. The [simulator](../hid_sim/shield_navigation.cpp) logs the token and byte for each notification.

## Decode an external clicker

The optional `hid_input` target links the router and privately builds [hid-report-parser](https://github.com/pasztorpisti/hid-report-parser/tree/2ec9b054decd44a7560d1554e56593e18b4df29b) from a pinned, hash-checked archive. Its implementation uses C++20. Callers use the C++17 headers `clicker.h` and `keyboard.h`. The standalone router still builds without downloads. To include the decoder and its tests, run these commands in this directory.

```sh
cmake -S . -B build-input -DHID_REMOTE_INPUT=ON
cmake --build build-input --config Release
ctest --test-dir build-input -C Release --output-on-failure
```

With ESP-IDF, list both `hid_remote` and its `hid_input` subdirectory in `EXTRA_COMPONENT_DIRS` and require `hid_input`. For a disconnected build, pass `-DFETCHCONTENT_SOURCE_DIR_HID_REPORT_PARSER=/path/to/unpacked/source` at configure time. Include the parser's MIT license from `LICENSE.txt` when redistributing the compiled decoder.

**P4 build note.** GCC 14.2 and 15.2 emit shift-count warnings in the pinned parser's `hid_report_parser.cpp` for cases that copy five to eight bytes. On the 32-bit P4 the parser limits each block to 24 bits. Even with a seven-bit offset this spans at most four bytes. The ESP-IDF build keeps warnings visible and allows them in that upstream source file only. Project sources keep the SDK's warning policy. The module uses the original dependency unchanged.

Give each trusted input link its own `Clicker`. Parse the peer's Report Map once with `open(bytes, length)`. A false result leaves the decoder inactive. Pass the input report ID from the Report Reference separately from the characteristic value. Use zero for an unnumbered map. For example, this complete exchange uses the synthetic peer from the simulator.

```cpp
#include <clicker.h>
#include <examples/example_clicker.h>

namespace sample = example_clicker;
bool checkClicker() {
    media_keys::Clicker clicker;
    if (!clicker.open(sample::descriptor, sizeof sample::descriptor)) return false;
    auto down = clicker.input(sample::id, &sample::playPause, 1);
    std::uint8_t neutral = 0;
    auto up = clicker.input(sample::id, &neutral, 1);
    return down == media_keys::Key::playPause && up == media_keys::Key::up;
}
```

- A result with no value means no event. The decoder selects absolute Play/Pause, Next and Previous in a Consumer Control application. It handles individual button bits and an array containing a numeric usage. It ignores other report IDs, keyboard input and volume commands. A held key or a chord must return to neutral before a new press.
- During setup, record the first recognized key without forwarding it. During playback, pass only the chosen key's assigned action to `Router::keypad`. Forward `Key::up` on release. On disconnection, call `close()` and release the router even if the last notification never arrived.
- The demo clicker sends Play/Pause as `0x04` on report 7. The puck sends that action as `0x01` on report 1. Treating both payloads alike would have turned Play/Pause into Previous.

## Decode keyboard shortcuts

Link `hid_input` as above. `media_keys::Keyboard` decodes Keyboard/Keypad reports for one trusted input. `media_keys::KeyPressMatcher` identifies one plain key or shortcut per press. The caller decides which action to bind. There is no room dependency.

- Open the keyboard with its Report Map. Call `matcher.reset()` on disconnect, on a new link or when leaving setup. Supply an initial all-keys-up report before accepting shortcuts. Call `keyboard.close()` on disconnect.
- Pass the Report Reference ID and value separately to `keyboard.input(id, data, size)`. Ignore an empty result. Pass every decoded state, including releases, to `matcher.classify(state)`. Use `Press::plain` for unmodified navigation. For `Press::shortcut`, use the usage, Ctrl or Alt and optional Shift. Left and right modifiers have the same meaning.
- Release the main key between taps. Ctrl can stay held. After multiple main keys or rollover, release everything. Other report IDs, Consumer Control, ordinary typing, repeats and adding a modifier to a held letter produce no shortcut.

The [keyboard test](tests/keyboard_test.cpp) exercises the API with [two report maps](examples/example_keyboard.h). The [P4 virtual keyboard](../../desktop/firmware/README.md#virtual-keyboard) displays shortcut matches and sends plain navigation to a simulated player.

## Send to one NimBLE player

Use `hid_player` when the puck acts as a peripheral to a phone while also hosting a clicker. Add `hid_remote` and its `hid_player` subdirectory to `EXTRA_COMPONENT_DIRS` and require `hid_player`. This ESP-IDF component uses NimBLE directly. The portable router and the optional clicker decoder both build independently.

The application owns pairing, stored identities, service registration and the choice of player. After connecting, create one `NimblePlayer` for the selected phone. Give it a fresh nonzero router token, the BLE connection handle (zero is valid), the value handle of the Consumer Control input characteristic and the saved identity address from the bond. Include the identity address type. A display name or changing over-the-air address cannot identify the saved phone.

```cpp
#include <nimble_player.h>

// The application supplies these values for one connection.
media_keys::NimblePlayer phone(token, connection, inputHandle, savedIdentity);
media_keys::Router keys;
```

1. Forward GAP events to `phone.event(event)` from the start of the connection. Keep this and report delivery on one task. Events for the clicker cannot select it as the player. The adapter checks the phone's role, bond, encrypted link, identity and subscription. It sends an all-keys-up report before returning a nonzero token from `phone.ready()`.
2. Route to `phone.ready()` only while that player is selected. Use `keys.route(0)` when selection or readiness is lost. During a deliberate switch, send the returned release to the old player if still available. Discard it if the link is gone.
3. Pass each nonempty report from `keys.keypad(...)` or `keys.tap(...)` to `phone.send(report)` in order. A failed notification clears readiness. Clear the route and discard the rest of that press. Never replay a toggle. A successful return means NimBLE accepted the notification. Playback still needs a separate observation.
4. On clicker loss, pass `Key::up` to the router and deliver any release to the surviving phone. On phone loss, discard the player object. For a reconnect create a new one with a new token, even if the handle is reused. Keep the router alive so an already held clicker stays latched until released.

Use one adapter per player and characteristic. Media uses report ID 1 by default. To send navigation to Shield, construct `NimblePlayer(token, connection, navigationHandle, shieldIdentity, navigationId)`. Forward its GAP events and use its own `ready()` token. The ID selects the characteristic and stays out of the one-byte payload. Each adapter rejects reports for another ID or token. See the [connection tests](tests/esp_idf/main/links.cpp).

## Check the P4 without a radio

With ESP-IDF 5.5.4 active in `tests/esp_idf` run

```sh
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o hid-merged.bin
```

In [ESP-EMU](https://espressif.github.io/esp-emulator/) select **ESP32-P4**, load the merged firmware and run with networking off. Expect **HID offline check passed** and a clean return from `app_main`. The test-only controller interface in `main/offline.c` aborts on outbound traffic. The NimBLE host task never starts. Keep that file out of hardware builds.

The emulated P4 ran both SDK initializers, registered a local GATT service and read the report map back byte for byte. The clicker decoder recognized Play/Pause and ignored volume on a second synthetic layout.

The connection tests use the registered ESP-IDF device callback. Test-only linker wrappers provide connection descriptors and capture the destination handle, attribute and byte passed to NimBLE. The connection events, identities, bonds, encryption flags and subscriptions are synthetic. No packet reaches a radio. Keep the wrappers and controller substitute confined to this test image.

| Simulated sequence | ESP-IDF 5.5.4 device helper | `NimblePlayer` |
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

The [map checks](tests/extconn/maps/maps.cpp) build the ESP-IDF common map parser on the PC with device logging disabled. They compare the unnumbered eight-byte keyboard, numbered 14-byte keyboard, clicker and puck descriptors. They also decode all three media presses, seven navigation presses and their releases using the pinned HID parser. Run with a native compiler and `IDF_PATH` set. The following commands reuse a local parser checkout.

```powershell
$parser = (Resolve-Path build/_deps/hid_report_parser-src).Path
cmake -S modules/hid_remote/tests/extconn/maps -B build/hid-maps "-DFETCHCONTENT_SOURCE_DIR_HID_REPORT_PARSER=$parser"
cmake --build build/hid-maps --config Release
ctest --test-dir build/hid-maps -C Release --output-on-failure
```

To compare a trusted keyboard's layout later, pass the binary Report Map characteristic alone to `build/hid-maps/Release/hid_maps.exe`. Keep the file outside the checkout. Do not record keypresses, pairing codes or addresses. The tool lists input IDs, byte counts, usage groups and which decoders accepted the map. Acceptance cannot establish a trusted connection.

For HID-02, compare the [keyboard mapping](../../src/ui/navigation.h), [outgoing reports](media_keys.h) and [Android TV short keys](../android_tv/tests/test_android_tv.py) against the launcher and a playback app separately. Consumer values are hexadecimal usages on page 0x0C. Each press on report 2 has a one-byte payload followed by zero.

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
