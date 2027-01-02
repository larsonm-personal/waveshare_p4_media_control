# HID media remote

[media-keys](../../rust/libs/media-keys/) handles media buttons,
navigation pulses and keyboard edges. [hid-input](../../rust/hid/)
compiles peer report maps and handles one subscription per player
characteristic. Firmware owns Bluetooth and dispatch. Both libraries
are usable without a room model or UI.

In the full checkout, `.\run.ps1 -Firmware -HidDemo` opens the [Waveshare emulator](../../desktop/firmware/README.md#bluetooth-media-keys). The Windows and P4 simulations share [HidDial](../../rust/app/sim/src/hid.rs). Its [pairing menu](../../rust/app/sim/src/rehearsal/hid/pair.rs) supplies synthetic peers and example codes. The P4 simulator sends sample reports through the same decoder as Windows. Actual radio pairing and GATT delivery remain separate hardware work.

## Test keyboard input in the live room

Use disposable ESP-EMU flash with loopback fixtures only. The [test](../../tests/standalone/check_hid_input.mjs) installs Ctrl-H through the normal button editor. The test cable supplies simulated advertisements, connection events and raw keyboard reports. The test uses local touches to select, save and forget the input. The [product input owner](../../rust/app/product/src/device/bluetooth.rs) checks each attachment through the stored profile and HID host. The live controller resolves the action against the current page and bindings. Webmin can inspect the result but cannot inject a raw report.

From the repository root with the [hardware build environment](../../hardware/README.md) active and ESP_EMU_DIR pointing at the emulator checkout, run these PowerShell commands.

```powershell
cd rust
cargo test --locked -p puck-product --features hid-trial --lib
cd ../hardware
python "$env:IDF_PATH/tools/idf.py" -B build-hid-trial -D PUCK_LIVE_ROOM=ON -D PUCK_HID_TRIAL=ON build
cd build-hid-trial
python -m esptool --chip esp32p4 merge-bin -o board-merged.bin '@flash_args'
cd ../..
node tests/standalone/check_hid_input.mjs $env:ESP_EMU_DIR hardware/build-hid-trial/board-merged.bin
```

Expect Favorites once, Escape back to Home, no repeat after reconnect and no shortcut during setup. The test reboots with the saved flash after selecting and again after forgetting the keyboard. Each attachment requires a neutral report before a press.

The ordinary live image excludes this cable. Never flash the trial image to a board or reuse its storage. Use this same build for the private pairing test below.

## Pair an input in the live guest

Run the [local pairing check](../../tests/standalone/check_hid_pairing.mjs) from the repository root with a fresh instance of the isolated image.

```powershell
node tests/standalone/check_hid_pairing.mjs $env:ESP_EMU_DIR hardware/build-hid-trial/board-merged.bin
```

1. From **Settings > Network info**, tap the password line on the puck. Open [Identity and access](../../docs/live-room.md#identity-and-access), then **Bluetooth > Keyboard or clicker**. Webmin cannot operate this panel.
2. Tap **Keyboard** or **Clicker** to scan for 30 seconds. The dial keeps up to three results in discovery order. Letters and signal hints help tell nearby inputs apart. A name or signal alone cannot identify a device. Cancel if unsure.
3. Choose a row. The [pairing logic](../../rust/app/product/src/device/bluetooth/pairing.rs) checks the scan, identity and link. A keyboard may ask you to tap **Pair**, type the six digits on the keyboard and press Enter. For a comparison prompt, tap **Match** only if the two codes agree. For a device without a code, check the nearby device before choosing **Pair**.
4. The [private panel](../../rust/app/product/src/board/bluetooth.rs) waits for fresh evidence of a bonded, encrypted link and a compatible input descriptor. **Link verified** starts a 60-second private test. **Cancel**, disconnection and timeout discard the attempt. **Try again** returns to input choice and requires a new scan.
5. Release all keys, then press one key. A keyboard shows **Key received** without showing the key or running its shortcut. Use the [Webmin shortcut editor](../../docs/keyboard-shortcuts.md) for assignments. For a clicker, press one supported media key and tap **Send** to cycle Play/Pause, Next and Previous. The test sends no command to a player.
6. Choose **Save** or **Replace**. To change an existing device, reopen **Bluetooth > Keyboard or clicker** and select **Change input**. The previous choice remains stored until the tested replacement commits. To remap a saved clicker without pairing again, tap **Action**, select a new action and save.
7. To disconnect permanently, select **Forget input** and confirm **Forget**. An erase failure blocks access in the current session. Retry before restarting because the old record can still be present. After the local erase succeeds, any outstanding bond removal stays separate from the active selection. Reopen **Bluetooth > Keyboard or clicker** and choose **Retry** if removal was interrupted, including after a reboot.

During the local pairing check, keep Webmin open in two independently
signed-in browsers. Check that neither dial shows a candidate name,
passkey or approval buttons. A tap in Webmin at the same position as
the local approval button must leave the prompt waiting on the puck.

Run the [binding check](../../tests/standalone/check_hid_bindings.mjs) against a fresh guest. It exercises replacement in both directions, public backup restore, editing, a held clicker and refusal of a bond removal.

```powershell
node tests/standalone/check_hid_bindings.mjs $env:ESP_EMU_DIR hardware/build-hid-trial/board-merged.bin
```

The cable supplies simulated advertisements and link events. These checks do not pair a real radio. The [remaining Bluetooth tasks](../../docs/backlog.md#production-bluetooth-integration) cover the board transport and physical qualification.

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
- Drop only the receiver and leave the phone, clicker and LAN connected. Wait for **Routing paused**, choose **Control Phone** and hold a key. Restore the receiver while the key is down. Even if the scene selects the same phone, the demo sends one release. Let go, then press again to send a new key.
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
  The [Bluedroid probe](../../rust/probes/src/bluedroid.rs) exercises
  the same output router and the [selected input](../../rust/hid/src/host.rs)
  with the SDK used by the board transport.

## Save an input on the simulated P4

The optional `hid` feature in [puck-profiles](../../rust/app/profiles/)
owns the [private selection](../../rust/app/profiles/src/devices/input.rs).
Use one `Input` for the keyboard or clicker. Stop it when entering setup,
forward any release to the original player and keep each new connection's
token separate from a reused Bluetooth handle.

1. After local selection and bonding, call `begin` with the selected
   identity, current connection facts, role and report map. Keep the
   returned prompt with that local dialog. A later prompt replaces it.
2. Send notifications to `report`. Both roles need neutral and one test
   press. A keyboard emits no setup keystrokes. Check `keyboard_tested`
   for the result. On a local confirmation
   within 60 seconds, pass the same prompt, current connection facts and
   the chosen media action to `confirm`. A keyboard takes no media action.
   Cancel with `stop` and retire a lost connection with `disconnect`.
3. Call `attach` with the live bond, resolved identity and report map on
   every connection. The first accepted report must be neutral. The
   sealed record contains only the identity, map index, keyboard or
   clicker choice and, for a clicker, the tested usage and action.
4. `forget` releases a held key and removes the selection. After Forget or
   replacement with another identity, check `pending_unbond`. Remove that
   identity from the stack and call `confirm_unbond` only on success or
   confirmed absence. A retry never reinstates the old selection.

The [signed P4 trial](../../desktop/firmware/tests/updates/check_shortcuts.mjs)
uses [fixed peers](../../rust/app/product/src/trial/input.rs) and real
device profile storage on disposable flash. The simulator permits test
storage without physical flash protection. The trial neither pairs a
radio nor enables a keyboard on the shipping board. The independent HID
display demo still uses temporary simulated devices.

## Save one player on the simulated P4

The [private player panel](../../rust/app/product/src/board/player.rs)
uses the same [output selection](../../rust/app/profiles/src/devices/output.rs)
as the signed simulator. The isolated live guest uses a simulated peripheral
radio. Physical pairing and delivery still need a board adapter.

### Pair and check a player

Use the [isolated build](#test-keyboard-input-in-the-live-room) and fresh
guest storage. Run the [player check](../../tests/standalone/check_hid_player.mjs)
from the repository root.

```powershell
node tests/standalone/check_hid_player.mjs $env:ESP_EMU_DIR hardware/build-hid-trial/board-merged.bin
```

1. On the puck open **Settings > Network info**, tap the password line,
   then choose **Identity and access > Bluetooth > Phone or Shield**.
2. Choose **Phone** for media or **Shield** for media and navigation.
   The puck is discoverable for up to one minute. The invitation ends
   when a player responds. The original deadline still applies.
3. Check the negotiated prompt. Compare the codes, enter the displayed
   code on the player or check the nearby player if no code is available.
   Only the puck can approve the request. Choose **Save** after the
   encrypted bond is verified. Cancel or timeout leaves no selection.
4. Reopen this panel to check each channel. **Player selected** means
   a choice was restored without a connection. **Disconnected** means
   the live link was lost. **Output blocked** means the link has no
   usable channel. **Player ready** means at least one channel accepted
   a neutral report. Check the individual lines before using a key.
5. To switch players, use **Forget player** and confirm **Forget**.
   Retry Forget if removal fails. The keyboard or clicker stays saved.

### Send keys in the live guest

The [live dial](../../rust/app/controller/src/live/readings.rs) resolves
the receiver input, configured player and any required TV port. Saving a
Bluetooth player selects that transport for routed keys to that player.
A missing channel blocks its keys until a new subscription accepts neutral.
Forget the selection to return routed Shield keys to Android TV Remote.
Other players, explicit handset buttons and receiver volume keep their
existing paths.

- **Phone** accepts Play/Pause, Previous and Next on the confirmed audio
  route, including with the TV off. No track state comes from the key.
- **Shield** has a separate navigation channel. Media needs an awake
  Shield and a foreground app. Separate Play and Pause assignments are
  unavailable on Bluetooth because the report only offers a toggle.
- **Touch and clicker** send a single tap. Local touch takes priority.
  Keyboard shortcuts use the installed assignments. With player navigation
  enabled, hold an arrow on Home or the keypad to repeat after 500 ms,
  then every 180 ms. The [key owner](../../rust/app/product/src/device/bluetooth/keys.rs)
  sends the release only on the original subscription. A source, scene,
  owner, app or connection change ends the hold.
- **Key sent** records delivery to the transport. After an uncertain
  result check the player first. The puck never retries the toggle or
  tries a second transport.

The [delivery check](../../tests/standalone/hid_delivery.mjs) uses the
[Shield fixture](../../tests/standalone/check_shield.mjs) and a loopback
Denon with fresh guest storage. Use a disposable RSA test certificate
and matching key for the simulated Android TV peer.

```powershell
node tests/standalone/check_shield.mjs $env:ESP_EMU_DIR hardware/build-hid-trial/board-merged.bin $cert $key --hid
```

### Control Phone during a receiver outage

In the isolated live guest, save a Phone and check that its media channel
is ready. When the receiver reading is missing or stale, the Home center
offers **Control Phone**. Tap it on the puck. That tap chooses the phone
without sending a media key. A working receiver on another input, standby,
a missing subscription or a saved Shield cannot enable this shortcut.

The remote names the phone, shows Play/Pause, Previous and Next, and
leaves playback and volume unknown. The clicker and installed media
shortcuts can use this destination. Tap **Exit remote** to return to Home.
The puck also exits on a new scene, a changed phone subscription, display
sleep or a fresh receiver reading, even if the receiver reports Phone.
A new outage requires another local choice. Wi-Fi loss alone does not
disconnect either Bluetooth role.

The [recovery check](../../tests/standalone/check_hid_recovery.mjs) uses a
loopback receiver, fresh flash and a four-second display timer. It takes
the guest's own lease down and back up, holds a clicker through display
sleep and injects old callbacks before and after reconnect. It also
checks local removal while the simulated phone remains subscribed.

```powershell
node tests/standalone/check_hid_recovery.mjs $env:ESP_EMU_DIR hardware/build-hid-trial/board-merged.bin
```

### Combined Forget check

On a qualified dual-role board, start with both links working after
wake and Webmin open in a second browser. Hold Next on the clicker and open
**Bluetooth > Keyboard or clicker** on the puck. Check for one skip
and no repeat. Choose **Forget input**. Check the other browser again.
It must neither show the private prompt nor be able to confirm it.
Confirm on the puck and return Home. Press Next, attempt to reconnect
the clicker and press Next again. Neither press should reach the phone.
Tap Play/Pause on the puck and check for one change on the phone.
Check actual bond removal after reboot separately.

### Reconnect requests

The two [retry schedules](../../rust/app/product/src/device/bluetooth/recovery.rs)
run independently. Each requests a link at startup or wake, or half a
second after losing a connection. Subsequent waits are 1, 2, 4 and 8
seconds. The fifth attempt has 16 seconds to finish. Then automatic
requests stop. A fresh trusted connection is still accepted. Waking the
display starts a new budget. A late tick can issue at most one request
per role. In this build the cable reports the requests and the simulated
peers supply the connection events.

Assign increasing, nonzero connection tokens independently for each
role. Never wrap or recycle a token while the room is running. On
suspension release any active key on the original channel, retire both
attachments and clear queued reports. Waking requires a new input neutral
and a successful neutral notification on each output subscription.
Recovery messages contain role, reason and counts only. Display sleep
exercises the firmware boundary. Hardware sleep, wake sources and actual
radio reconnection still need board qualification.

### Player adapter responsibilities

The [room owner](../../rust/app/product/src/device/bluetooth/player.rs)
keeps the selection, current attachment and subscription tokens separate.
Keep identities, approval controls and pairing codes private.

1. Open one `Output` with the real media and optional navigation handles.
   Retain it across connection changes. A restored profile starts with no
   live link, subscription, queued key or active advertising.
2. On a local Phone or Shield choice, call `begin`. Tie its invitation to
   this advertising attempt. Stop advertising when `advertising(now)` becomes
   false, including at 60 seconds. If the stack establishes a trusted
   peripheral link, call `review` with that invitation, a fresh connection
   token and the resolved peer. Stop advertising and show local confirmation.
   Cancel on dismissal, sleep or disconnection of the reviewed peer.
3. On local approval, call `confirm` with the returned prompt and current
   connection details. It rechecks the same token, handle, identity, role,
   encryption and bond before saving. Review shares the original deadline.
   The sealed entry contains only the target, identity kind and address.
   A different target requires explicit Forget first.
4. Use the selected target's [server](../../rust/hid/README.md) with
   freshly checked callbacks. Phone accepts only media. Shield may also
   subscribe to navigation. A neutral report must precede the first key.
   Selection and reconnection alone never imply an observed playback state.
5. Use `review_forget` to request a local confirmation. On approval
   retire the server, releasing held keys only on the original live link.
   Remove the stack bond, then call `forget` with the matching prompt to
   remove the private entry. An already absent bond is safe to retry.
   Report failure and keep replacement blocked until cleanup succeeds.

The [simulator exercise](../../rust/app/product/src/trial/player.rs) uses
synthetic connection facts and captures the actual one-byte notifications
in RAM. Reboot with a clicker and Phone selected, then switch to a keyboard
and Shield, edit public settings from USB and reboot again. Each input loss
must yield just one release. The final reboot requires both roles unselected.
The [SDK event test](tests/extconn/) covers the adapter separately.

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

## Bluedroid board trials

The [release tool](../../hardware/release/README.md#bluetooth-variants) defaults to Bluetooth off. The physical choices expose only the selected pages under **Identity and access > Bluetooth**. They use the P4's local approval, private storage, keyboard and clicker bindings, player selection and reconnect policy. No PC process mediates a key. The emulator callback cable remains exclusive to its own build.

| Option | First hardware checks | Before enabling it for household use |
| --- | --- | --- |
| `--ble input` | HID-01 clicker and KBD-04 keyboard | Scan, approve locally, test a key, save, restart, reconnect and forget. Try a different device with the same name. |
| `--ble output` | HID-03 phone followed by HID-02 Shield | Check the negotiated method, subscription order, a neutral report before the first key, release on disconnect, handle reuse and separate Shield navigation. |
| `--ble dual-experimental` | HID-04 after single roles, then HID-05 and BT-09 | Exercise both connection orders, sleep and Wi-Fi interruptions during a hold. Check audio, input latency, internal heap and Webmin privacy on the actual board. |

### What crosses the SDK boundary

The [station adapter](../../rust/bridge/station.c) starts Waveshare's SDIO transport once on the room task. The transport has process lifetime in esp-extconn 0.3.3. A synchronous Bluetooth startup failure unwinds the initialized host stages and leaves Wi-Fi available. The [native bridge](../../rust/bridge/bluetooth.c) registers GAP once. Its [host](../../rust/bridge/bluetooth/host.h) runs blocking HID discovery on a worker. Its [server](../../rust/bridge/bluetooth/server.h) advertises Media Puck and sends to an explicit server interface, connection and characteristic. Report 1 is media and report 2 is navigation. The private [Rust adapters](../../rust/app/product/src/board/bluedroid.rs) own approval and routing. The SDK header and event tags come from [Rust declarations](../../rust/app/product/src/board/bluedroid/sdk.rs).

Each role has eight callback slots and a monotonically increasing 16-bit attempt token. An overflow, contended callback queue or disconnect retires that attempt. The final retry deadline cancels pending connections and advertising. A player that disables notifications loses the channel immediately, even before the room drains the descriptor write. Exhaustion requires restart. An input advertisement must list HID service 0x1812. Nearby rows have generic labels. For the first trial use one pairing device at a time. The host accepts one report map up to 512 bytes and reports up to 16 bytes with a separate report ID. Unsupported maps and unverified peers cannot operate the dial.

Only the locally approved attempt may adopt a stable identity supplied by an unambiguous stack bond. Restoration requires the saved identity. Unresolved rotating addresses can therefore prevent reconnect. Verify address rotation with each real peer. Numeric comparison goes back to the stack only after local approval. With display-only or Just Works, stack authentication can finish before local approval. A stack bond alone grants no controls. Check abandoned invitations and the stack bond list during physical testing. Forget can require a retry while the SDK finishes asynchronous removal. Confirm actual removal after reboot.

### Repeat the offline build

In the activated board environment, from the repository root, use the following command for an unsigned measurement. Repeat with `off`, `input`, `output` and `dual-experimental`. Record each size before changing roles. Never flash the intermediate image.

~~~powershell
$role = "input"
python -B -c "from hardware.release import build as b; role='$role'; out=b.board_output(None,role); b.build_app(out,'0.1.0','Bluetooth check',ble=role); b.check_config(out); b.check_board_inputs(out,ble=role)"
$out = if ($role -eq "off") { "hardware/build-release" } else { "hardware/build-ble" }
(Get-Item "$out/media_puck.bin").Length
riscv32-esp-elf-size -A "$out/media_puck.elf"
riscv32-esp-elf-nm -C "$out/media_puck.elf" | Select-String "media_ble_|esp_ble_hidh_dev_open|esp_ble_gatts_send_indicate|hid_trial|media_blue_|media_cable|check_board_callbacks"
~~~

ESP32-P4, ESP-IDF 6.1, esp-extconn 0.3.3, release 0.1.0, no HMAC slot or graphics instrumentation. Bytes from the offline builds follow. The signed-update layout pads the unsigned image, so distinct code sizes can occupy the same amount of flash.

| Role | Unsigned app | Extra flash | Flash text | Flash rodata | Static internal RAM | Extra RAM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| off | 4,784,128 | 0 | 3,228,382 | 1,456,868 | 129,780 | 0 |
| input | 5,242,880 | +458,752 | 3,590,480 | 1,541,348 | 141,228 | +11,448 |
| output | 5,242,880 | +458,752 | 3,577,948 | 1,537,796 | 141,628 | +11,848 |
| dual-experimental | 5,242,880 | +458,752 | 3,595,486 | 1,541,716 | 141,716 | +11,936 |

Each trial leaves 1 MiB of the 6 MiB slot before signing. Static internal RAM sums the ELF sections `.iram0.text`, `.iram0.text_end`, `.iram0.data`, `.iram0.bss`, `.dram0.data`, `.dram0.bss` and `.noinit`. Runtime allocations for Bluedroid, discovery, queues and task stacks are additional. The default ELF had Wi-Fi and no Bluetooth or trial entry points. Only the input and dual builds linked the HID host open function. Only the output and dual builds linked the GATT server notification function.

Run the [SDK event probe](#which-host-works-with-the-board-transport) below and the product tests with `cargo test --locked -p puck-product --features hid-trial --lib` from `rust`. The [probe](tests/extconn/main/board.c) compiles the board callbacks against SDK unions and substitutes SDK endpoints for startup failure, teardown, bond resolution, filtering and explicit notification delivery. The [host tests](../../rust/app/product/src/board/bluedroid/callback_tests.rs) drive the Rust adapters through the generated callback boundary. Both tests run without a radio. Neither measures pairing success, actual link security, Wi-Fi coexistence or runtime heap headroom.

## Which host works with the board transport?

HID-03 uses the [board build environment](../../hardware/README.md#build-without-connecting-a-device). The [link test](tests/extconn/main/check.c) keeps the actual Wi-Fi, external controller, HID host and HID device entry points in a P4 ELF. They remain idle. The Bluedroid build also runs a synthetic event check in ESP-EMU. The [test project](tests/extconn/CMakeLists.txt) takes the SDIO settings from Waveshare's `knob_wireless` defaults and uses the already installed board component. It disables dependency downloads and keeps its configuration in the test build directory.

| ESP-IDF 6.1 with esp-extconn 0.3.3 | Result |
| --- | --- |
| Bluedroid, BLE client and server | Linked both HID roles and Wi-Fi. The ELF contains `esp_ble_hidh_init`, `esp_ble_hidd_dev_init`, `esp_bluedroid_attach_hci_driver`, `esp_extconn_trans_bt_init` and `esp_extconn_trans_wifi_init`. |
| NimBLE, BLE central and peripheral | The test entry points compile. The external controller's `src/trans_bt.c` requires `esp_bluedroid_hci.h` and registers Bluedroid callbacks. This configuration fails to compile the transport. |

Start the physical single-player trial with Bluedroid. Keep the earlier NimBLE test for its routing checks. Its notification adapter depends on NimBLE handles. Enabling Bluetooth in the board image alone cannot connect that adapter to this transport.

From the checkout root, after [preparing the board](../../hardware/README.md), use an activated ESP-IDF 6.1 environment with `WAVESHARE_KNOB_DIR` set, the [Rust toolchain](../../rust/README.md) and the emulator. Do not flash this test.

```powershell
$test = "modules/hid_remote/tests/extconn"
cmake -S $test -B build/hid-bluedroid -G Ninja -DPUCK_HID_STACK=bluedroid
cmake --build build/hid-bluedroid --parallel 2
riscv32-esp-elf-nm build/hid-bluedroid/hid_stack.elf | Select-String "esp_ble_hid|esp_bluedroid_attach|esp_extconn_trans"
```

For the offline event check run these commands in the same shell.

~~~powershell
Push-Location build/hid-bluedroid
python -m esptool --chip esp32p4 merge-bin -o board-merged.bin '@flash_args'
Pop-Location
node tests/standalone/check_hid_links.mjs $env:ESP_EMU_DIR build/hid-bluedroid/board-merged.bin bluedroid
~~~

The [adapter](tests/extconn/main/adapter.c) posts SDK input events for an
unrelated device and the selected input to a local ESP-IDF event loop.
The callback supplies the map index and 16-bit Report Reference separately
from the bytes. The [test](../../rust/probes/src/bluedroid.rs) checks both
connection orders. Removing the clicker releases the phone key. Reusing
the player's connection ID while a keyboard arrow is down sends only
neutral to the new subscription. A linker wrapper captures interface,
connection, attribute and one-byte payload at the Bluedroid notification
call. The [subscription check](../../rust/hid/src/output.rs) also feeds
synthetic Bluedroid GATT connect, descriptor write, congestion and
disconnect events through the SDK callback types. A central disconnect
while the player is active has no effect. After a blocked link drains
or the same peer subscribes again, the previous key is invalid. The test
captures neutral, Play/Pause, neutral and neutral. Prepared, offset and
short writes never enable the second report. No HCI packets leave the firmware. The stack's actual device,
identity, security, subscription and connection events still need hardware.
Use the same runner with `nimble` and the separate NimBLE image above
to repeat the earlier checks.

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
