# Waveshare firmware simulator

For real equipment use the [live P4](../../docs/live-room.md). The other modes on this page are isolated exercises. The firmware owns all device commands and Webmin in the live build.

## Isolated virtual room

For the Windows x64 ZIP, [start the guided evening](#guided-evening) without a build.

From source, run `.\run.ps1 -VirtualRoom` from the repository root on Windows. This boots
the live firmware in ESP-EMU with a temporary puck and simulated equipment.
It uses the same [build setup](../../docs/live-room.md) as the normal emulator.
The launcher rebuilds a missing image or one that predates the phone view.

1. Check for **Virtual room** and a temporary workspace at
   `http://127.0.0.1:18444/`. Launching again reopens the same room.
2. On the dial, open **Settings > Network info** and tap the password line.
   Choose **Open Webmin in tab** at `https://127.0.0.1:18445/`. Check the
   [certificate fingerprint](../../docs/live-room.md#identity-and-access)
   before accepting the virtual puck's certificate. Repeat after a reset.
3. Return to the monitor, choose **Load phone** and sign in there with this
   puck's generated password. Use a current Chrome or Edge with partitioned
   cookies. The phone and separate tab have independent sign-ins. If the
   frame is blocked, check the certificate in the tab, then choose **Reload**.
   Allow pairing in Webmin and discover the devices below. The TV prompt
   and Shield code appear in the equipment column. Expand **Pairing and
   recent requests** for the disposable token and activity log.
4. **Restart puck** keeps settings, login identity and USB edits. Sign in
   again after a restart. **Reset puck** asks for confirmation, then starts
   with fresh flash, a new password and a new certificate. Both actions leave
   the simulated equipment running.
5. **Quit media puck** stops the room and removes its temporary directory.
   Named saves survive quitting. Closing the browser alone leaves the room
   running. The normal launcher's
   persistent flash stays separate.

| Simulated equipment | Address | Setup and observations |
| --- | --- | --- |
| Denon and HEOS | `192.0.2.10` | Verify AVR-X3900H. The receiver starts on Media Player. Start a receiver recording with HEOS to observe the matching player. |
| Home Assistant | `192.0.2.12` | Select the discovered HTTP service on port 8123. Allow HTTP only for this isolated rehearsal. Choose **Show Home Assistant token** on the monitor and use that disposable value. Rack and Sofa each have channels A and B. |
| Shield and Cast | `192.0.2.15` | Enter the six-digit hexadecimal code shown on the monitor. A fresh pairing attempt changes it. With the Shield routed, start Cast observation in Webmin. |
| LG TV | `192.0.2.20` | Accept or decline the prompt on the monitor. A saved client key allows the puck to reconnect without another prompt. |

### IR practice

Use a current live ESP-EMU build. From **Room tools > IR practice** in
Webmin, confirm the setup password. This opens a private card on the
round screen. Both screens show the same choices. To start a dial-only
visit, tap the password line under **Network info**, then **Identity and
access > IR practice**. A browser cannot inspect that local visit.

1. For the three fictional profiles, choose **Samples > Demo pack**.
   Select **Identify**. The practice receiver supplies two separate
   Info presses followed by two Menu presses over its encrypted history
   connection. The dial and phone show progress. **Hide** leaves
   the session on the puck. Reopen IR practice with the same unlocked
   browser to resume after a reload.
2. Three fictional profiles tie. Choose **No such key** to record missing
   evidence or **Skip** to leave a question unanswered. Both keep the
   candidates. **Back** undoes the most recent step. Answer **Yes** to
   the Guide question to narrow the list to **1. Luma Arc**. Open it and
   use **Next** to inspect [matching key names](../../docs/ir-library.md#reading-a-match).
   A database profile cannot confirm the model. Previewing it sends nothing.
3. Choose **End**, reopen and select **Samples > Demo pack**. Try
   **By brand > Luma > Luma Arc** without answering questions. Turn
   one step counterclockwise to see Luma Glow. Tap **Back** and turn
   again to switch to Vale. The [knob](../../docs/ir-library.md#browsing-with-the-knob)
   also pages through matched profiles and key names. **Samples > Many
   ties** exercises the narrower search without four new presses.
4. Try **Samples > Unknown** and identify again. **Save Info** takes
   the first observation. Or use **Learn one** even with
   **Samples > No catalog** selected. Use the suggested names on the
   dial or edit both fields in Webmin. Choose **Review**, check the
   remote and button, then **Confirm** or **Cancel**.
5. Use **Back > Library** to find a saved button. **Next** cycles through
   the list. Choose **Edit** to rename in Webmin, replace with a fresh
   receiver observation or delete. Check the affected binding count before
   confirming. The same key name can appear on different remotes. To try
   another source before replacement, select it under **Samples** first.
6. Choose **Test > TV** or **Test > Shield**. Read the button, expected
   Info action, recorder and warning. Check how many bindings a retest
   would disable, including [other names for the same signal](../../docs/ir-library.md#testing-the-same-signal-under-another-name).
   **Test once** records one waveform inside the P4. Select the simulated
   result separately. Only **Worked** offers this recording to the handset
   editor. **End** before answering keeps the outcome unknown.
7. End practice and open **Room tools > Remote layouts**. Select the same
   equipment, **IR only** and **Practice recorder**. Select an eligible
   button such as TV Up. Choose the tested name under **IR command**.
   Try **Undo button edit**, select the name again, then **Save layouts**.
   Press Up on the full remote to exercise the recorder. See
   [routing rules](../../docs/ir-library.md#handset-routing) before
   choosing IP first or changing the target.

The [guide](../../rust/app/product/src/device/infrared/mod.rs) and its
search worker run on the P4. By default the worker reads `ir/index.bin`
from the virtual USB drive mounted at boot. Without it you can still
save one observation. The built-in samples work without USB. Index matches can include
profiles outside those samples. Only the
emulator includes the [fictional receiver](../../rust/clients/ir-history/src/fixture.rs)
and practice recorder. No light is emitted. The session ends
after three minutes or earlier when browser setup expires, locks or
changes owner.
Confirmed [private buttons](../../docs/ir-library.md) survive closing the
guide and reboot with the same virtual flash. End discards pending work.

To run the [learning](../../tests/standalone/check_ir_learning.mjs),
[knob](../../tests/standalone/check_ir_dial.mjs),
[review](../../tests/standalone/check_ir_review.mjs) and
[isolated receiver session](../../docs/ir-library.md#isolated-receiver-session) checks
from the repository root after building the live emulator image, use

~~~powershell
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-live/board-merged.bin --case ir_learning --case ir_dial --case ir_review --case ir_session
~~~

### Guided evening

Extract the whole `Media-Puck-Virtual-Room.zip` to a new local folder.
Double-click **Start Virtual Room.cmd**. Use current Edge or Chrome and
the Windows PowerShell included with Windows. No Node installation, SDK,
account or network connection is needed. Keep the console open and use
**Quit media puck** before launching another room or check.

Under **Equipment**, follow **Guided evening**. Back and Next step only
move the instructions. Make the choices yourself on the dial, in Webmin
and on the simulated remotes. Begin on first launch or use **Save, resume
and share > New room**. Resetting only the puck leaves the remotes and
faults as they were.

1. Sign in and use **Room tools > Pair equipment**. Scan, verify Denon,
   approve LG, pair Shield and use the simulated Home Assistant token
   with Rack A for Plug A and Sofa B for Plug B. Set the example -30 dB
   ceiling in Webmin. Never use this example to choose a real limit.
2. Choose **Scenes > Shield**. Check both plugs and the signal path.
   PCM can skip compression. Use **Watch Cast**, then the Cast **Play**
   and **Pause** keys. Watching reads playback status only. If the
   observer stops, check the app and route again before reopening it.
   Stop watching. Leave Denon on Media Player and select Shield again.
   Repeat after pressing **Power** on the Shield remote and waiting for
   **Wake Shield**. Apply **Stay offline** to Shield and select it once
   more. Look for **Check Shield**. Restore replies, wait for **Wake
   Shield** and press **Power** again. Compare Home with the [two saved
   results](../../docs/live-room.md#run-a-scene) in Webmin.
3. Override Shield with **Disc** on Denon. In **Interruptions and time**,
   apply **Stay offline** to LG TV. Use **Home** on LG and **TV audio**
   on Denon, then restore LG replies. Compare the fresh TV app and eARC
   readings with the diagram. Use the LG remote to put the TV in standby
   before selecting **Phone**. The puck cannot assume TV power control.
4. Restart the puck, sign in and check the ceiling and saved links.
   Stick Rack A and try **All off**. The receiver must stay on. Free the
   outlet and explicitly retry. Both assigned plugs should go off before
   the receiver enters standby.

**Headless check.** Double-click **Check Evening.cmd**. It starts from
blank temporary flash and uses test-only login entropy. The interactive
room always generates a fresh identity. Look for `Evening passed.` or
run `& ".\Check Evening.cmd" --batch` in PowerShell to get the exit code
without pausing. From source use the [standalone runner](#run-one-affected-check)
with `--case evening`. Both modes follow the [same steps](host/evening.mjs).
The [check](../../tests/standalone/check_evening.mjs) sends Webmin forms
and dial gestures, operates the simulated remotes and checks guest reports
against the ordered commands received by the peers. The firmware owns
pairings, saved limits, routing and shutdown decisions. An [anonymous
script](#save-resume-and-share) only replays equipment observations.

**Physical checks remain open.** The simulated lease, service replies,
audio settings and HDMI paths cannot establish real cabling or safe levels
([ROOM-01](../../docs/backlog.md#direct-receiver)), an installed evening
with actual power delays ([SCENE-03](../../docs/backlog.md#safe-scenes)),
all real scene and remote transitions ([ROOM-02](../../docs/backlog.md#sources-and-display))
or a combined board release with the PC off
([RUST-20](../../docs/backlog.md#cutover-and-maintenance)).

### Build the offline ZIP

On the build machine, prepare the normal live image and the locked
`third_party/web` packages. Supply the ESP-EMU 1.5.0 WASM directory
and the official `node-v22.22.0-win-x64.zip` from the Node distribution.
The [builder](package_room.py) checks the Node archive digest, package
versions and firmware profile. Use a fresh build from the same source tree.
Run from the repository root in PowerShell.

```powershell
$emu = (Get-Content build/emulator/emulator.local.json -Raw | ConvertFrom-Json).emulator
python -B -m desktop.firmware.package_room --emulator $emu --node .\node-v22.22.0-win-x64.zip .\Media-Puck-Virtual-Room.zip
```

For release testing, extract to a clean directory outside the checkout,
disconnect from the LAN, then run both launchers separately. Confirm
only the loopback monitor and Webmin are offered. The launchers clear
Node search overrides and restrict PATH to Windows system directories.
The ZIP includes runtime licenses and excludes developer configuration,
saved rooms, Wi-Fi and firewall scripts and the build toolchain.

### Save, resume and share

Open **Save, resume and share** above the signal diagram. Choose **Save**
to keep a private room across launches. Choose **Download script** to
share a rehearsal without sharing the puck.

1. Pair the virtual devices, finish any scene or pending effect and release
   the dial. Choose a short name like `evening-1` and **Save**. Names
   use up to 40 lowercase letters, digits, hyphens and underscores and
   start with a letter or digit. Replacing a save asks for confirmation.
2. Change something on a remote or quit and reopen the virtual room.
   Select the named room and choose **Resume**. Sign in to Webmin again.
   The puck boots from its saved settings with the saved equipment.
   CPU execution, open connections and browser logins start fresh.
   Changes stay temporary until you explicitly save again.
3. **Restart puck** retains the current flash, USB and equipment.
   **Reset puck** resets only the virtual puck. **New room** starts a
   factory puck with fresh equipment and credentials. Neither reset
   overwrites a named save.

The [private store](host/sessions.mjs) is in
`%LOCALAPPDATA%\MediaPuck\VirtualRooms`. Each protected file belongs
to the current Windows account. It contains both guest partitions, the
USB drive, simulator identities and pairings, device and wiring state,
and the rehearsal clock and history. Treat it like a password file.
Quit before removing an unwanted save. The live profile is separate.

Saving waits for the board to pause between batches. Finish pairing and
let delayed replies, reboots and HDMI effects settle first. If you paused
before an effect, step or run to finish it. The store replaces one complete
file at a time. Incomplete temporary files are ignored. A missing part,
different firmware image or fixture version prevents resume. Use the same
build to reopen a save or start a new room after an incompatible update.

#### Check a shared script

Choose **Download script** after the effects settle. Send only the
`virtual-room.json` file. In any matching virtual room on Windows, choose
**Check script** and open the file. The monitor runs the actions at the
recorded virtual times on separate simulated equipment and checks the final
state and HDMI effects. Neither your current room nor a live puck receives
those actions. The normal live monitor rejects session requests.

The [script format](host/script.mjs) starts from stock simulated devices.
It records the fixture version, seed, remote presses, wiring changes,
interruptions and normalized effects of accepted puck commands. It treats
those commands as observations. Use the [P4 check](#run-one-affected-check)
to test firmware decisions. The script excludes account and room names,
network addresses, credentials, USB, flash, recordings, Webmin traffic,
dial coordinates and typed keys. Start a new room for a shorter example
if the 512-action limit is reached. Export refuses a truncated history.

### Compare equipment with the puck

The middle column shows the simulated devices in green. Scroll it to reach
Cast, HEOS and the four outlet channels. Choose **Disc** or **Player**, tap
**Mute** on the receiver, switch TV inputs, pause playback or toggle a plug.
These buttons act like the equipment's own controls. Use Tab and Enter or
Space for keyboard operation. Activity entries distinguish `remote` changes
from `puck` requests.

The **Puck** line comes from the signed-in phone view. It changes after
a subscription or ordinary poll. Webmin reports assigned outlet roles
while the simulated plugs show each physical channel. **No reading** means
there is no usable report, including before pairing. **Stale** marks an
expired observation, a paused watch or an interrupted feed. To try this,
pause the room watch, change an input, then turn the watch back on and wait
for the reports to agree.

Only the isolated guest permits the loopback monitor to embed Webmin.
The phone sends selected readings to that monitor. Equipment controls
remain in the simulator. Normal Webmin still denies framing.

Use only the virtual credentials here. The token hides after 30 seconds or
when the pairing section closes. A new room generates new certificates,
TV key and token. The [room host](host/equipment.mjs) keeps these in memory
outside the puck. Its last 96 activity entries contain service and operation
names, never raw requests, typed text or credentials. Cast and HEOS have
independent listeners. A test can stop and restart either with
`devices.setOnline(name, false)` and `devices.setOnline(name, true)`.

The guest has a local lease, clock, DNS, SSDP and DNS-SD responders. Only
registered simulator ports can reach loopback peers. There is no Wi-Fi
sharing, external DNS or multicast forwarding.

To run the [standalone check](#run-one-affected-check), quit the interactive
virtual room first so its Webmin port is free. The check uses a temporary
Windows profile for the persistent flash comparison.

### Interruptions and time

In the middle column expand **Interruptions and time**. Try this before
pairing anything.

1. Choose **Pause** and wait for **Paused**. Select **Denon**, **Reboot
   for 2 s**, **In 0.5 s** and **Apply**.
2. Choose **Next event**. The receiver goes offline and the next event
   shows when it will return. Step again. Its address and identity survive.
3. With no event pending, choose **+1 s** to execute another second.
   Choose **Run** to resume normal pacing. Webmin needs a running puck.

The [clock](host/rehearsal.mjs) counts executed P4 time. A step removes
the host pacing sleeps, runs the usual five-millisecond batches and
yields to network I/O. It stops at a batch boundary. It never sets the
guest clock ahead or completes a retry for the firmware. A step has a
30-second wall-clock watchdog. A busy PC can run slower than real time.
Host TCP timers, browser sessions and the monitor keep running while
paused. A long pause can require reloading the phone. Restarting the
puck resumes normal speed and keeps the room and its scheduled effects.

| Effect | What to expect |
| --- | --- |
| Slow replies | Each returning TCP chunk waits 500 to 600 guest ms according to the seed and service. This includes TLS setup. |
| Silence | Accept bytes and withhold responses. Restore replies to close the stalled streams and let clients reconnect. |
| Disconnect once / Stay offline | Cut the current streams only, or also withdraw routes and advertisements until restored. |
| Reboot / Replace identity | Lose service for two guest seconds. Replacement also changes the receiver model, HEOS player ID, HA token, TV key, Shield pairing or Cast session. TLS services alternate between two disposable certificates each. Check for a new pairing prompt. |
| Change address | Move the whole box, including both receiver services or all Shield ports. DNS and discovery follow. Apply again to return. The puck retains its own address and saved destinations. |
| Drop Wi-Fi | Cut Webmin and equipment streams, block new routes and suppress DNS and discovery. The monitor stays connected. Restore Wi-Fi to allow reconnects. This models loss of connectivity, without radio events or DHCP negotiation. |
| Lose next write reply | Denon or Home Assistant applies the next control and closes the connection before acknowledging it. Reads cannot consume this one-shot effect. Disarm it separately. |
| Stick / Free outlet | Home Assistant acknowledges writes but holds the selected channel at its current state. A manual change remains possible. Only one channel sticks at a time. |

The paired Shield sends a heartbeat every ten seconds of room time.
Use **Silence** to withhold those messages and exercise the puck's
connection timeout. Pausing the room also pauses the heartbeat.

Up to 16 operator effects can be scheduled. Equal times retain insertion
order. HDMI effects and delayed bytes can become the next event before
a scheduled interruption. **Room history** shows the seed and the last
128 actions with guest milliseconds, including accepted puck commands. The local snapshot includes initial
fixture state and the last 96 accepted commands separately from polling.
It excludes setup secrets, key contents and Webmin request bodies.
The seed affects fixture delays only. It never supplies pairing entropy.

For a shutdown check, assign Plug A to Rack A and Plug B to Sofa B, turn
on Rack A, leave Sofa B off and put the TV in standby. Stick Rack A and
choose **All off** on the puck. The receiver must stay on while the outlet
still reads on. Free the outlet before another attempt. The
[guest replay](../../tests/standalone/rehearse.mjs) also checks a lost
volume reply and a source change between touch and release. It compares
ordered writes and final states, excluding timing jitter and background
polls. A failing cut prints its own initial conditions and action trace.
Use the [standalone checks](#run-one-affected-check) below.

### Rehearse HDMI wiring

In **Signal path**, open **Wiring and HDMI effects**. The diagram follows
the simulated connections, including the selected receiver input, even
when the TV has no picture. The audio line ends at the receiver. Mute
and level remain visible on its panel. Real wiring and timings need
confirmation in the room.

| Layout | HDMI 1 | HDMI 2 | Default return |
| --- | --- | --- | --- |
| Shield via receiver | Denon with Disc (BD) and Shield (Player) | Roku | eARC on HDMI 1 |
| Shield direct to TV | Shield | Denon with Disc (BD) and Roku (Cable) | ARC on HDMI 2 |

Switching layouts changes the connections and default return mode while
leaving device selections alone. Unwired inputs have no video source.
Choose **TV audio** on Denon for the return path from a built-in app or
direct player. Disable return audio to rehearse a missing link. **Phone**
uses Bluetooth and can play with the TV off. Assign **Disc supply** to a
plug channel to see what happens when it loses power. The other outlets
remain independent. The disc player starts on continuous power.

Linked power and input following start disabled. Each power checkbox
controls one direction for wake and standby. The Shield link follows its
physical connection. Enable TV to receiver and receiver to Shield in the
first layout, then turn off the TV. **Signal changes** should show the
remote action followed by two HDMI effects under the same number.
Each simulated hop takes 200 ms. Enable both reverse links to try waking
the chain from Shield. Each device participates once per cascade.

To compare with a Webmin route recording, pair the TV and receiver, start
recording and enable receiver input following. Choose **Home** on the TV
and wait for its app to appear in Webmin. Choose **Disc**, then **Player**,
waiting for each puck reading. Both sources should reach HDMI 1. A newer
source choice supersedes any pending selection. The picture setting
affects HDMI video independently of audio. Try a two-second delay or
no picture and mark what you see in Webmin. The monitor never submits
screen observations or runs scene steps for you.

The last 32 signal changes show peer time, cause number, origin and
changed value. Compare their order with the equipment request log and
the Webmin download. Their clocks start at different times. Run
`python -B -m desktop.firmware.tests.standalone --case wiring` to
step the [wiring tests](../../tests/standalone/check_wiring.mjs)
without an emulator or wall-clock delays.

## Offline room

Open `build\Media-puck-board.html` in Edge or Chrome, or run `.\run.ps1 -Firmware` from the repository root. The [ESP-EMU 1.5.0](https://github.com/espressif/esp-emulator/releases/tag/v1.5.0) engine, board model and firmware travel together in one offline file. An existing file opens without a compiler, server or attached device. The launcher builds it only when missing.

## Try it

1. Wait for **Running offline**. Watch the remaining time count down, then tap the middle to pause the sample movie. Scroll over the screen, drag the rim, press Up or Down, or click - and +. Watch the direction pin and pulse count. **Equipment** shows the command and the subsequent receiver report.
2. Choose **Scenes > Phone**. Tap the center and then the right side quickly. The phone stays paused and the next sample title appears. Choose **Scenes > Roku** and check that the video format replaces the title. Turn the knob in Scenes to return to Home and see the new volume.
3. Tap **Scenes > Settings** at the bottom twice. Drag up three rows or turn nine steps counterclockwise and tap **Switches > Plug A**. Tap **Link outlet > #2 Media rack > Confirm link**. Tap the linked outlet to select a different one or choose **Unlink outlet** and confirm. Turn two more steps and tap **Shield** to see the required action and delay. Tap **Back** three times. Settings should still be scrolled and **Equipment** should have no new commands. Drag the list back to the top. Demo outlet links last for this boot.
4. Return to Scenes. Try **All off** and select **Roku** during the delay. The scene worker changes its goal. Open **Serial** for the boot and UART logs. Draft downloads stay out of both logs. Each log retains 200 lines.
5. **Pause** on the board monitor freezes the processor. Queue a tap or turn, then use **+125 ms** to advance the chip or **Resume** to continue. **Restart** reboots the P4 with its current flash contents. Board time, equipment timestamps, screen idle and playback advance together. A slow computer can take longer than one second to run one second of board time.
6. The screen blanks after a minute without input. For a quicker test, change **Settings > Screen off** to **15 s**. Return to Home. A tap on the dark screen only wakes it. A turn wakes it and applies the adjustment once the receiver reports its volume. The monitor displays a wake hint when the panel sends a black frame.

For a [quiet Shield trial](../../docs/switch-subscenes.md#try-a-scene-draft), select **New scene > Shield** in Switches. Remove **Audio on** from **After route** and add **Audio off** to **Before**. Leave the editor and use **Resume draft** to check the changes. Open **Review draft**.

- **Save draft JSON** sends one [scene object](../../docs/switch-subscenes.md#save-a-scene-object) to the monitor. Click **Download draft JSON** under the dial before restarting. The link holds the last export until you save again, restart or reload. Saving leaves all four tiles alone.
- **Try draft** runs it. Only the trial adds commands to **Equipment**. Restart clears the draft.

The room is simulated in firmware. The board keeps running with a blank screen. Physical sleep and wake sources still need testing on the puck. The missing radio coprocessor causes SDIO retries and a wireless timeout in Serial. The UI continues to run. This mode has no live equipment connections. Use the [native Windows app](../README.md) for local settings, IR browsing and the separate live readers. The [RAM test image](../../src/tests/esp_idf/README.md) also provides deterministic replay and isolated retry trials.

## Boot history

Open **Boots** in any board simulator. The newest of the last 12 boots is at the top. Each entry follows the ROM reset report through the bootloader and app startup. Hover for the ROM boot mode. A signed app adds its slot, build ID and confirmation result when it reaches the local checks. Use **Serial** for the underlying messages. **Clear** affects only the selected log.

| Action | What to check |
| --- | --- |
| **Restart** | The emulator requests a software system reset (`SW_SYS_RESET`). An app requesting its own restart can report `SW_CPU_RESET`. |
| **Power cycle** | The board model drives EN low and releases it. The ROM reports `POWERON`. Try pausing the board, queuing a turn, then cycling power. The new boot starts with zero pulses. |
| Reload the browser tab | Start again with the embedded flash image and an empty history. |

Both reset controls preserve the current virtual flash and discard queued input. EN models a chip reset. It does not reproduce a falling supply voltage, battery behavior or a partly programmed flash cell. The standard room demo resets its equipment as well. The signed simulator keeps the equipment state as described below.

## Restart during shutdown

Run `.\run.ps1 -Firmware -Ota` and choose **Open dial**. The same [room controls](monitor/room.js) appear after you stop live screen sharing. To get back to setup, choose **Restart**.

1. Select **Switch test > Plug B > Stuck on > Apply**. Click **Remote -2 dB**.
2. On the dial, tap **Scenes > All off**. Wait for Plug A to read Off while Plug B stays On. Click **Power cycle** while the puck is still waiting.
3. Choose **Open dial**. The two plug readings and changed volume should return. The puck has no shutdown to retry. In **Equipment** check that no standby command appears.
4. Set Plug B to **Normal** and click **Apply**. Choose **Scenes > Shield**. Only Plug A needs turning on. Reload the browser tab to reset the whole trial.

The [firmware fixture](../../rust/app/product/src/trial/memory.rs) sends only changed equipment records over the simulated UART. The [host](emulator/room_memory.mjs) keeps the last complete record in memory across a software reset or EN pulse. It supplies the record before the next initial poll. The [same Rust mock](../../rust/app/sim/src/equipment.rs) owns device behavior. Settings and approved edits stay in virtual flash.

The record covers receiver and TV power, receiver input, observed TV source, actual volume and mute, audio settings, HDMI-CEC behavior and switch states and faults by role ID. The configured initial scene seeds a fresh room. A restart leaves these devices as observed, even after a change to the wheel. Player clocks and network tests restart. Unfinished device writes, pending turns, cached readings, scene requests, retry counters and approvals are discarded. This is a snapshot between boots. It does not advance a player or complete a delayed device write while the P4 is down.

## Try network failures

In the signed simulator use **Open dial** for the room tests and **LAN admin** for the address tests. Times below use the emulated P4 clock.

| Try | What to watch |
| --- | --- |
| **Rejoin in 3 s** | The puck loses its address. Open Scenes or Settings during the delay. Readings go to Unknown. **Remote -2 dB** still changes the receiver. The next turn after reconnection starts from the fresh level. |
| **Disconnect HA** | Switch readings become Unknown while direct volume still works. Try **All off** with the default room. The receiver waits for fresh outlet confirmations. Choose **Restore HA** during the wait or retry after timeout. |
| **Network test > Lose IP address** while sharing | The P4 closes HTTPS and returns to the local dial. Use **Rejoin in 3 s**. Rejoining leaves Webmin closed. |
| **Network test > Change subnet** | The station moves from `192.0.2.161/27` to `192.0.2.65/27` on the same SSID. Access closes. Reopening LAN admin locally starts another trial on the configured test network. |

The ESP-EMU 1.5.0 package includes `www/sdio-bridge.js`. It relays SDIO commands and replies, interrupts and a reset pin between two emulators. Its `hosted-demo.html` pairs a P4 ESP-Hosted host with a C5 running companion firmware. This board build uses `esp-extconn` on SDIO slot 1 with enable GPIO 54. The simulator package supplies no matching Waveshare companion image. The [station fixture](../../rust/app/product/src/trial/host.rs) substitutes the station interface, SSID and IPv4 lease at the existing Webmin boundary. HTTPS still runs on loopback. Room tests use the in-firmware receiver and switch models. Real association, DHCP, BLE coexistence and recovery timing need board measurements.

## Wake the display

In the signed simulator choose **Open dial**, tap the middle to pause and wait for the screen to go black. The default is 60 seconds. For a shorter test, set `dark_after_seconds` to `5` in [USB drive > Edit settings > display.jsonc](#usb-wheel-settings) before opening the dial.

- Click **PWR** beside the dial. Playback stays paused. Pressing PWR while lit resets the idle timer. **Power cycle** reboots the puck.
- Let the display blank again. Tap the middle once. The screen wakes and stays paused.
- While dark, click **Remote -2 dB**, then turn down one step. In **Equipment**, look for a fresh Denon reading followed by a single 0.5 dB adjustment.
- Setup and update screens stay lit. The [wake test](tests/updates/check_wake.mjs) injects PWR during a USB transfer and checks that the offer still requires a decision.

The simulator draws a black frame and keeps the P4 running. In an isolated ESP-IDF 6.1 probe on ESP-EMU 1.5.0, the awake P4 read GPIO 2 correctly. With a 150 ms timer and low-level GPIO wake enabled, `esp_light_sleep_start()` never returned. Leaving the pin high or pulling it low after 50 ms both produced an MWDT1 reset after about 0.9 s. [Board trials](../../docs/backlog.md#physical-puck) still need to establish sleep modes, power use and wake latency.

## USB wheel settings

Run `.\run.ps1 -Firmware -Ota` or open `build\Media-puck-updates.html`. The P4 prepares one FAT drive. It reads each file back from the volume for the simulator editor. The editable copies show the current configuration, including display choices saved on the dial. The read-only wheel templates come from the [factory wheel](../../src/defaults/README.md). The Home Assistant template follows your current switch roles.

| Editable file | Read-only template | What to change |
| --- | --- | --- |
| `display.jsonc` | `display.template.jsonc` | Timers, playback clock, visibility and the dial and webmin theme |
| `pages/<name>.jsonc` | `pages/<name>.template.jsonc` | [Button actions](../../modules/page_config/README.md), scene tiles, Settings sections and menus |
| `pages/setup/<name>.jsonc` | `pages/setup/<name>.template.jsonc` | [Local setup buttons](../../src/defaults/README.md#maintenance-buttons), including review and recovery |
| `scenes.jsonc` | `scenes.template.jsonc` | Scene order, labels, playback, routing and sound |
| `room.jsonc` | `room.template.jsonc` | Startup scene, simulated volume limits, retries, switch groups, delays and handset choices |
| `home_assistant.jsonc` | `home_assistant.template.jsonc` | [Home Assistant](#enroll-home-assistant) HTTPS server and switch assignments, with a separate token entry |

1. Tap **USB drive** on the puck, then **Edit settings** on the virtual PC. Pick a file. For an easy first change, set `accent` in `display.jsonc` to `"#FFB566"`.
2. Edit directly or choose **View template > Copy to live file**. The copy replaces that file's draft. Edit it further or save it unchanged to restore that file. **Open .jsonc...** loads a local copy into the selected live draft. **Download** saves the currently displayed text to your PC.
3. Switch between files to make related edits together. [Home](../../src/defaults/README.md#edit-one-page) is `pages/home.jsonc`. Edit `pages/scenes.jsonc` for the picker layout. Save Home Assistant separately. For example, when renaming the initial scene's ID, update both `scenes.jsonc` and `demo.initial_scene` in `room.jsonc`.
4. Choose **Save files > Eject drive**. Check the changed groups on the dial. **Apply** saves one validated wheel in private flash and restarts the P4. **Cancel**, a rejected edit or a restart before approval keeps the old wheel. Comment-only changes to wheel settings need no approval. Changing a selected handset file triggers review even if only its comments changed.
5. Reopen the drive to check the saved values or choose **Open dial**. **Restart** retains virtual flash. Reloading the browser tab creates a fresh board. On the local dial, **Scenes > Settings > Restore defaults** resets the wheel and setup layouts and [replaces the editable files for all stock remotes](../../docs/full-remotes.md#restore-all-factory-handsets). Wi-Fi, Home Assistant pairing and private handset folders stay saved.

Use UTF-8 JSON with `//` or `/* ... */` comments and no trailing commas. Each file can occupy up to 8 KiB. The compact wheel, including customized setup pages, must fit in 16 KiB. The next connection regenerates the files from active and factory values, with standard comments and formatting. Use **Download** to keep custom notes or save a draft before ejecting. A missing or damaged template is repaired at the next handoff. Home Assistant assignments appear only in the account file. The portable wheel files exclude assignments, credentials and personal IR captures.

To try the [stock handsets](../../docs/full-remotes.md#handsets-on-the-p4-usb-drive), open `room.jsonc`, choose a remote such as the Panasonic DP-UB420 and select **Use in draft**. For a custom remote choose **Open pair...** and select `profile.jsonc` and `face.svg` together. Use full lines for `//` comments in the imported profile. Choose the remote before adding inline comments to the room. The virtual PC copies both files to `remotes/<id>/` when you save, replacing any previous files there.

Eject and confirm on the dial to install. For an existing selection, edits to just the map or drawing also trigger review. Cancel keeps the installation intact and leaves the source edits on the drive. After restart, reopen `room.jsonc` to check the saved selection. To try a rejection, change the Panasonic revision to `31` and eject again. The update simulator and the live emulator have independent flash. Use the live room for interactive handset control.

The [file adapter](../../rust/app/config/src/files.rs) uses the existing wheel, page, theme and switch validators. The [P4 store](../../rust/app/storage/src/wheel.rs) also reads display preferences from earlier builds. A USB save captures the complete public configuration, so later firmware defaults stay available through the templates. The [drive fixture](../../rust/app/product/src/device/usb/volume.rs) uses ESP-IDF FatFs with a simulated USB host. Explorer and a physical cable still need a board test.

## USB Wi-Fi setup

Run `.\run.ps1 -Firmware -Ota` or open `build\Media-puck-updates.html`. Use made-up credentials in the simulator. It runs real P4 code with a virtual USB host and no radio.

1. Tap **USB drive** on the dial. The same 10 MiB volume holds `wifi_password_entry.json` and accepts firmware images.
2. Click **Edit Wi-Fi** on the virtual PC. Enter a test network and password in the blank JSON, choose **Fill sample** or use **Open .json...** to load a test copy. **Download blank** saves the empty [template](../../modules/wifi_settings/wifi_password_entry.template.json) to your PC.
3. Choose **Save file**, then **Eject drive**. The P4 reads that named file and replaces its contents with the blank template. Compare the proposed network name and clock source on the dial. Leave the optional `time_server` blank for DHCP. **Save Wi-Fi** stores the [encrypted password](../../modules/wifi_settings/README.md#saved-settings) in private storage. **Cancel** keeps the previous network.
4. Use **Restart** to check the saved configuration. The Activity log shows `OTA WiFi restored` when the puck can unlock it. Open **USB drive > Edit Wi-Fi** again to check the empty fields. Reloading the browser tab creates a fresh virtual puck.

An untouched template leaves Wi-Fi alone. A Wi-Fi edit takes priority over any `.bin` left on the drive. For a firmware update, use **USB drive** again and copy the app. The simulator reads only `wifi_password_entry.json` for Wi-Fi. It never changes the source file selected on your PC.

The test administrator trusts `Puck test network`. Importing a different name closes that route until you restore the [sample](../../wifi.example.json). The radio and the PC cable are simulated. Saving a file cannot verify that a real access point would accept its password.

## Signed firmware updates

For the running room, follow the [signed live test](../../docs/firmware-updates.md#signed-live-test).
It exercises the normal Webmin login, two local approvals, real HTTPS
requests, reboot and rollback on disposable virtual flash. The USB and
temporary LAN exercises below run in a separate maintenance build.

The [setup and review buttons](../../src/defaults/README.md#maintenance-buttons) are built into this firmware. The [settings check](tests/updates/check_settings.mjs) damages a page record in virtual flash, boots into setup and reapplies the public settings over USB. The [update check](tests/updates/check_ota.mjs) exercises local review, including a tap at the install position while viewing details.

Open `build\Media-puck-updates.html` or run `.\run.ps1 -Firmware -Ota`. The signed P4 application boots from `ota_0` at 1.0.0. The simulator includes four signed apps. Keep these files off physical boards.

1. Tap **USB tool** on the dial. On the virtual PC select **Rebuild 1.0.0** and press **Send file**. Both sides show 1.0.0 with different build IDs. Sending **Trial 1.0.0** to this fresh board produces **Already installed**.
2. Check the proposed build time, channel and summary. Turn clockwise or tap **Details** for the file size, SHA-256 and compatibility information. Turn back or press **Back**. Try **Trial 9999.9999.9999** to check the longest version on the round display.
3. Choose **Cancel** or **Verify & install** on the dial. The comparison is provisional. After signature verification, watch the P4 reboot from the other slot and confirm the new build after local checks. Compare the running build ID. **Restart** boots from the same virtual flash. Reloading the HTML starts over.
4. Try the other paths with **Trial 1.1.0**, then send 1.0.0 to try a downgrade. **Save .bin** downloads the selected file. **Choose a .bin...** reads a local file on your PC. Each simulator build signs its four files with one disposable key. Use files from the same build.
5. **Open dial** starts the simulated room. Save a display setting, restart and check it survives both installation and rollback.

| Dial | Virtual PC | What runs on the P4 |
| --- | --- | --- |
| LAN admin | Sign in, then Upload | The ESP-IDF HTTPS server accepts one authorized upload on loopback. HTTP 202 carries the pending comparison. No port opens on the PC or LAN. |
| USB tool | Send file | The Rust parser handles split espp frames in both directions. The tool gets a pending review frame. A successful FINISH reply waits for approval and signature verification. |
| USB drive | Copy to drive, then Eject drive | The simulated PC writes to the same FAT volume as the [Wi-Fi template](#usb-wi-fi-setup). With no Wi-Fi or wheel edit, the P4 scans for one `.bin` on eject, measures it and reads it again during installation. The board monitor shows the local review over serial. The drive has no return channel after eject. |

**Rehearse a failure.** Select the test condition before sending. The available conditions follow the method selected on the dial.

- **Power cut at 50% of app write** pulses EN after the first progress report at or above halfway. LAN admin and USB tool stream to the inactive slot before review. For USB drive, eject and tap **Verify & install** first. Copying to FAT alone never triggers this fault. Check **Boots** for the same running slot after restart.
- **Power cut before confirmation** lets the new app start, then pulses EN while its first boot is pending. The bootloader rolls back to the previous slot. Compare the two entries in **Boots**.
- **No touch controller on first boot** makes the simulated CST9217 stop acknowledging I2C requests for the new app's first boot. Approve the install. The Waveshare driver fails during initialization, before the app can confirm itself. Look for **Touch missing** in **Boots** and the driver error in **Serial**. Touch returns on the next reset. Tap **USB tool** again to check the old app works.
- **Damaged image** changes a byte before transfer so verification fails. Try **Disconnect** during transfer or **Power cycle** during a write.
- **Lose HTTPS reply** triggers one authenticated status check. **Network down after upload** leaves the comparison on the dial only. [Try the access checks](#temporary-lan-administration).
- **Short transfer** declares 16 extra bytes. **Corrupt USB frame** damages one DATA frame. Both stop before installation. Select **Lose final USB reply** and approve an update. The installer can succeed even when the PC misses the answer. Compare the build ID reported by the board monitor before retrying.
- **USB drive full** fills the test volume before the copy. The dial should show **Drive full**. The virtual PC frees the space after the failed write. Return to the menu, choose **USB drive** again and retry with **Normal transfer**. For a separate test, press **Disconnect** while the progress bar is moving. A partial file should never open a review on restart.
- **Two .bin files** makes the choice ambiguous. **Changed sector after review** changes what the P4 reads after approval. The second digest must match the reviewed file.

[The virtual PC](emulator/ota_host.mjs) supplies file bytes through ESP-EMU's read-only SDMMC model. [The installer](../../modules/firmware_update/README.md) runs on the P4. The test uses loopback HTTPS with public example certificates, in-memory USB endpoints and simulated drive ownership. A physical board is needed to verify real network access, browser login, cable behavior, Windows drivers, write caching and transfer timing.

## Temporary LAN administration

The virtual PC uses the [same styles as webmin](../../modules/local_admin/README.md#display-theme). Its appearance follows the booted dial, including after an upgrade or rollback. To try the [amber palette](../../display.example.json), open [USB drive > Edit settings](#usb-wheel-settings) and replace `theme` in `display.jsonc` with the example's `display.theme` object. Apply it and reopen LAN admin. The package includes the font. The private admin file contains no appearance settings.

1. Tap **LAN admin** on the dial. The P4 opens HTTPS for up to one hour. [Compare the server certificate](#compare-the-server-certificate) before signing in. **Turn off** closes access during setup.
2. Choose **Type a test password** on the virtual PC. Try a made-up password and watch the countdown. After the wait, enter `TEST2-TRJAL-ABCD3-45678` and choose **Sign in**. The **Admin PC | test account** shortcut supplies the same public password. Never enter a real password here. Choose one operation per sign-in. You can [edit the display](#edit-the-display-in-webmin), [change page buttons](#edit-buttons-in-webmin), [edit scenes](#edit-scenes-in-webmin), [edit the room](#edit-room-in-webmin) or upload firmware.
3. To try firmware, select **Trial 1.1.0**, choose **Lose HTTPS reply** and press **Upload**. Look for one staging operation in Serial followed by `OTA HTTPS status 200`. The PC recovers both build IDs without resending the file. The listener closes before the dial asks for approval.
4. Check the versions and choose **Cancel** or **Verify & install** on the dial. Open LAN admin again for each new attempt.

| Try | Expected result |
| --- | --- |
| Select a guest before signing in | The P4 denies access. Switch back to the admin PC to continue. |
| Enter a wrong password repeatedly | The dial and Sign in button show waits of 1, 2, 4, 8 and then 10 seconds. Reopening cannot skip the wait. |
| Choose **Network test > Change Wi-Fi** before or after sign-in | The P4 closes the listener and discards the session. Reopening restores the test network. |
| Choose **Skip to last 5 s** before or after sign-in | The simulated clock advances. At zero access closes even if the PC signed in. |
| Upload with **Wrong origin**, **Omit session** or **Omit upload grant** | The P4 rejects the request before writing. |
| Upload with **Reuse upload grant** | The original offer stays on the dial. The second request gets HTTP 403. |
| Choose **Network down after upload** | The PC cannot check status. Review the pending file on the dial. |

The [virtual PC](../../rust/app/product/src/trial/portal/browser.rs) and [HTTPS server](../../rust/app/product/src/admin/mod.rs) run inside ESP-EMU. Typed test passwords travel via the emulated SD bus. The simulator uses a [public test login](../../rust/app/product/src/board/cable.rs). Guest addresses and network changes are simulated. The trial never connects to your router or reads [private webmin settings](../../modules/local_admin/README.md#private-settings).

## Compare the server certificate

1. In the signed simulator, tap **LAN admin > Certificate** on the round screen. The puck shows its HTTPS address and the SHA-256 fingerprint of its server certificate.
2. Expand **View server certificate** on the virtual PC. Compare all four rows. If any group differs or the certificate is unavailable, choose **Turn off** on the puck and leave the password field empty.
3. Choose **Back** on the puck to return to sign-in. The admin window and any login cooldown keep counting down during inspection. Try **Network test > Change Wi-Fi** or **Skip to last 5 s** with the certificate visible. The listener closes and the puck returns to Setup & updates.

The virtual PC reads the public example certificate from a verified TLS connection inside ESP-EMU. Its address is internal to that emulated chip. The comparison rehearses the workflow with a shared test key. A physical puck still needs a unique certificate and private key. On a real PC, compare the fingerprint in the browser's own certificate viewer.

## Edit the display in webmin

1. In the [signed simulator](#signed-firmware-updates), tap **LAN admin**. Leave the virtual PC on **Admin PC | test account** and select **Sign in > Edit display**.
2. Set **Screen off** to 90 seconds, turn on **Elapsed time** or pick an **Accent** color. Change the [available times](../../modules/page_config/README.md#timer-choices) separately in **Edit buttons > Settings**. **Edit JSON** shows the whole display object, including font sizes, button radius and progress height. **Show form** keeps changes to those extra fields.
3. Select **Review on puck**. For a validation example, set screen off to 90 seconds and deep sleep to one minute. The puck will reject that combination. Correct the timers and try again in the same session.
4. Once the dial shows **Apply settings?**, LAN admin has closed. **Cancel** discards the change. **Apply** saves the wheel and restarts the puck. Reopen LAN admin or [USB drive > Edit settings](#usb-wheel-settings) to check the saved values.

For [display settings](../../modules/local_admin/web/display_editor.js), the [shared editor](../../modules/local_admin/web/settings_editor.js) sends only the display object. In JSON view, omit the outer `"display"` key. The P4 uses the [USB validator](../../rust/app/config/src/files.rs). A rejected or unchanged submission keeps your draft and leaves the session open. To restore the original display, copy `display.template.jsonc` to the live file in USB drive. Restart keeps saved settings in virtual flash. Reloading the browser tab starts a fresh simulation.

## Watch the running dial

1. Tap **LAN admin** on the round screen and select **Sign in** on the virtual PC. Use the preset Admin PC test account.
2. On the round screen, choose **View only** to watch the dial or **Allow control** to operate it from Webmin. Either choice closes the editor and replaces setup for this session. The virtual PC connects automatically. On a wide screen the panel and the SVG appear side by side.
3. In control mode tap the center of the SVG to pause playback. Drag the ribbed rim clockwise or counterclockwise. Keep going across multiple revolutions. The accent mark follows your pointer. Scroll over the rim or focus it and use the arrow keys to turn one step. The mouse wheel over the screen scrolls a long menu without turning the rim. On pages without a scrollable menu it turns the knob. Try **Scenes > Settings** and drag a list up to reveal **Switches**. The Settings rows follow your finger. Webmin sends the final displacement on release, even if your finger is outside the screen. Only a drag starting on the rim turns the knob. Fast spins follow the same volume limits as local knob turns.
4. Try a local knob turn while holding a browser gesture. The puck gives local input priority and drops the stale gesture. Display saves, reset confirmation, outlet link confirmation and draft saves or discard confirmations require the puck.
5. Tap **Stop** on the indicator at the top of the puck or choose **Stop sharing** on the virtual PC. The listener closes and the dial keeps running. **Network test > Change Wi-Fi** and **Skip to last 5 s** exercise forced disconnects. Use **Restart** to return to setup.

The P4 sends [the current page](../../rust/app/controller/src/view/vectors.rs) through [authenticated HTTPS](../../modules/local_admin/README.md#live-view). The client waits 250 ms between reads and skips unchanged frames. Quick transitions may be skipped. [The live check](tests/updates/check_live.mjs) checks both local and remote inputs, stale gestures, local priority, confirmation refusal and closure. This test uses loopback and simulated equipment. The physical release has its own [room Webmin](../../docs/live-room.md).

## Preview the dial as SVG

In the update simulator, choose **LAN admin > Sign in > Preview dial**. Select Home, [Favorites](../../modules/page_config/README.md#favorites), Scenes, Keypad, Settings or [Network](../../modules/page_config/README.md#network-info). This build previews Network while waiting for a station reading. The [live firmware](../../docs/live-room.md#find-webmin-and-identify-the-build) supplies Wi-Fi and Webmin status. Swipe inside Settings or turn the rim to browse the saved rows. Previewing leaves the session available for an edit or firmware upload. To see a saved change, approve it on the dial, wait for restart and open a new session.

Choose **Edit display**, **Edit buttons** or **Edit scenes**, change a field or the JSON and select **Preview draft**. Try toggling elapsed time or swapping the top two Scenes tiles. The preview opens on the page being edited. After further changes, choose **Preview draft** again to refresh it. If validation fails, the last preview stays visible. **Cancel** discards the edit and reloads the saved preview. **Review on puck** still requires approval on the dial.

Both previews use playback data captured at startup. The tabs show each layout even if its shortcut is hidden. The puck still displays the setup menu during administration. Previewing cannot operate equipment or save settings.

The [P4 drawing adapter](../../rust/app/controller/src/view/vectors.rs) runs the same page drawing functions as the LVGL display. Authenticated `GET /api/dial` supplies lists of drawing commands. Both webmin and the virtual PC use the [SVG renderer](../../modules/local_admin/web/dial_svg.js). The firmware fits the text. The browser uses the dial's Montserrat and LVGL symbol artwork. Font metrics and antialiasing can differ slightly. Use the simulated panel to check the actual pixels.

## Edit buttons in webmin

1. In the [signed simulator](#signed-firmware-updates), tap **LAN admin**. Use the **Admin PC | test account** and choose **Sign in > Edit buttons**.
2. On **Home**, select **Bottom** and choose **Move to > Top**. Scenes moves up and Mute takes its old position. Keep a Scenes button on the ring. **Clear button** removes an optional tap.
3. On **Scenes**, choose **2 | Shield** for the top left tile. With factory settings, Blu-ray moves to the top right. These numbers follow the saved scene order. For a [fixed layout](../../modules/page_config/README.md#scene-picker), choose **Fixed | Shield (shield)** and **Fixed | Blu-ray (disc)**. Moving a tile leaves the equipment and shortcuts unchanged.
4. Use **Keypad** to swap or hide the nine circle actions and choose the transport button. Set Done to Home or Back on puck. Use **Edit JSON** to move or resize [keypad controls](../../modules/page_config/README.md#player-keypad). Under **Settings**, move or hide sections and display rows. Keep at least one of each. Under [Menus](../../modules/page_config/README.md#settings-and-generated-menus), choose Select item or View only, then Back or Close for each list.
5. **Edit JSON** shows the [page definitions](../../modules/page_config/README.md#buttons) for all tabs together. **Show form** returns to the controls. A saved catalog IR button is available by label on the ring. Moving it keeps the complete reference. The simulator only previews IR.
6. Choose **Review on puck**. The P4 checks the pages as a group. You can correct rejected changes in the same session. On the dial, check that **pages** is listed and choose **Apply**. After restart, choose **Open dial** and tap the new Scenes position.

For four extra buttons, choose **Home > Right > On puck > Favorites**. Set the title and actions in **Favorites**, then choose **Preview draft > Favorites**. See the [Movie controls example](../../modules/page_config/README.md#favorites) for a keyboard shortcut and the equivalent USB files.

To try [scene-specific Home buttons](../../docs/json-controls.md#change-home-buttons-by-scene), select **Shield** under **Home for** and set **Right** to a Denon compression level. Choose **Preview draft** and compare **Home / shield** with **Home**. The change applies only to Shield. Use **By device > Use default Home** to remove the override.

To try [equipment buttons](../../modules/page_config/README.md#equipment-buttons), choose **By device > Denon > Dynamic Compression > Medium**, then **Bind to > Right**. Tap **Left** and choose **Denon > Dynamic Compression > Off**. Type `Movie` in **Label**. **Preview draft** shows both labels. Previewing sends nothing. **Restore defaults > Home** puts the original Home buttons in the draft without undoing your edits on other pages. Pairings and scenes stay in place.

After applying, choose **Open dial** with the simulated Shield playing. Tap **Medium** twice and look for one compression write and a confirmation in the output log. Tap **Movie** to request Off. The simulated receiver works with Home Assistant disconnected. Selecting a scene again applies that scene's saved audio preferences.

To put all supported levels on one button, choose **Right > Denon > Dynamic Compression > Choose on tap**. Apply the pages and choose **Open dial**. Tap **DRC**, turn the wheel or drag up to reveal **Auto**, then tap **Back**. Check that the output log has no volume or compression command. Reopen **DRC**, tap **Medium** and look for one write and confirmation. Repeating the selection should report that Medium is already set.

Try **Edit JSON** and change `settings.list.height` to `54`, then choose **Preview draft > Settings**. Four shorter rows now fit between y = 125 and y = 341. Touch and drag use the same positions after applying the change. See [readouts and list layout](../../modules/page_config/README.md#readouts-and-list-layout) to move or hide a status field.

The [live firmware](../../docs/live-room.md#use-the-dial) uses the same picker. Open **Room tools > Edit buttons**. **Apply buttons** saves directly to the working USB folder.

One approval saves the complete layout, including [Scenes geometry](../../modules/page_config/README.md#scene-picker) and [Modes](../../modules/page_config/README.md#special-modes). **Cancel** on the dial discards them all. Choose **Restore defaults > All pages and shortcuts** to reset the entire layout, then review and apply. To restore a single page or menu, choose it by name in the form. For a USB reset of just Home, use [USB drive > Edit settings](#usb-wheel-settings) and copy `pages/home.template.jsonc` to `pages/home.jsonc`. Scene definitions remain in `scenes.jsonc`.

## Enroll Home Assistant

Run `.\run.ps1 -Firmware -Ota`. **Use only the built-in test credentials.** The virtual HA server listens on loopback. Enrollment only reads the list of switches and lights. [Test HA links](#run-scenes-with-the-saved-ha-links) enables switch actions on that server for one dial session. Webmin and USB read and update one account. You can start with either.

### Using USB

1. Choose **USB drive > Edit settings > home_assistant.jsonc**. **Fill HA sample** fills both the [server and switch assignments](../../docs/examples/home_assistant.example.jsonc) and `home_assistant_token_entry.json`. Pick the latter in the file list to see the test credential.
2. Choose **Save files > Eject drive**. The P4 restores the [blank token form](../../modules/ha_enrollment/home_assistant_token_entry.template.json) before checking the edit. Verify the server and links on the dial, then tap **Apply**.
3. After reboot, choose **LAN admin > Sign in > Home Assistant > Check saved links**. The sample starts with Plug A on and Plug B off. Changes approved in Webmin appear the next time you open the drive.

Leave the token entry blank to change assignments on the same server. To change servers, supply a new token with the edit. A blank `entity_id` unlinks that role. To remove the account locally, copy `home_assistant.template.jsonc` over the live file, eject and choose **Forget**. Revoke the token separately in HA.

### Using Webmin

1. Tap **LAN admin** on the dial. On the virtual PC choose **Sign in > Home Assistant**.
2. Choose **Find Home Assistant**, then **Cinema**. The [P4 firmware](../../modules/ha_discovery/README.md) searches the virtual network. Only selecting a result fills the address. Try these options in the list beside the search button and search again.
   - **One HTTPS server** offers Cinema at `https://192.0.2.163:8444`.
   - **HTTPS and HTTP servers** also shows Workshop. Its HTTP address is disabled because the firmware requires HTTPS.
   - **No replies** leaves manual entry available. Enter Cinema's address above to continue. A new search preserves typed and saved addresses.
   - Choose **Cancel** during a search to close the form. To test a lost connection, choose **Network test > Lose IP address** while searching. Reopen LAN admin on the dial to begin again.
3. Choose **Valid test token > Find switches and lights**. Both Media rack entries have the same name. Use their full IDs `switch.rack_left` and `switch.rack_right`. Check that the unavailable cabinet cannot be chosen. Selecting the same switch twice disables review.
4. Assign the outlets to **Plug A** and **Plug B**. Choose **Review on puck**. Check the server and role assignments on the dial. **Cancel** discards the proposal. **Apply** saves the encrypted token and links, then reboots. These assignments replace the entire active mapping.
5. After restart, choose **LAN admin > Sign in > Home Assistant > Check saved links**. The P4 reads the saved switches and lights once. Compare each label and entity ID with the outlet you intended. Initially `switch.rack_left` is on and `switch.rack_right` is off. Check again to refresh. The snapshot ignores unsaved edits and leaves the dial in its ordinary mode.
6. To change assignments, choose **Reuse saved token > Find switches and lights**. **Rejected test token** tests an authorization failure without changing the saved record. To remove the saved account, choose **Forget on puck > Review on puck > Forget**.
7. Use **Restart** or **Power cycle** to keep the virtual flash. Reloading the browser tab discards it. The ordinary room keeps its own simulated switches until you choose **Test HA links**.

See [the account module](../../modules/ha_enrollment/README.md) for credential scope, HTTPS requirements and what remains before deployment.

## Test a lamp button

1. In **Edit room > Edit JSON**, add the [lamp role](../../docs/button-actions.md#bind-a-lamp) under `switches`. Review and apply. Leave the factory sub-scenes unchanged.
2. Open **LAN admin > Sign in > Home Assistant**. Use **Valid test token > Find switches and lights**. Link Reading lamp to `light.ceiling` and leave the two plugs assigned as desired. Review and apply.
3. In **Edit buttons**, put **Home Assistant > Power > Reading lamp > On** on the right and **Off** on the left. The lamp can appear unavailable in setup. Apply the buttons and choose **Open dial > Test HA links** after restart.
4. Wait for the lamp to show Off. Choose **Drop HA reply** and tap the right button twice. The log should show a single write, a confirming read and then an already-set result. The left button turns the lamp off.
5. To try another device, reopen setup and choose **Reuse saved token**. Change only the lamp assignment to `switch.reading_lamp`. After restart, choose **Test HA links** again. The same buttons now operate that switch.

## Test a lighting scene

1. In **Edit room > Edit JSON**, add [the lighting_scenes member](../../docs/button-actions.md#bind-a-lighting-scene) alongside `switches`. Review and apply.
2. Under **LAN admin > Sign in > Home Assistant**, choose **Valid test token > Find switches, lights and scenes**. Select `scene.movie_lights` for **Movie lights** and keep the plug links. Check the ID on the dial, then apply.
3. Use **Edit buttons > Home > Right > Home Assistant > Activate lighting scene > Movie lights**. Label it `Lights`, review and apply. After restart choose **Open dial > Test HA links**.
4. Choose **Drop HA reply**, then tap **Lights**. The simulated preset turns the ceiling light off. Look for `uncertain. No retry` in the equipment log. Wait a few seconds and tap again. This separate request should say `accepted`. The receiver and plug readings stay unchanged.

## Run scenes with the saved HA links

1. [Enroll through USB or Webmin](#enroll-home-assistant) using the test account. For this example use **Fill HA sample** on USB. After **Apply** and reboot, tap **Open dial**. Click **Test HA links** beside the network controls. The test stays on this P4's loopback network.
2. Wait for **Plug A On** and **Plug B Off**. Both outlets have the same friendly name. The role assignments select the left and right entities. A role without a link stays Unknown.
3. Click **Drop HA reply** and tap **Scenes > Shield**. The server turns on Plug B and closes the socket. In **Equipment**, look for a single Plug B command, then a new read confirming On. Choose **Scenes > Roku**. Both outlets stay on.
4. Click **Delay HA state** and choose **Scenes > All off**. The next switch changes immediately, but its first read still reports On. Watch **Equipment** for a read retry and one Off command per plug. Both outlets must report Off before the three-second wait starts. The P4 checks both again before Denon standby.
5. For a failure test, disconnect HA before selecting All off. Restore HA during the wait or retry after timeout.
6. With the receiver on, choose **Reject test token**. The next request gets a 401. The session stops, readings clear and direct volume still works. **Restart** ends this simulated rejection. Use **LAN admin > Sign in > Home Assistant** to check, replace or forget the account.

The test server remembers the states of three switches and one light across resets independently of the ordinary room. **Restart** returns to ordinary switches and keeps the approved settings. Select **Test HA links** again to resume testing. Reloading the browser tab clears both sets of equipment and the test account.

The [P4 trial](../../rust/app/product/src/trial/assistant.rs) runs HTTPS off the display task. The existing scene worker decides which switches to request, which steps are required, when to retry and when to abandon a scene. The observer and the Denon, TV and playback models are unchanged. Switch faults from the ordinary **Switch test** menu are disabled during the HTTPS test.

## Edit scenes in webmin

1. Open **LAN admin > Sign in > Edit scenes** in the [signed simulator](#signed-firmware-updates). Choose **Shield**, rename the tile to **Cinema**, and try **Medium** compression. Leave the receiver on when a scene specifies a receiver input or audio options. **Check LG input ID** optionally waits for an [exact TV port](../../docs/json-controls.md#check-the-lg-input). Clear the field to skip the check.
2. Under **Before setup** and **After routing**, use **+ Add group** to append or select **Remove this group** in a row. For a quiet scene, add **Audio off** before setup and remove **Audio on** after routing. A guarded switch still needs confirmed receiver power before turning on. Choose **Preview draft**. The Scenes page shows the new label. Changing **Player** also changes the icon. The preview uses the startup playback snapshot and sends no equipment commands.
3. **Edit JSON** shows the full scene array. Use it to add or remove scenes, change their order or edit the ordered group IDs. Keep one to four unique IDs and retain the startup ID from `room.jsonc`. Numbered tiles follow positions in this array. Fixed tiles, Home and shortcuts keep their scene IDs. Use [Edit buttons](#edit-buttons-in-webmin) to resolve missing or duplicate tile targets before reordering.
4. **Review on puck** submits the whole list. On the puck, check that **scenes** is listed, then choose **Apply** or **Cancel**. After restart, the button editor uses the saved labels and the USB drive exposes the same list in `scenes.jsonc`.

## Edit room in webmin

1. In the [signed simulator](#signed-firmware-updates), choose **LAN admin > Sign in > Edit room**. The startup list follows the saved scene names and also offers **All off**. Startup and the half-decibel volume limits apply to the simulator.
2. Set **Total attempts** to 4 for one initial attempt and up to three retries. Try changing **Audio on** to 2200 ms and **Audio off** to 1800 ms. The first delay starts when the receiver is on. The second gives the switches time to turn off before receiver power changes. These controls follow your existing sub-scenes and receiver guard.
3. **Edit JSON** shows the public contents of `room.jsonc`. Use it to change groups or switch targets. Keep Home Assistant credentials and entity assignments separate. Changing a switch label leaves its role and assignments intact.
4. Choose **Check draft**. For a rejection, set both volume limits to the same number. Fix the range and check again. This validates the room against your saved scenes and buttons without running a scene or saving to flash.
5. Choose **Review on puck** and check that the dial lists **room**. Choose **Cancel** to discard or **Apply** to save and restart. Open **USB drive** to compare `room.jsonc` with the unchanged `room.template.jsonc`. Reloading the browser tab resets the simulator flash.

## Serial recovery rehearsal

Run `.\run.ps1 -Firmware -Ota`. For a visible change, install 1.1.0 first. To check persistence, choose **Open dial**, [save a display setting](#save-display-settings) and choose **Restart**. On the Setup & updates menu, expand **Serial recovery rehearsal** beneath the file controls.

1. Choose **Damage running app**. The simulator erases the first sector of the active app and cycles EN. The bootloader tries the other slot. With 1.1.0 installed over 1.0.0, **Boots** should show 1.0.0 running again and the rejected slot. If the other slot was empty, continue at step 3.
2. Choose **Damage both apps**. Both headers are erased. Watch **Boots** for the two rejected slots and **Serial** for `No bootable app partitions`. The dark screen is expected.
3. **Restore from serial package** writes the bootloader, partition table, initial slot data and original signed 1.0.0 app into the existing virtual flash. Compare the running build ID and check the saved setting.
4. **Restart** uses the repaired flash. Reloading the HTML discards the whole trial.

This models the flash writes listed in `flash_args`. The browser uses the simulator's own matching files. The [factory test](../../hardware/release/README.md#rehearse-without-a-signing-key) uses the separate signed board ZIP. ESP-EMU 1.5.0 still reported `SPI_FAST_FLASH_BOOT` when we drove the board's BOOT input (GPIO 35) low across EN release and restarted the P4. The simulator therefore models the writes directly. The serial bridge, USB driver, ROM download handshake and physical flash timing still need a board test.

The [USB uploader test](usb/README.md) runs a separate Python client against the same P4 receiver. It uses a virtual cable and is part of `build.ps1 -Ota -Check`. The standalone HTML needs no Python process.

## Save display settings

1. Open **Scenes > Settings**. Change the playback clock or one of the two timers. The volume ring, audio format and video format switches also belong to this group.
2. Scroll to **Save display**. Wait for **Display saved** and the matching entry in **Equipment**. Edits take effect immediately. Save writes the six choices to [P4 flash](../../rust/app/storage/src/wheel.rs) or updates the active [USB wheel](#usb-wheel-settings).
3. Press **Restart** on the monitor and reopen Settings. The saved values return even if you made more changes without saving. The firmware starts the simulated room from its initial state.
4. Choose **Restore defaults** and confirm. Restart again to check the values from the embedded JSON. A custom preview returns to the values compiled into that preview.

Flash lasts for the open tab. Reloading or reopening the HTML starts from the packaged image. The simulator keeps no browser copy of the preferences. The read-only Denon test and the separate RAM fixture have no Save button.

## Change the simulated room

These controls work on the standard board monitor and on preview wheels. The P4 reports which controls are available. The browser sends events to the simulated equipment over UART. You still operate the dial through touch and the knob. The read-only Denon build has separate controls.

Read the row above **Equipment** to see what the puck knows. **Denon** shows the receiver input or power state. **LG TV** reports power only. **Player** can show **Waiting** between the input change and the first player report. **Receiver audio** shows the listening mode and any available compression and Dynamic Volume settings. A dash means the dial has no audio summary to show, for example while switching scenes.

Each configured switch has its own reading. **Unknown** means feedback is missing. **Stale** means the last report is too old, including when shutdown needs a newer sample after the guard interval. You can watch the [blocked shutdown](#rehearse-a-blocked-shutdown) below to compare a command with the actual response.

| Control | Try it with the factory wheel |
| --- | --- |
| **Disconnect** | The dial forgets its pending goal and readings. Try **Next input** and **Remote -2 dB** while disconnected. Home stays unknown until **Reconnect**. The puck then follows Roku at -34 dB without selecting a scene. |
| **Next input** | The handheld cycles through the distinct inputs in the wheel. The previous player's clock and formats clear while the new player reports. |
| **Remote -2 dB** | The handheld changes the receiver directly. For a wake test, wait until the panel blanks, lower the volume, then turn down one step. The dial checks the new level first. |
| **Drop reply** | Turn one step. The simulated receiver accepts the change and loses its response. Extra turns during the wait are discarded on timeout. After 1.2 seconds the dial reads the level again. Check for one send in **Equipment**. |
| **Switch test** | Choose a switch, select its behavior and click **Apply**. The test affects the current room until you choose **Normal**, replace it with another test, or restart. Wheels with no switches hide this control. |
| **HDMI-CEC off** | Choose [how the Denon follows TV power](#try-hdmi-cec). The default leaves them independent. |

### Try HDMI-CEC

Choose a mode in the monitor, then use the dial to start a scene. The selector changes the simulated wiring without sending a power command. **Restart** returns it to **HDMI-CEC off**.

1. Start on Shield. Choose **CEC standby** and tap **Scenes > Phone**. Look for `Protected switches off` and the three-second countdown before TV standby. In **Equipment**, `Observed Denon off via HDMI-CEC` shows the effect of the TV command. The puck then sends one Denon wake, selects Bluetooth and waits before restoring the plugs.
2. Tap **Scenes > All off**. Once the room is off, choose **CEC on + off** and tap **Shield**. This time `Observed Denon on via HDMI-CEC` follows TV power on. There should be no `Sent Denon on`.
3. To block the first transition, start on Shield with **CEC standby** and use **Switch test > Plug B > Stuck on > Apply**. Select **Phone**. After the last retry, look for `Linked TV standby blocked`. Switch back to **Normal**, click **Apply** and select **Phone** again.

The selector is available when the room is connected and the scene is ready. A failed scene keeps its original behavior until you retry or choose a new scene. Disconnecting during a write leaves the old behavior in effect until the equipment reports back. The [native app and planner](../../README.md#rehearse-tv-power-over-hdmi-cec) use the same model. Actual HDMI-CEC behavior still needs a room test.

### Rehearse a blocked shutdown

1. Open **Switch test**. Choose **Plug B > Stuck on > Apply**. Tap **Scenes > All off**.
2. Check that Plug A shows **Off** and Plug B stays **On**. Watch **Equipment** for the first write, **Write retry 1/2** and **Write retry 2/2**. With the factory four-second timeout, the worker stops after about twelve seconds of board time. The dial names the switch and offers **Retry off**. The Denon stays on.
3. Choose **Normal > Apply**. There is no automatic retry. Tap **Retry off** in the center. The worker requests the remaining change, waits for both outlets to report off and checks again after the three-second guard. You can also choose another scene.

To try **Cancel**, start All off with Plug B stuck on and tap the center before the timeout. The puck stops the remaining steps. Plug A can stay off if its request already went out. Choose **Normal > Apply** and select **Shield** to restore the listening setup.

**Slow response** delays a switch write by two seconds. **No reading** reports an unknown state. **Frozen reading** holds the previous value and timestamp until the reading expires. **Stuck on** puts the outlet on and ignores subsequent writes. These tests change only simulated equipment. None of the controls contact Home Assistant.

## Preview one wheel

Use [one example file](../../docs/examples/shield-presets.json) in both simulators. From the repo root with the [build tools](#build-and-check) set up, run either command.

```powershell
.\build\Release\puck.exe --config .\docs\examples\shield-presets.json
.\desktop\firmware\build.ps1 -Preview .\docs\examples\shield-presets.json
```

The second command builds `hardware\build-preview` and writes **`build\Media-puck-preview.html`**. Open it in Chrome or Edge. Each preview replaces that file. The factory image, read-only receiver build and local Windows settings stay separate. A preview embeds the selected wheel at build time. Rebuild after editing its JSON.

Pause Shield on Home. Open **Scenes** and try the two top tiles. Compare the switch and receiver readings above **Equipment**.

| Preset | Simulated plugs | Denon compression |
| --- | --- | --- |
| Late night | Both off | High |
| Cinema | Both on after the receiver guard | Off |

Both keep the same movie, formats and position. The preset label appears below the formats when setup finishes. A message such as a pending volume change takes its place temporarily. Select **Blu-ray**, then return to **Late night**. The Shield movie stays paused. The fourth tile is empty.

Use a version 4 wheel or a folder containing the [four defaults](../../src/defaults/README.md). The compiler reads only that input. It omits Home Assistant links and connection settings. Labels and custom receiver input names become part of the firmware, so check them before sharing it. The scripted `-Check` gestures expect the stock layout.

### Try the player keypad

The [two-source example](../../docs/examples/shield-keypad.json) puts the keypad at the top of Home. From the repo root, use the first command for the board preview or the second for Windows.

```powershell
.\desktop\firmware\build.ps1 -Preview .\docs\examples\shield-keypad.json
.\build\Release\puck.exe --config .\docs\examples\shield-keypad.json
```

Open `build\Media-puck-preview.html` after the firmware build. Tap **Player keypad**, then try the arrows and OK. The Equipment log shows simulated key presses. The two upper corners skip backward and forward. Play/Pause changes sample playback and the knob adjusts the simulated receiver volume.

Tap **Back** or **Home** in the lower corners to send a simulated player command. Tap **Done** above the arrows to leave the keypad. Pick **Scenes > Blu-ray** anywhere on the left half of the ring. The keypad shortcut dims even after playback starts. Pick **Scenes > Shield** on the right half to enable it again. Shield comes first in the file. [Fixed tile IDs](../../docs/json-controls.md#split-the-dial-between-two-scenes) determine the two positions. The [corner bindings](../../modules/page_config/README.md#player-keypad) can move without changing how the dial detects the active source.

### Try IR buttons

Use the [IR example](../../ir-buttons.example.json) to check the layout and the command you picked. Run either command from the repo root. Open `build\Media-puck-preview.html` after the firmware build.

```powershell
.\desktop\firmware\build.ps1 -Preview .\ir-buttons.example.json
.\build\Release\puck.exe --config .\ir-buttons.example.json
```

Tap **AVR info** at the top or **Menu** on the left. The log shows the Home position, OpenInfrared revision prefix, profile and key. **Sample** on the right uses a synthetic recording. It logs only the position and **Private frame**. Every preview says **No signal sent**. The notice clears after 3.5 seconds, another button or a turn. The bottom button still opens Scenes.

The firmware contains the displayed labels and public references. It omits the recorded carrier and timings. Use the [IR resolver](../../modules/closet_ir/README.md#make-or-check-a-dial-button) with the original JSON to check a key against the database. A preview needs neither the database nor a transmitter.

## Bluetooth media keys

Open `build\Media-puck-hid.html` in Edge or Chrome, or run `.\run.ps1 -Firmware -HidDemo`. The P4 handles the pairing screens and routes keys. The buttons beneath the puck stand in for a phone, Shield, clicker and network. Everything runs locally with no audio or radio. **Restart** clears the simulated pairings.

1. Tap **Phone** on the dial, then **Choose puck** below it. Compare both codes and tap **Codes match**. Try **Wrong code** first to see a failed exchange. Setup expires after 60 seconds of board time.
2. Tap **Clicker > Media clicker**. **Volume +** leaves the test open. **Previous** binds that physical key to Play/Pause without sending it to the player. Change the action later in **Scenes > Settings > Clicker**.
3. Open **Player**. Tap the center or choose **Clicker tap**. Check **Equipment** for one press and one release. Turn the knob to adjust the simulated Denon. Playback and formats come from the player model. HID reports carry only button events.
4. Try **Hold key > Drop LAN > Release**. The receiver readings disappear and a clicker tap does nothing. Tap **Connect Phone** if needed, then **Control Phone**. The next tap sends a key. **Exit remote**, a phone disconnect or **Restore LAN** ends this direct route.
5. With the LAN back, open **Scenes > Settings** and pair **Shield**. Return to **Player** and hold the clicker. Tap **Scenes > Shield**, wait for the receiver input to change and choose **Release**. The held key belonged to Phone. Only a new tap reaches Shield.

The [native Windows demo](../../README.md#try-bluetooth-media-keys-offline) and this image use the same [Rust controller](../../rust/app/sim/src/hid.rs), [clicker decoder](../../rust/hid/src/lib.rs) and room. This checks both directions of key routing with simulated peers. Actual BLE connections, bonding and simultaneous radio roles still need [hardware trials](../../docs/backlog.md#bluetooth-media-keys).

### Virtual keyboard

In the updates demo, choose **Open dial > Scenes > Settings**. Scroll to **Shortcuts > Add shortcut**. Tap **Listen**, then click **Ctrl**, **1** and **Release all** on the virtual keyboard. Select **Denon > Compression Medium** and **Save shortcut**. Return Home and hold Ctrl for the guide. Press **1** to try the action and check the output log. The same keyboard works while sharing the dial in Webmin.

See [keyboard shortcuts](../../docs/keyboard-shortcuts.md) for manual selection, conflicts and value lists. The factory list is empty. **Use PC keys** only listens while the button has focus.

In the Bluetooth demo, choose **Player** to leave setup and pick **Scenes > Shield**. In **Virtual keyboard**, try the arrows, Enter, Esc and Home. The **Navigation** row shows the destination. Turn on **Hold keys**, press **Right**, switch to Roku, then choose **Repeat report**. The log should show one Shield command. Choose **Release all** and press Right again for a single Roku IR entry. Try **Next receiver input** to simulate a handheld change. **Open keypad** sends the same set of commands by touch. **Done** at the top returns to the dial.

To try **Bluetooth**, pair Shield as in step 5 above. When the Navigation row reads **Shield / Bluetooth**, hold an arrow. The P4 repeats it after half a second. Look for **report 2** in Equipment. Each tap ends in a zero byte. **Drop Shield > Link Shield** stops a hold. Release the key and press again.

Choose **Drop Denon** to lose the receiver alone, or **Drop LAN** for a full outage. At the top of the dial tap **Control Shield**. This opens the keypad without sending a command. Use the keyboard or touch the keypad. **Done** ends direct control. Restoring the receiver or LAN also clears it. See [direct Bluetooth](../../docs/player-navigation.md#direct-bluetooth-in-the-p4-demo) for the test sequence.

**Off** disables plain keyboard navigation. The touch keypad still works. You can also test shortcut recognition on the initial pairing screen.

1. Click **Ctrl**, **Comma**, then **1**. Expect two shortcuts. Click **Release all**. Try **1** alone and the counter stays put.
2. Choose **Bitmap / ID 3** to switch from the six-key array to a different report map. With **Hold keys** enabled, press **Right Ctrl** and **1**. **Repeat report** must leave the count at one.
3. **Disconnect** and **Reconnect** while still holding both. The count resets. Release all keys before pressing again. Changing the layout also starts a fresh input connection.
4. **Use PC keys** listens for keyboard input only while that button has focus. Try Ctrl + Comma, then Tab away to stop. Use the virtual buttons for combinations your browser reserves.

The [virtual peer](monitor/keyboard.js) sends a report ID and bytes over the simulated UART. The P4 selects the corresponding [example map](../../rust/hid/src/sample.rs) and runs the [keyboard decoder and matcher](../../rust/hid/src/lib.rs). The result appears in the panel. The shortcut counter ignores unmodified keys. See [player navigation](../../docs/player-navigation.md) for the separate live Shield controls.

## Live P4 with network access

[Set up Media Puck](../../docs/live-room.md) for live control or run this test first.

```powershell
.\desktop\firmware\build.ps1 -LiveRoom -Check
```

The [test runner](tests/standalone.py) boots the actual live image on isolated
virtual stations. The fixtures check Webmin, discovery, USB, paired device
identities, connection loss, switch feedback and the receiver's write guard.
The production [emulator host](host/main.mjs) only supplies peripherals, the
local display, flash, file access and network transport. It never translates
button commands. Closing a browser tab leaves the emulator running. To stop
it, select **Quit media puck** on the local display.

For [service restarts and saved addresses](../../docs/network-recovery.md#repeating-the-checks),
run the same test module with `--outages`. It uses temporary flash and
loopback endpoints. The checks interrupt HEOS at startup and during
playback, replace the server at a saved address, withhold replies and
restart each service. The normal emulator receives a lease at boot.
The separate [recovery image](../../docs/network-recovery.md#all-six-clients-during-two-lease-interruptions)
can also change a lease while running, fail listener starts and check
HTTPS with temporary trust and a simulated time source. Neither image
qualifies the external Wi-Fi radio.

### Run one affected check

From the repository root, list cases with Python 3.11 or newer. Use Node.js
22 or newer with the [project dependencies](../../third_party/README.md)
for JavaScript checks. Use the ESP-IDF Python environment for temporary
TLS identities. The virtual cable needs loopback access. No household
service, saved credentials or physical board is required.

~~~powershell
$runner = "desktop.firmware.tests.standalone"
python -B -m $runner --list
python -B -m $runner --outages --list
python -B -m $runner --case usb
python -B -m $runner --case wiring --case rehearsal --case sessions  # Windows, no ESP-EMU
python -B -m $runner --outages --case transport
~~~

USB snapshots, wiring, rehearsal, sessions and the virtual cable run on the host. For other
cases use an installed ESP-EMU tree and an existing merged image. Build
an ordinary one with `.\desktop\firmware\build.ps1 -LiveRoom` if needed.
Rebuild when the firmware or its packed assets change. Running the test
module alone never rebuilds, signs or flashes hardware.

~~~powershell
$live = "hardware/build-live/board-merged.bin"
python -B -m $runner $env:ESP_EMU_DIR $live --case virtual  # Windows only
python -B -m $runner $env:ESP_EMU_DIR $live --case evening  # Windows, guided evening
python -B -m $runner $env:ESP_EMU_DIR $live --case receiver
python -B -m $runner $env:ESP_EMU_DIR $live --case receiver_power
python -B -m $runner $env:ESP_EMU_DIR $live --case pairing
python -B -m $runner $env:ESP_EMU_DIR $live --case keyboard
python -B -m $runner $env:ESP_EMU_DIR $live --case shield --case view
python -B -m $runner $env:ESP_EMU_DIR $live --outages --case identity
~~~

The [pairing case](../../tests/standalone/check_pairing.mjs) uses temporary
LG and Android TV identities. It reopens a room with a saved LG key, cancels
a Shield code request and submits a delayed response during a fresh prompt.
It then boots with the Shield unavailable and a different LG input. The test
checks the Webmin status rows from the firmware before and after the Shield
returns with a new foreground app. Only the simulated peers change their
input and app. See the [physical comparison](../../docs/live-room.md#confirm-lg-and-shield-pairing)
for what still needs an observer.

The `keyboard` case pairs a synthetic Shield, selects an active search
field and compares one Webmin edit with the
[Android TV reference encoding](https://github.com/tronikos/androidtvremote2/blob/v0.3.3/src/androidtvremote2/remote.py#L172-L195).
It also changes the field, input and scene during receiver checks.
See the [phone trial](../../docs/live-room.md#type-a-short-search-on-shield).

Use exact names. Multiple selections run once each in suite order. An
empty, unknown or incompatible selection fails before any case runs.
Omit `--case` for the entire selected suite. The same script, arguments
and timeout apply in either mode. The runner creates only the temporary
peer identities needed and removes them even if an assertion fails.

| Suite flag | Image and scope |
| --- | --- |
| None | Ordinary live image. `host` is available on Windows only. |
| `--outages` | Ordinary image with [interruptions and replacement peers](../../docs/network-recovery.md#repeating-the-checks). `shield` here exercises outages. |
| `--combined` | Ordinary image with four peers and two viewers. Add `--dial` for lighter reads. |
| `--timing` | A [timing image](../../docs/benchmarks.md#equipment-and-contention). Can also be used with `--combined`. |
| `--recovery hardware/build-recovery/fixtures` | [Recovery image](../../docs/network-recovery.md#all-six-clients-during-two-lease-interruptions). `https` needs matching certificates. `shield` exercises lease loss. [`webmin-access`](../../docs/network-recovery.md#webmin-login-after-a-network-change) checks the local password and times sign-in. [`lease-heap`](../../docs/endurance.md#six-lease-check) isolates repeated Webmin allocations. [`receiver-heap`](../../docs/network-recovery.md#receiver-poll-memory-and-latency) measures Denon polls and a timeout. [recovery-report](../../docs/network-recovery.md#collect-a-report-from-a-phone) checks outage evidence after signing in again. |
| `--updates` | [Signed live trial](../../docs/firmware-updates.md#signed-live-test) with the signed samples beside the image. Select `firmware` for the complete approval, install and rollback sequence. |
| `--endurance cut` | [Force a receiver POST interruption](../../docs/endurance.md#ordered-interruptions) on the second cycle of the recovery image. |
| `--endurance smoke` | [Recovery image on one boot](../../docs/endurance.md#single-boot-p4-trial). Each endurance run saves a [summary and numeric samples](../../docs/endurance.md#run-records). Longer presets require an explicit choice. |

The runner prints the merged image SHA-256 and infers its profile from
the app descriptor, update metadata and compiled features. This cannot
prove it matches the current source. Compare the digest with your build
record. Host seconds include fixture creation and the Node process.
Guest times printed by individual checks cover the named operations.
A failed case stops the suite and returns a nonzero exit status.

### Choose the shortest check

Run Cargo from `rust` with the [pinned toolchain](../../rust/README.md).
Run other commands from the repository root. Use CTest with an existing
configured desktop build directory in `$build`.

| Change | Start with | Guest case if integration changed |
| --- | --- | --- |
| Room policy and stale Cast observations | `cargo test --locked -p puck-policy --lib room::tests` | `shield` for an app change during playback |
| Denon protocol and reconnect | `cargo test --locked -p denon-client --lib` | `receiver` for a lost reply and fresh readback |
| Dial navigation | `cargo test --locked -p puck-controller -p puck-sim --test scene_review --test settings settings_from_` | `view` for packed controls and touch |
| Webmin updates | `node modules/local_admin/tests/check_dashboard.mjs` and `node modules/local_admin/tests/check_feed.mjs` | `view` for the installed scripts |
| Storage and power loss | `cargo test --locked -p puck-storage --test activation soak` | `activation` for firmware storage |
| Firmware approval | `cargo test --locked -p puck-update --test update` | `--updates --case firmware` with the signed trial |
| SDK boundary | `ctest --test-dir $build -C Release -R '^sdk_headers$' --no-tests=error --output-on-failure` | `panel` for input or `--recovery hardware/build-recovery/fixtures --case provision` for network setup |
| Test selection itself | `python -B -m unittest discover -s tests/tools -p test_standalone.py` | One affected case |

Check the number of matching Rust tests. A mistyped Cargo filter can
select zero tests. When the packages are warm, running both small suites
together is often as fast as filtering a single test.

~~~powershell
cargo test --locked -p puck-policy -p puck-update --lib --test update
~~~

### What crosses the link

[Guest lwIP](../../rust/app/product/src/board/cable.rs) exchanges IP packets
with the [virtual network](emulator/network.mjs). It carries both WSS channels
for LG, Android TV pairing and input, Cast, HEOS, Denon HTTP, Home Assistant
and the TLS traffic for Webmin. Device discovery uses UDP on the same adapter.
The host has no access to Webmin sessions or decoded equipment operations
through the packet relay. Physical firmware uses the board's Wi-Fi station.

## One Denon step

Run `.\run.ps1 -Firmware -DenonStepDemo` or open `build\Media-puck-step.html` in Edge or Chrome. The P4 runs the Waveshare drivers, an HTTP client and a simulated Denon on its own loopback interface. It reads no room configuration and starts no radio. The separate [read-only receiver](#read-only-denon) still has no write route.

1. Wait for **Ready to arm** at -45.0 dB. Choose a simulated receiver response below the puck.
2. Tap **Arm one step** at the top of the dial. The countdown uses the P4 clock. Tap **Cancel**, turn clockwise or wait ten seconds to disarm.
3. While armed, turn counterclockwise or tap **-0.5 dB** at the bottom. The worker rechecks the model and main zone before requesting an absolute -45.5 dB. The trial locks after one attempt, even if the reply is lost.
4. Watch **Equipment** for the starting level, target, result and elapsed time. **Serial** also shows each volume GET that reached the simulated receiver. **Restart** resets both the trial and the simulated receiver. The new session starts disarmed.

| Receiver response | Expected result |
| --- | --- |
| Normal | **Step confirmed** at -45.5 dB after one write. |
| Remote -2 dB | Another remote changes the level during the final check. **No step sent** and a fresh reading of -47.0 dB. |
| Slow final check | The simulated receiver holds its final main-zone reply for 1.2 seconds. Turn down, then immediately turn clockwise while **Checking** is visible. Expect **No step sent**, -45.0 dB and no volume GET. Without the clockwise turn, the step proceeds. |
| Slow readback | One read still returns -45.0 dB. The first retry confirms -45.5 dB. |
| Late result | Two old readings schedule retries 1/2 and 2/2. The three-second deadline expires. The later -45.5 dB observation updates the level while **Not confirmed** stays visible. |
| Drop reply | The receiver applies the change and closes the connection. The next read finds -45.5 dB. The result stays **Not confirmed** and there is no second write. |
| Disconnect | The connection drops during the final main-zone check. **No step sent** stays visible when the receiver reconnects at -45.0 dB. |
| New input | The receiver accepts the step, then switches from BD to MPLAY. Even though the new input reports -45.5 dB, the result is **Not confirmed**. |
| Takeover | After the receiver confirms -45.5 dB, a remote sets -47.0 dB. The large reading follows the remote. The original confirmation and its timing stay visible. |

A clockwise turn during **Checking** asks the worker to cancel. The worker
can still stop the request before it sends it. Once sent, the step cannot
be recalled. Keep watching for the result and compare the level with the
receiver. Turning clockwise never sends a compensating volume increase.

The [shared controller](../../rust/app/monitor/src/step.rs) measures from the turn or tap to the result, including any poll already in flight and confirmation reads. Both hosts use a three-second deadline. The browser shows P4 clock time. Use the [live test](../../README.md#optional-live-test-on-the-avr-x3900h) to measure your own receiver. No volume command is retried.

## Read-only Denon

Run `.\run.ps1 -Firmware -DenonLoopback` or open `build\Media-puck-denon.html` in Chrome or Edge. This optional build runs the same ESP-IDF 6.1 board application with a test receiver on the chip's own TCP loopback. The radio stays off. The dial has no receiver command sender. The knob scrolls Settings and can wake a dark screen.

| Choose a test reply | Expected result |
| --- | --- |
| Blu-ray | BD at -42.5 dB, Stereo listening mode, PCM 2.0 at 48 kHz and HDMI 2160p HDR10 in / 1080p out. The simulated receiver supplies no output range. This is the starting state. |
| Slow signal | BD and -42.5 dB appear first. The server holds diagnostics for 1.5 seconds. PCM and HDMI appear when the receiver confirms BD is still selected. |
| Input switch | The simulated receiver returns BD diagnostics but switches to muted MPLAY before the confirming read. Home drops the BD signal. |
| Slow input | The simulated receiver holds a main-zone response for 1.5 seconds. Open Settings and scroll while waiting. The reply keeps your place in the list. |
| Media player | Muted MPLAY at -43.0 dB. The earlier PCM and HDMI details disappear. A Cast report can now supply a timeline. |
| Standby | A confirmed power state replaces the input and volume. |
| Unavailable or Timeout | The server returns an error or waits past the client's two-second timeout. Home clears the reading. Select Blu-ray to recover. |

**Equipment** timestamps the main zone and signal separately. **Serial** includes expected errors during a timeout. The [test receiver](../../rust/app/product/src/demo/receiver/monitor.rs) accepts choices over virtual UART. A receiver choice forces a fresh cycle. If you click several receiver replies while a read is pending, only the newest choice runs next. All dial actions still go through touch and the knob.

Windows and the P4 use [the same polling rules](../../rust/desktop/src/device/monitor.rs). A successful main-zone read schedules the next one in two seconds. A failed read clears the display and retries after five seconds. The same worker checks diagnostics on a new input or listening mode, then again after at least four seconds. It rechecks the zone before publishing the signal. Each result expires six seconds from the start of its own request, so a fresh volume can outlast the signal.

### Follow the player

The **Player reports** buttons supply [one simulated observation](../../rust/desktop/src/bin/puck_tests/players/samples.rs) each. Wait for the dial to show the matching receiver input before choosing one. None of these buttons can start playback, change the receiver input or adjust volume.

1. On **Blu-ray** (`BD`), choose **Disc position**. The dial shows 40% at 44 minutes into a 110-minute film. Without a reported rate, the position holds. PCM and the two HDMI resolutions still come from the receiver.
2. Choose **Cast paused** while still on BD. **Equipment** records the unmatched input and the disc stays visible.
3. Select **Media player** and wait for `MPLAY`. The disc clock clears. Choose **Cast playing** to see a running clock and the Cast codec above the receiver readout. **Cast paused** supplies a fixed 45% sample. **Cast live** supplies a stream type with no duration. **HDMI inactive** removes the player data.
4. Send another paused report and wait six seconds of board time. Look for `Player report expired` in **Equipment**. The clock and codec disappear while the Denon remains muted on MPLAY. **Pause** on the monitor freezes the entire chip, including that deadline.

The [shared player adapter](../../rust/desktop/src/views/player.rs) accepts data read after the current powered input was first seen. Switching away and back requires a new observation. Settings can switch elapsed and remaining time or hide the player format. The [Windows viewer](../../rust/desktop/src/views/room.rs) keeps its player clients and JSON parsing on the desktop.

## Source layout

[build.ps1](build.ps1) builds the selected firmware image. [pack.mjs](pack.mjs) combines that image with the following files to make a standalone page.

| Directory | What belongs here |
| --- | --- |
| [emulator](emulator/) | Virtual board, worker, update transfers, faults and serial recovery. [board.mjs](emulator/board.mjs) handles the touch controller, GPIO pulses and panel data. |
| [monitor](monitor/) | Browser controls, board readings, boot history and the room, Denon and HID panels surrounding the dial. |
| [monitor/updates](monitor/updates/) | Virtual PC controls for the signed trial, including LAN and USB drive editing. The actual Webmin assets live in [local_admin/web](../../modules/local_admin/web/). |
| [shared](shared/) | Boot helper, screen input, common styling and native trace reader shared with the [RAM display test](../../src/tests/esp_idf/README.md). |
| [tests](tests/) | Board test harness and checks for each profile. [tests/updates](tests/updates/) exercises signed images, settings, Webmin and recovery. |
| [usb](usb/) | [USB uploader](usb/README.md) and its test connection to the emulated board. |

Change the dial itself in [Rust page plans](../../rust/app/panel/src/pages/). The firmware runs the [equipment and scene logic](../../modules/room_sim/README.md). The [maintenance panel](../../rust/app/product/src/device/maintenance/view.rs), [drive](../../rust/app/storage/src/drive/mod.rs) and [settings](../../rust/app/config/src/settings.rs) are shared with the factory build. [Test clients](../../rust/app/product/src/trial/) and [virtual peripherals](../../desktop/firmware/host/board.mjs) provide the simulator side of each connection.

## Build and check

Install the [pinned Rust toolchain and RV32 target](../../rust/README.md) before building any firmware profile. Include Cargo on PATH before launching the source watcher. The live room and board release link the device controller. Demos and update exercises link the smaller display profile without equipment dispatch or a reverse receiver call.

Follow the [hardware setup](../../hardware/README.md#build-without-connecting-a-device) through the first build. Use its ESP-IDF 6.1 shell, `WAVESHARE_KNOB_DIR`, native configuration compiler and Node.js 24. The [setup script](../../third_party/setup.ps1) checks the pinned ESP-EMU WebAssembly release and sets `ESP_EMU_DIR` to the folder containing `www`.

Build one firmware profile at a time in a checkout. ESP-IDF shares `hardware/managed_components` across the build directories. Starting a preview build during an update build can remove components that the update build still needs.

From the repository root after changing firmware, [factory JSON](../../src/defaults/README.md) or simulator code, run

```powershell
.\third_party\setup.ps1 -Emulator
.\desktop\firmware\build.ps1
.\run.ps1 -Firmware
```

The script builds the ordinary [hardware target](../../rust/app/product/src/lib.rs) and merges its bootloader, partitions and application using ESP-IDF's flash arguments. [Packaging](pack.mjs) checks the application bytes against `hardware/build/media_puck.bin` at the offset from `flasher_args.json`. The footer shows the first twelve characters of the application's SHA-256. The script never flashes a device.

For the **stock defaults**, build the native test executable in the configured Windows build, then run

```powershell
cmake --build build --config Release --target dial_trace
.\desktop\firmware\build.ps1 -Check
```

The [check](tests/check.mjs) boots the merged image, exercises both input drivers and verifies the log. It compares the resulting panel pixels with 91 native LVGL frames covering startup, playback, volume, navigation, scrolling, linking, replacing and unlinking an outlet, the switch preview, exporting and trying a quiet Roku draft, returning to a paused player via Shield, recovery after the wireless timeout, rapid taps, switching from Phone to Roku and waking twice after a 15 s timeout. The check double-taps Save and verifies one JSON record with the original audio settings, `audio_off` in `before` and an empty `after_route`. It also drops a reply, changes the room during a disconnect and retries a blocked shutdown through the panel. The HDMI-CEC trial checks a TV-triggered wake, rejects a mode change during the guard interval and confirms the Denon returns to Bluetooth after TV standby. A second run compares 17 Settings frames, checks all six saved values after reboot and verifies a confirmed restore after another reboot. The native reference uses `dial_trace frames.rgb565 --board` for a running clock and an in-memory display store. To run just the board test without the Windows reference, use `node desktop/firmware/tests/check.mjs $env:ESP_EMU_DIR hardware/build/board-merged.bin`.

To build and check the optional Denon variant, use the same environment and run

```powershell
cmake --build build --config Release --target denon_display_trace
.\desktop\firmware\build.ps1 -DenonLoopback -Check
.\run.ps1 -Firmware -DenonLoopback
```

The [receiver check](tests/check_receiver.mjs) compares 33 full RGB565 frames with the native dial. It checks startup before and after diagnostics, a held signal, a source change during the check, scrolling during a delayed read, queued selections, standby and timeout recovery. It also checks disc and Cast timing, video visibility, inactive HDMI and expiry while the receiver keeps polling. This build uses `hardware\build-denon` and the [Denon component](../../modules/denon/README.md#read-from-esp-idf) with TinyXML-2. It leaves the normal simulator and hardware binary in place.

To check the separate step rehearsal, run

```powershell
cmake --build build --config Release --target denon_step_trace
.\desktop\firmware\build.ps1 -DenonStepDemo -Check
.\run.ps1 -Firmware -DenonStepDemo
```

The [step check](tests/check_step.mjs) boots `hardware\build-step` five times, counts actual HTTP volume requests and compares 33 panel frames with the [Windows reference](../../rust/app/product/src/bin/denon_step_trace.rs). It also checks cancellation, a ten-second timeout and extra turns after the result. The board accepts [simulated receiver responses](../../rust/app/product/src/demo/receiver/step.rs) through UART. Touch and knob events still go through the board drivers.

To build and check the Bluetooth variant, use the same environment and run

```powershell
cmake --build build --config Release --target hid_display_trace
.\desktop\firmware\build.ps1 -HidDemo -Check
.\run.ps1 -Firmware -HidDemo
```

The P4 and desktop demo use the same [Rust descriptor decoder](../../rust/hid/src/descriptor.rs). The [board check](tests/check_hid.mjs) compares snapshots with the [desktop display trace](../../rust/app/product/src/bin/hid_display_trace.rs). It also checks the output log while switching players and restoring the LAN, then reboots to verify that pairings clear.

To rebuild and test all four signed images, use the same ESP-IDF environment. The board setup includes FontTools to generate the [Webmin icon font](../../modules/local_admin/web/dial_icons.py). The check uses real A/B boots and the emulated display. It needs no native trace.

~~~powershell
.\desktop\firmware\build.ps1 -Ota -Check
.\run.ps1 -Firmware -Ota
~~~

The `-Ota -Check` run includes [live and template settings](tests/updates/check_settings.mjs), [USB Wi-Fi setup](tests/updates/check_wifi.mjs), [LAN access checks](tests/updates/check_lan.mjs), [all four Webmin editors](tests/updates/check_web_display.mjs), [live viewing and control](tests/updates/check_live.mjs), [HA enrollment](tests/updates/check_ha.mjs) over Webmin and [USB](tests/updates/check_ha_usb.mjs), [linked HA scenes](tests/updates/check_ha_scenes.mjs), [standalone HA buttons](tests/updates/check_ha_buttons.mjs), [room continuity](tests/updates/check_room_reset.mjs), [network failures](tests/updates/check_station.mjs), [display wake](tests/updates/check_wake.mjs) and [boot and power faults](tests/updates/check_power.mjs). It compares the entire inactive slot before and after rejected attempts. To repeat the LAN access checks, run `node .\desktop\firmware\tests\updates\check_lan.mjs $env:ESP_EMU_DIR .\hardware\build-ota\board-merged.bin` from the repository root.

The [build script](build_ota.py) signs the apps in `hardware\build-ota` using ESP-IDF's Python tools. The unsigned intermediate, the other-key rejection sample and the merged image are build artifacts. Only the four matching signed apps are offered as files. [The test](tests/updates/check_ota.mjs) can also run on an existing build with `node .\desktop\firmware\tests\updates\check_ota.mjs $env:ESP_EMU_DIR .\hardware\build-ota\board-merged.bin`.

## Where the simulation stops

[PuckBoard](emulator/board.mjs) talks to ESP-EMU from a [worker](emulator/worker.mjs). It has no knowledge of pages, volume, scenes or room policy. The [board room](../../rust/app/product/src/demo/room.rs), read-only receiver, [step rehearsal](#one-denon-step) and [Bluetooth simulation](../../rust/app/product/src/demo/hid.rs) each own their serial input. The default build accepts only the [simulated equipment events](../../rust/app/product/src/demo/room.rs).

| Peripheral | What the model supplies |
| --- | --- |
| EN | Software reset and an EN pulse return through the ROM and ESP-IDF bootloader. The [update fault controls](emulator/update_fault.mjs) use serial reports to time one interruption. |
| CST9217 | Register reads at I2C address `0x5a`, SCL 8, SDA 7 and an active-low interrupt on GPIO 26. Single-touch samples account for both mirrors in the board configuration. A disconnected controller returns an I2C NACK. |
| PWR | In the signed room each click pulls GPIO 2 low for 80 ms. The [board driver](../../rust/app/product/src/platform/controls.rs) latches the falling edge for the LVGL task. |
| Knob | Active-low pulses on GPIO 20 and 21. The [firmware driver](../../rust/app/product/src/platform/controls.rs) collects falling edges, and the LVGL task consumes the signed count. |
| UART | In the simulated room, `n` toggles the link, `i` and `h` operate the handheld, `l` drops one level reply and `s SLOT MODE` changes a switch. The firmware emits `SWITCH` labels at boot, `ROOM` status on changes and `OUTPUT` lines for the Equipment log. |
| MIPI DSI | A retained 466 x 466 little-endian RGB565 buffer. Incoming bands replace just the rows the chip sends. The browser converts these pixels for display. |

The model holds pulses low for 6 ms and spaces turns by 20 ms and touch reports by at least 50 ms of emulated time. A press or release stays latched until the driver reads the data register, even during a slow redraw. These are simulation choices. Check mechanical steps per turn, switch bounce, orientation, panel timing, battery and radio on the physical puck.
