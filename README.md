# Waveshare P4 media puck

**The puck runs the room.** The Waveshare board and ESP-EMU use the same P4 controller for the dial, HTTPS Webmin, discovery, pairing, settings, scenes and equipment protocols. A physical puck needs no desktop software. Real-board commissioning is still unverified.

**Set up a board from a phone.** Start with [protected storage](hardware/release/README.md#protected-storage). Follow [First Wi-Fi connection](docs/live-room.md#first-wi-fi-connection) and [Set up a room](docs/live-room.md#set-up-a-room). **Puck settings** brings together [editing and backups](docs/live-room.md#edit-settings) and [signed updates](docs/live-room.md#firmware-updates).

**Use live equipment in ESP-EMU.** Open **Media Puck** or run `.\run.ps1`. Follow the [first-run guide](docs/live-room.md) to open the local display, reveal the generated password and sign in. This is a fresh device. Previous prototype passwords and equipment links are not imported.

**Pair equipment** in Webmin can look for a Denon, LG, Shield and Home Assistant on the configured Wi-Fi. Confirm the intended address and follow each prompt. The dial also supports discovery. Use the phone for text entry.

**Test without controlling anything.** `.\desktop\firmware\build.ps1 -LiveRoom -Check` boots the live image with [loopback peers](tests/standalone). These tests never use your saved flash. The [network recovery study](docs/network-recovery.md) describes what returns automatically and how to [repeat the outage tests](docs/network-recovery.md#repeating-the-checks).

`.\run.ps1 -Firmware` starts the separate offline exercise with simulated equipment. The native desktop app has a [read-only room viewer](#follow-the-denon-input-automatically) and development tools.

[Backlog](docs/backlog.md) | [Completed work and review findings](docs/done.md) | [Firmware architecture](docs/design.md#standalone-room-control) | [Rust package map](docs/rust-modules.md) | [Design and device survey](docs/design.md) | [Embedding the LVGL dial](src/README.md) | [Desktop source guide](desktop/README.md) | [Source layout](docs/design.md#module-boundaries)

**[Factory configuration](src/defaults/README.md)** lives in the repository. [Room](src/defaults/room.json) sets startup and timing, [Scenes](src/defaults/scenes.json) defines the equipment targets, [Pages](src/defaults/pages/) assigns buttons and tap regions, and [Display](src/defaults/display.json) sets the theme and display preferences. The live puck, offline P4 exercises and native preview all build from these files.

<img src="docs/screenshots/players/playing.png" width="48%" alt="Simulated Shield playback"> <img src="docs/screenshots/scenes/scenes.png" width="48%" alt="Simulated scene picker">

## Run the Waveshare firmware on Windows

**Offline Windows x64 ZIP.** Extract the entire virtual room package. Open **Start Virtual Room.cmd** for the [guided evening](desktop/firmware/README.md#guided-evening) or **Check Evening.cmd** to run it headlessly. Close one before starting the other.

**Building from source.** Install the [pinned Rust tools](rust/README.md) before building the app, the core or planning tests, or any P4 firmware, including the demos. The controller runs on the puck. Using Webmin on a phone or PC needs no Rust installation. See the [architecture diagrams](docs/rust-cutover.md), [measured migration results](docs/rust-cutover.md#measurements) and [quick benchmarks](docs/benchmarks.md).

| Command | What opens |
| --- | --- |
| `.\run.ps1` | [Live puck](docs/live-room.md) with persistent flash, real Wi-Fi access and HTTPS Webmin |
| `.\run.ps1 -VirtualRoom` | [Virtual room](desktop/firmware/README.md#isolated-virtual-room) with the live firmware, temporary flash, loopback Webmin and six simulated services |
| `.\run.ps1 -Firmware` | [Offline room](desktop/firmware/README.md#offline-room) with simulated equipment |
| `.\run.ps1 -Firmware -Ota` | [Update tests](docs/firmware-updates.md) on disposable flash |
| `.\run.ps1 -NativeDemo` | Native Windows preview for UI development |

For the live puck, open the [local display](http://127.0.0.1:18442/). Choose **Settings > Network info** to reveal the password, then **Open Webmin** to sign in.

## Try the offline room

The [offline board simulator](desktop/firmware/README.md) boots the P4 demo image in your browser. Click the screen, drag Settings or turn the rim. The firmware reads a simulated touch chip and two knob pins. Its 466 x 466 panel output supplies every display pixel.

The [room readings](desktop/firmware/README.md#change-the-simulated-room) above the log show what the firmware has observed. Watch **Equipment** for simulated commands, [Boots](desktop/firmware/README.md#boot-history) for reset causes and firmware versions, and **Serial** for driver logs. The playback counter, equipment timestamps and screen timeout use the P4 clock. Tap the center to pause the movie. Use **Pause** on the board monitor to freeze the entire puck, then **+125 ms** to step it.

To try [saving to the P4](desktop/firmware/README.md#save-display-settings), change **Scenes > Settings > Playback time**, scroll to **Save display**, then press **Restart** on the monitor. The saved clock survives the reboot. Reloading the browser tab starts a fresh virtual board.

Try **Scenes > Settings > Switches > Plug A > Shield**. Scroll with the wheel or a drag. The [switch preview](docs/switch-subscenes.md#inspect-a-switch-on-the-wheel) shows when the scene powers the outlet and how long it waits for the receiver. You can inspect a scene without running it. The same menu works in the native Windows simulator.

To try [outlet linking](docs/switch-subscenes.md#link-an-outlet), tap **Link outlet** on Plug A, choose **#2 Media rack** and confirm. Look under Plug B to see the remaining choices. Tap the linked outlet on Plug A to replace or unlink it. Demo links last until restart or **Restore defaults**. Editing a link never changes outlet power.

Try a [quiet Shield draft](docs/switch-subscenes.md#try-a-scene-draft) under **Scenes > Settings > Switches > New scene > Shield**. Remove **Audio on** in **After route**, add **Audio off** in **Before**, then tap **Review draft > Try draft**. Watch the two simulated off commands in **Equipment** and check that Plug A and Plug B each report **Off**. The original Shield tile still requests both plugs on. To keep a copy, tap **Review draft > Save draft JSON**. The [firmware monitor](docs/switch-subscenes.md#save-a-scene-object) offers **Download draft JSON**. The native Windows app writes `scene-draft.local.json` directly.

To compare two setups for the same player, try [Late night and Cinema](desktop/firmware/README.md#preview-one-wheel). The [example JSON](docs/examples/shield-presets.json) runs in the Windows app and builds a separate firmware preview. Pause Shield, choose each scene, switch to Blu-ray, then return to Shield. Home shows the player above the volume and the chosen preset below the formats.

With the factory settings the screen goes dark after a minute. Tap once to wake without sending a command. Turn the knob on a dark Home screen to see a fresh receiver reading followed by one volume adjustment.

Open an existing `build\Media-puck-board.html` directly in Edge or Chrome. The first build needs the [board tools](desktop/firmware/README.md#build-and-check). Rebuild with `.\desktop\firmware\build.ps1` after changing code or defaults. Use `.\run.ps1 -NativeDemo` to run the native Windows fixture with extra test controls and local settings.

### Try a read-only Denon on the virtual board

```powershell
.\run.ps1 -Firmware -DenonLoopback
```

This [receiver test](desktop/firmware/README.md#read-only-denon) uses the same Waveshare panel, touch and knob drivers. The P4 reads a simulated Denon over its own HTTP loopback. Try **Slow signal** to see BD and -42.5 dB while the receiver is still fetching PCM and HDMI details. **Input switch** changes to muted MPLAY in the middle of that check. The old signal disappears. Try **Slow input**, then open **Settings** and turn the knob while the reply is pending. The test works offline and sends nothing to the room. The ordinary `-Firmware` launch still opens the scene simulator.

For [player reports](desktop/firmware/README.md#follow-the-player), select **Blu-ray** and wait for BD, then choose **Disc position**. You should see 40% progress alongside the receiver's PCM and HDMI readings. Select **Media player**, wait for MPLAY and choose **Cast playing**. Watch the clock advance and then disappear after six seconds if no new report arrives. These are synthetic observations. The buttons send no transport commands.

### Rehearse one volume step

`.\run.ps1 -Firmware -DenonStepDemo` boots a separate [Denon step simulator](desktop/firmware/README.md#one-denon-step). Select **Slow readback**, tap **Arm one step** at the top of the dial and turn down. In **Equipment**, look for one HTTP volume request and a readback retry. **Restart** resets the simulated receiver. The entire exchange runs inside the emulated P4.

### Rehearse firmware updates

Run `.\run.ps1 -Firmware -Ota` for the [signed update simulator](desktop/firmware/README.md#signed-firmware-updates). Choose LAN admin, USB tool or USB drive on the dial. Try [LAN admin > Sign in > Lose HTTPS reply > Upload](desktop/firmware/README.md#temporary-lan-administration) to recover the pending comparison without sending the file twice. Try **USB tool > Rebuild 1.0.0 > Send file** to compare two builds with the same version on the dial. Choose **Power cut at 50% of app write** before sending to interrupt a write. Choose **No touch controller on first boot** and approve the install to see the new app fail and the previous one return. All three paths work offline with virtual flash. For a failed boot, expand [Serial recovery rehearsal](desktop/firmware/README.md#serial-recovery-rehearsal). The [USB uploader test](desktop/firmware/usb/README.md) runs the PC client against the same emulated P4.

Choose [Open dial](desktop/firmware/README.md#restart-during-shutdown) to run the room in this same signed image. Hold one plug on, begin All off and power cycle the puck. Check the retained receiver level and plug readings. Try [Rejoin in 3 s or Disconnect HA](desktop/firmware/README.md#try-network-failures) to compare loss of the station with loss of switch feedback. When the display goes dark, try [PWR](desktop/firmware/README.md#wake-the-display) to wake it without changing playback.

Before signing in, try [LAN admin > Certificate](desktop/firmware/README.md#compare-the-server-certificate) on the puck and **View server certificate** on the virtual PC. Compare the four rows of the SHA-256 fingerprint. The simulator uses a public test certificate on loopback.

For wheel settings, choose [USB drive > Edit settings](desktop/firmware/README.md#usb-wheel-settings). Edit `display.jsonc`, `scenes.jsonc`, `room.jsonc` or a file under `pages/`. The reserved entry page is `pages/home.jsonc`. Each has a read-only factory template. Choose **Save files > Eject drive** and tap **Apply** on the dial. Reopen the drive to see the active settings.

For Wi-Fi setup, choose [USB drive > Edit Wi-Fi](desktop/firmware/README.md#usb-wi-fi-setup). Fill in `wifi_password_entry.json`, save it and eject. The P4 restores the blank template on the same drive that accepts firmware. **Save Wi-Fi** on the dial stores the [encrypted settings](modules/wifi_settings/README.md). Use [test credentials](wifi.example.json) in the simulator.

To customize the display, try [LAN admin > Sign in > Edit display](desktop/firmware/README.md#edit-the-display-in-webmin). Change a color or timer, choose **Review on puck** and tap **Apply** on the dial. The [webmin page and dial](modules/local_admin/README.md#display-theme) use the new theme after restart. The USB drive reflects the change in `display.jsonc` and keeps the original [factory theme](src/defaults/display.json) in `display.template.jsonc`.

To rearrange the controls, choose [LAN admin > Sign in > Edit buttons](desktop/firmware/README.md#edit-buttons-in-webmin). Try putting **Scenes** at the top of Home. Choose **Review on puck > Apply**, wait for restart, then choose **Open dial** and tap the top button. See the saved assignments on the USB drive in `pages/home.jsonc`.

[Edit room](desktop/firmware/README.md#edit-room-in-webmin) sets the simulator startup scene, volume limits, scene retries, receiver timing and switch labels. **Check draft** validates the plan against your saved scenes without running them. Private Home Assistant links stay separate.

To [rehearse Home Assistant enrollment](desktop/firmware/README.md#enroll-home-assistant), choose **LAN admin > Sign in > Home Assistant > Find switches**. Pick a different outlet for each role, request review and approve on the dial. Or use **USB drive > Edit settings**, choose `home_assistant.jsonc` and click **Fill HA sample > Save files > Eject drive**. Approve on the dial. Both paths use the same account. After reboot, choose [Open dial > Test HA links](desktop/firmware/README.md#run-scenes-with-the-saved-ha-links) to run the scenes against those switches. Try **Drop HA reply** before selecting Shield. The signed simulator uses a test token and a loopback server. It cannot reach household equipment.

To change a scene, choose [LAN admin > Sign in > Edit scenes](desktop/firmware/README.md#edit-scenes-in-webmin). Rename **Shield** to **Cinema**, adjust compression and choose **Preview draft** to see the new tile. **Before setup** and **After routing** let you add, replace or remove ordered switch groups independently on each tile. **Review on puck > Apply** saves the list. After restart, the USB drive shows the same settings in `scenes.jsonc`.

For the login trial, select **LAN admin > Type a test password**. Try a wrong answer, then use the public test password `TEST2-TRJAL-ABCD3-45678`. **Network test > Change Wi-Fi** closes access. The [live room](docs/live-room.md#find-webmin-and-identify-the-build) uses a random password generated on the puck. This test account works only in the offline rehearsal.

For the factory board, [rehearse signing and serial recovery](hardware/release/README.md) with disposable keys. This builds a separate board profile with unlinked equipment and boots the contents of the serial package in ESP-EMU.

### Try Bluetooth on the virtual board

Run `.\run.ps1 -Firmware -HidDemo` to [pair a simulated phone and clicker](desktop/firmware/README.md#bluetooth-media-keys). Try **Drop LAN** while holding the clicker. The puck stops forwarding keys until you choose **Control Phone** on the dial. The radio stays off.

## Build for the Waveshare knob

The [hardware project](hardware/README.md) uses ESP-IDF 6.1 and Waveshare's panel, touch and wireless helpers. The panel, touch and knob drivers run in the board simulator. Their physical behavior and the radio still need board tests. The build instructions stop before flashing.

## Run the dial on an emulated ESP32-P4

The [RAM display test](src/tests/esp_idf/README.md) is a separate test image with fault injection. Use it to disconnect the simulated room, lose a reply or try a wake tap. To interrupt shutdown in either emulator, tap **Scenes > All off** and pick **Roku** during the countdown. The log shows the replacement and the simulated Denon stays on. Use the Windows app for live readers.

The [Denon display demo](tests/denon_display/README.md) runs a test receiver and a read-only HTTP worker on that same emulated chip. Choose **Hold reply**, open **Settings** and scroll before releasing the response. Try **Expire data** while the reply is held to see the dial reject a stale reading. Expand **Internal RAM** and select **Read 32 KiB sample** to measure the effect of a larger synthetic response.

A separate [P4 Denon protocol test](modules/denon/README.md#guarded-commands-on-esp-idf) sends a half-decibel step to a simulated receiver. It checks that a changed starting level cancels the command and a lost reply causes no second step.

## Try the dial

1. **Home** opens with simulated Shield playback. Tap the center to pause. The percentage and time stop together. Tap again to resume. The two format lines show sample audio and video. Unknown duration leaves the bar, percentage and time blank.
2. **Scenes** is at the bottom by default. Pick Blu-ray, Shield, Roku or Phone to request that setup and return to Home. A check appears when a scene you picked finishes. **Home** returns without sending a scene request. The center offers **All off** during an active scene.
3. **Settings** opens from the bottom of Scenes. Use the wheel, rim, arrow keys, sidebar arrows or a vertical drag to scroll. Tap a timer or the time display to cycle its choices. Tap a switch to show or hide the volume ring, audio or video line. No text entry is needed. Choose **Scenes > Home** to inspect the result.

<img src="docs/screenshots/settings/settings-start.png" width="48%" alt="Settings with screen and sleep timers"> <img src="docs/screenshots/settings/settings-save.png" width="48%" alt="Save display at the bottom of Settings">

In the normal Windows app and the board simulator, scroll down and tap **Save display** to keep all six choices after restart. Wait for **Display saved**. If saving fails, the session keeps your changes and you can tap **Retry**. Restart discards unsaved edits. The Windows preview, IR browser and RAM display have no save button. Scrolling in Settings never adjusts the receiver, even at the end of the list. A tap on a dark screen just wakes it.

To start over, open **Scenes > Settings**, scroll to **Restore defaults** and confirm. The normal simulator reloads the built-in wheel immediately and keeps your connections. The last valid saved setup, including private IR buttons, is available for [undo](#preview-and-recover-simulator-settings). The P4 board clears its saved display choices and returns to the JSON defaults built into that image. The RAM demo resets the current session.

### Join a movie in progress

Home follows the receiver at startup, after reconnect and after **Restore defaults**. The running sample, sound settings and switches stay as they are. The picker starts with no preset checked. A confirmed shutdown opens Scenes. Missing readings leave the state unknown.

Try **Disconnect > Next input > Reconnect** on the [Waveshare board monitor](desktop/firmware/README.md#change-the-simulated-room) or in the P4 RAM test, or press **N**, **I**, **N** on Windows. With the factory settings the handheld switches Shield to Roku. The old clock clears, then the new player supplies its own time and formats. Check the log for the handheld change and zero commands from the dial. Disconnecting also drops queued turns and scene retries. A command already sent can still finish.

### Try a volume change

Home starts at -32 dB within the configured demo range. The [dial controller](rust/libs/confirmed-volume/README.md) collects turns for 75 ms and limits each request to a 3 dB change. The large number stays at the last confirmed level. The mock receiver reports a volume or mute change after 125 ms.

| Experiment | P4 RAM test | Windows simulator |
|---|---|---|
| Simulate the handheld remote | **Remote -2 dB** | Press H |
| Lose the next volume or mute reply | **Drop reply** | Press L |

Try **Screen off**, **Remote -2 dB**, then one step down in the RAM test. The puck reads -34 dB and asks for -34.5 dB. Next, choose **Drop reply** and turn up one step. The receiver applies the change. After the 1.2 s timeout, the dial reads back -34 dB without resending the command. A turn queued during the lost reply is discarded.

## Follow the output log

Open the [board monitor](desktop/firmware/README.md), the Windows simulator or the [RAM display](src/tests/esp_idf/README.md). Turn one step, pause playback, then select Blu-ray. **Equipment** on the board monitor and **Output log** in the other simulators show the commands, their destination and the channel. Scroll up to read older events. **Clear** affects only the display history. The most recent 200 entries stay in memory.

```text
[126 ms] SIM  Sent Denon volume +0.5 dB to -31.5 dB via room model
[251 ms] SIM  Denon reported -31.5 dB, mute off
[252 ms] SIM  Sent Play/Pause to Shield via player model
```

On the [board monitor](desktop/firmware/README.md#rehearse-a-blocked-shutdown), choose **Switch test > Plug B > Stuck on > Apply**, then tap **Scenes > All off**. After the worker stops, choose **Normal > Apply** and tap **Retry off** in the center of Scenes. Windows also has a **Retry scene** button. The RAM display's **Test retries** runs a separate trial on a copy of the equipment.

```text
[7924 ms] SIM  Sent Plug B off via Home Assistant model  [4000 ms timeout, 2 retries]  [Audio off]
[11924 ms] SIM  Write retry 1/2  Sent Plug B off via Home Assistant model  [4000 ms timeout]  [Audio off]
[15924 ms] SIM  Write retry 2/2  Sent Plug B off via Home Assistant model  [4000 ms timeout]  [Audio off]
[19924 ms] SIM  Stopped. Plug B timed out on attempt 3/3. Denon standby blocked  [Audio off]
```

`SIM` marks sample equipment. The separate `LIVE` step trial uses guarded Denon HTTP and can retry a readback without resending the volume command. `CLIENT` indicates a Shield client request or its response. The read-only viewers keep their existing status displays. Scene, sub-scene and switch labels appear in the log. Private input names, connection details and learned IR data stay out of the command log.

On the P4, look for `OUTPUT` on the [serial console](src/tests/esp_idf/README.md#drive-it-from-another-host). The browser shows the message following that marker. Windows and the P4 use the [same scene controller and message formatter](modules/room_sim/README.md). Windows timestamps use elapsed simulator time. The browser supplies 125 ms clock ticks while a scene is in progress. Only **Test retries** fast-forwards through a timeout on a separate copy of the equipment.

## Try a source change

Start the simulator and select **Scenes** > **Roku**. The mock Denon takes about 750 ms to change from **Media Player** to **CBL/SAT**. The dial names the requested player and shows the current input. Play and skip stay unavailable until the new input is confirmed. Early taps and keystrokes are discarded. Volume and mute still work while the receiver is on.

![The dial waiting for the receiver to confirm the Roku input](docs/screenshots/scenes/source-pending.png)

As soon as the receiver confirms the input, the player clock starts. You can pause or skip while the worker finishes audio and plug settings. Try **Switch test > Lost** on Plug B during playback. Its warning appears alongside the remaining time, and the other controls stay usable. If the receiver reading expires, the level, player details and time disappear. Tap **Scenes** to pick another scene.

## Try scene audio settings

Launch `puck.exe` with the example configuration. Choose **Scenes > Roku**. Watch the Denon input change to **CBL/SAT**. The simulator waits for that change, then applies **Low** compression and **Light** Dynamic Volume. Choose **Shield** to turn both off. Volume and mute carry over. Choosing a different scene cancels any pending adjustments.

![Roku with the simulated receiver reporting its audio settings](docs/screenshots/scenes/scene-audio.png)

## Rehearse a sequence without equipment

To compare [named goals and their readbacks](docs/json-controls.md#scene-properties) without running a sequence, try `.\build\Release\puck_plan.exe --goals shield shield disc`. Add `--config X:/` to read a mounted settings volume or exported copy, including `pages/`. The preview uses simulated readings and leaves the files and equipment alone. The [conditional Blu-ray example](docs/json-controls.md#conditional-compression) picks a compression level from a fresh Denon codec reading and shows how to test both branches offline.

Run `.\build\Release\puck_plan.exe` from the repo root, or use these examples in the extracted Windows folder.

```powershell
.\puck_plan.exe
.\puck_plan.exe shield roku phone off
.\puck_plan.exe --plug-b slow shield off
.\puck_plan.exe --plug-b lost shield off
.\puck_plan.exe --config config.local.json off disc off
```

The first scene sets the starting state. By default the worker finishes each scene before selecting the next. Choose `off` or any configured [scene ID](#define-the-scene-picker). With no scene arguments the planner rehearses Off -> initial scene -> Off, using the first tile if the room starts off. The planner uses the embedded factory settings, starting on Shield, unless you specify `--config FILE` or `--config DIR`. In a directory the planner reads room, scenes, display and the `pages/` subdirectory, using the live JSONC or factory JSON files. It uses the simulator's scene settings and ignores connection details. The trace replaces private route names with `custom input`.

**Read the timeline.** The clock advances in 125 ms steps and can stop between ticks for an interruption. A request shows the attempt and limit. State lines show the mock readings used for decisions. With the example settings the worker requests power for the first plug three seconds after the Denon reports on. Shutdown waits for both plugs to report off, waits another three seconds, checks both again and requests standby. The TV follows confirmed receiver standby.

Use `--switch sub_a MODE` or `--switch sub_b MODE` to test one plug. The shortcut `--plug-b MODE` still selects the second. **Slow** delays a write by two seconds. **Lost** hides feedback immediately. **Stale** freezes the last reading and its timestamp. **Stuck on** ignores off requests. The last three block shutdown from Shield with the stock settings. Exit codes are 0 on success, 1 when a scene times out and 2 for invalid input. No device or service is contacted.

### Rehearse named switches

The planner can run [the version 4 example](docs/examples/switch-scenes.proposal.json) without changing the wheel. Run from the repository root.

```powershell
$room = '.\docs\examples\switch-scenes.proposal.json'
.\build\Release\puck_plan.exe --config $room --switch lamp on shield disc
.\build\Release\puck_plan.exe --config $room --switch lamp stuck shield disc
.\build\Release\puck_plan.exe --config $room --tv-link standby --switch sub_b lost shield phone
```

The first run turns off the reading lamp before selecting Blu-ray. The second logs three attempts and skips the optional lamp. The third stops with exit code 1 because Subwoofer B is required and TV standby could turn off the receiver. The simulated receiver and TV stay on. See [switch rehearsals](docs/switch-subscenes.md#rehearse-switches-offline) for timing and interruption examples.

### Rehearse TV power over HDMI-CEC

What happens if you select Phone during a movie and turning off the TV puts the Denon into standby? Run `.\run.ps1 -Firmware`, open **HDMI-CEC off** in the [board monitor](desktop/firmware/README.md#try-hdmi-cec) and choose **CEC standby**. Tap **Scenes > Phone**. Watch the two plugs turn off, then look for **Observed Denon off via HDMI-CEC** and the puck's separate request to turn it back on.

To try the same scene in the native Windows app, run the command below. It starts on Shield with the embedded settings and leaves local configuration alone. From the repo use `.\build\Release\puck.exe` in place of `.\puck.exe`.

```powershell
.\puck.exe --tv-link standby
```

![The dial counts down to TV standby after both simulated plugs report off](docs/screenshots/players/tv-standby.png)

| Board monitor | Native launch option | Simulated effect of TV off | Simulated effect of TV on |
| --- | --- | --- | --- |
| HDMI-CEC off | Omit the option | None | None |
| CEC standby | `--tv-link standby` | Denon goes to standby | Denon stays as it was |
| CEC on + off | `--tv-link both` | Denon goes to standby | Denon wakes |

Both linked modes guard TV power changes in either direction. An ordinary Shield -> Roku switch leaves the TV and plugs alone. If the TV must change power while the Denon is running, the worker turns off both plugs, waits for both confirmations and the configured lead, then checks them again. A missing or stuck plug blocks the TV request. The worker suspends volume and playback while a linked TV request is outstanding.

Use the console to follow the timing in the extracted Windows folder. From the repo substitute `.\build\Release\puck_plan.exe`.

```powershell
.\puck_plan.exe --tv-link standby shield phone
.\puck_plan.exe --tv-link both off shield off
.\puck_plan.exe --tv-link standby --interrupt-ms 3300 shield phone shield
.\puck_plan.exe --tv-link standby --plug-b lost shield phone
```

- **Shield -> Phone.** Both plugs report off at 375 ms. The TV off request goes out at 3,375 ms. At 3,500 ms the trace shows an **Effect** from the TV and a separate **Request** to restore receiver power. The worker selects Bluetooth and waits until 6,625 ms to request the first plug on.
- **Off -> Shield -> Off.** The TV wakes the receiver, so there is no second wake request. Full shutdown still confirms Denon standby before TV off.
- **Change your mind.** At 3,300 ms after selecting Phone, TV standby is already in flight. The worker accounts for it, then restores Shield. Try 3,250 ms to cancel just before dispatch.
- **Lost plug.** This case intentionally exits with code 1. The simulated TV and receiver stay on.

The mock applies the TV effect when it acknowledges a power change. The numbers describe the simulator. Actual HDMI-CEC direction, timing and follow-up input changes still need a room test.

### Change your mind mid-scene

Use `--interrupt-ms N` with a starting scene, a first goal and a replacement. The planner selects the replacement N milliseconds after the first goal starts if that goal is still running. If the first goal finishes sooner, the normal sequence continues. A selection at a command deadline takes priority over the next poll of the old goal.

```powershell
.\puck_plan.exe --interrupt-ms 250 shield roku shield
.\puck_plan.exe --plug-b slow --interrupt-ms 250 shield off shield
```

In the first example, the receiver still shows Shield when you change your mind. The earlier request for Roku takes effect at 875 ms on the simulated clock. The worker then selects Shield once and confirms it at 1000 ms. No Roku audio preferences are applied. In the second example, Plug B finishes turning off after cancellation. The worker brings both plugs back up and leaves the receiver on throughout.

On the dial, choose Roku and quickly return to Shield. The panel shows which earlier request is pending and the maximum remaining wait. Volume and mute remain usable during an input change. Play and skip return once the selected input is confirmed. An unresolved earlier request gets one wait of `max_attempts * timeout_ms` with no resend. Use **Retry scene** after a timeout.

![Switching back to Shield while an earlier input request is pending](docs/screenshots/scenes/scene-replaced.png)

## Test a shutdown offline

Launch `puck.exe` without flags. Open **Switch test** in the side panel. **Previous** and **Next** browse the configured switches. Pick a mode to apply it or **Cancel** to leave things alone. One switch can have a fault at a time. The initial selection is the last protected switch, then a required shutdown switch or the first switch if needed. Empty rooms hide this control.

1. Choose **Lost** for Plug B. Choose **Scenes > All off**.
2. Plug A reports off. Plug B shows **?**. The dial identifies the missing device. The side panel shows **Audio off**, the attempt number and the wait reason. By default the worker tries three times, allowing four seconds each. If B stays unavailable, the worker stops with the Denon and TV on.
3. Choose **Switch test > Normal**, then **Retry scene**. The three-second countdown starts when the last plug reports off. Both must still report off in new reads at the deadline.
4. Choose **Shield** during the countdown to cancel shutdown. To see an automatic retry, start shutdown with **Stuck on** and select **Normal** after the first command. The next attempt finishes shutdown.

![Missing second plug during shutdown](docs/screenshots/scenes/scene-hold.png)

The [Rust scene planner](rust/app/policy/src/scene.rs) compares the chosen scene with current readings on each timer tick. It stops once they match, so the physical remote can take over. Both simulators start with independent TV power by default. [Rehearse a linked TV](#rehearse-tv-power-over-hdmi-cec) to see how the sequence changes. Real HDMI-CEC behavior, outlet assignments and timing still need verification. Live firmware and isolated rehearsals share the planner. Each supplies its own equipment adapter.

## Try Bluetooth media keys offline

Run `.\run.ps1 -Firmware -HidDemo` for the [emulated P4](desktop/firmware/README.md#bluetooth-media-keys) or `.\run.ps1 -HidDemo` for native Windows. The extracted Windows bundle also accepts `.\puck.exe --hid-demo`. Both builds use the same [pairing and key routing](rust/app/sim/src/hid.rs). The simulated devices appear below the puck in the browser and on the right in Windows.

The rehearsal starts on the Bluetooth page with a simulated Phone scene. It uses the embedded factory configuration. No radio, audio playback or network connection is used. Pairings last until you exit.

<img src="docs/screenshots/bluetooth/hid-confirm.png" width="48%" alt="Compare the dial and phone codes"> <img src="docs/screenshots/bluetooth/hid-phone.png" width="48%" alt="Clicker and center tap both target the simulated phone">

1. Select **Phone** on the dial, then **Choose puck** on the simulated player. Check the two numbers and tap **Codes match**. **Wrong code** lets you try a mismatch instead.
2. Choose **Clicker > Media clicker**. Try **Volume +** on the simulated clicker. It leaves the test open. Choose **Previous** to use that physical key for Play/Pause. The test press stays on the puck.
3. Open **Player**. The center tap and clicker now control the phone. Volume and mute stay with the Denon. Use **Scenes > Settings** for setup. Windows also has a **Bluetooth** shortcut. In **Bluetooth > Clicker**, tap **Button action** to change what the key sends, or **Change button** to learn another key.
4. Pair **Shield** as well. On the player, choose **Hold key**, tap **Scenes > Shield** on the puck, then choose **Release**. Only a new press can reach Shield, once the receiver input is confirmed. **Drop Shield** and **Drop clicker** exercise independent failures in the P4 demo.

To try [direct Bluetooth navigation](docs/player-navigation.md#direct-bluetooth-in-the-p4-demo), hold an arrow on the virtual keyboard. Choose **Drop Denon**, tap **Control Shield** on the dial and try the keypad. **Restore Denon** resumes automatic routing. All peers in this demo are simulated.

<img src="docs/screenshots/bluetooth/hid-clicker.png" width="48%" alt="Try a button on the simulated clicker"> <img src="docs/screenshots/bluetooth/hid-binding.png" width="48%" alt="The Previous button now sends Play/Pause">

The [emulated P4 test](modules/hid_remote/README.md#check-the-p4-without-a-radio) found that the SDK helper could send the next report to a clicker connected after the phone. The optional [NimBLE player adapter](modules/hid_remote/README.md#check-the-p4-without-a-radio) sent reports to the phone in both connection orders. See the [hardware backlog](docs/backlog.md#bluetooth-media-keys). The mock player supplies playback data. Whether the phone or a Shield app accepts the key still needs a physical trial.

### Rehearse a LAN outage

After pairing **Phone**, open **Player** and press **Drop LAN**. Automatic key routing stops immediately. The dial hides receiver levels, track details and playback progress. The Windows sidebar marks the last Denon observation expired after five seconds.

1. Tap **Connect Phone** if the player was saved but disconnected. Tap **Control Phone** to select it. Neither step sends a media key.
2. Tap the center for Play/Pause or the side sectors for Previous and Next. The clicker also works. The brief confirmation names the key sent. The app has no playback feedback during the outage.
3. Try **Drop phone > Link phone** or **Exit remote**. Either requires selecting **Control Phone** again. To test recovery, hold the clicker during **Restore LAN**, release it and press again. Only a fresh press reaches the recovered room route.

<img src="docs/screenshots/bluetooth/hid-offline.png" width="48%" alt="Receiver reading expired and phone ready for explicit selection"> <img src="docs/screenshots/bluetooth/hid-direct.png" width="48%" alt="Direct phone remote after a simulated Play/Pause key">

The outage affects only the simulated LAN. Volume, mute and scene changes stay disabled. A simulated phone key cannot operate the Shield. The simulator tracks playback only for the player attached to the room.

## Try the Denon controls offline

Run `.\build\Release\puck.exe --denon-demo` or `.\run.ps1 -DenonDemo` from the repo. In the unpacked Windows bundle use `.\puck.exe --denon-demo`. This mode needs no configuration, Home Assistant, network or hardware. It starts a simulated main zone at -45 dB with a **demo-only** ceiling of -30 dB. The separate `--denon` mode remains read-only.

![Simulated Denon controls](docs/screenshots/denon/denon-demo.png)

Click **Input**, **Sound mode**, **Compression** or **Dynamic Vol** to cycle the simulated receiver through its choices. The four rows show the last reported settings. The counter in the heading tracks requests. Switching inputs clears queued volume changes. This simulation lets you explore settings that may be unavailable together on real equipment.

Turn the rim, scroll, use the Up and Down arrow keys or click the two side sectors. Tap the speaker at the top or press M to mute. The large number stays at the last confirmed level while a request is pending. Normal responses arrive after a simulated 300 ms. Fast turns are grouped into bounded absolute requests.

| Try this | Expected behavior |
| --- | --- |
| Tap **Screen off** on the dial, then **Remote -2 dB**, then press Down once | Starting at -45 dB, the receiver moves to -47 dB in the dark. The dial checks the level and sends one request for -47.5 dB. |
| Tap **Screen off**, then **Drop reply**, then press Down once | The initial read is lost. After 1.2 seconds the turn expires. The request count stays unchanged. |
| Click **Drop reply**, then press Down once | One request takes effect. The acknowledgement is lost. After 1.2 seconds the display reads the simulated level again. The request count increases by one. |
| Click **Remote -2 dB** during a turn | The other remote takes over. Pending turns disappear. |
| Click **Go offline**, turn, then **Reconnect** | No old turns are applied when the connection returns. |
| Click **Standby**, turn, then **Power on** | The dial cannot wake the receiver. The previous actual level returns. |
| Turn up rapidly | Each request moves at most 3 dB and the ceiling stops further increases. |

While the screen is dark the demo pauses idle checks. A tap anywhere on the face only wakes it. A turn wakes it and displays the relative change while the new level is being read. Reverse the turn to cancel it. Switching inputs, entering standby or losing the connection clears the change.

<img src="docs/screenshots/denon/denon-wake.png" width="48%" alt="First turn waiting for a fresh level"> <img src="docs/screenshots/denon/denon-wake-expired.png" width="48%" alt="Expired turn with no additional volume request">

The [UI volume dial](rust/libs/confirmed-volume/README.md) groups turns, applies the configured step and ceiling, and tracks pending changes. The demo translates its requests into absolute volume and mute commands. The [Denon module](modules/denon/README.md) handles those commands alongside input, power, listening mode, compression, Audyssey settings and readback. Either module builds on its own.

## Observe the Denon directly

The [ESP32-P4 receiver test](modules/denon/README.md#emulate-the-receiver-test) boots a standalone image in Espressif's emulator. It reads a simulated receiver through the real ESP-IDF HTTP client. It needs no LAN or Waveshare board.

Open the Windows build from the repo with `.\build\Release\puck.exe --denon` or build and run with `.\run.ps1 -Denon`. In the extracted Windows bundle, use `.\puck.exe --denon`. No HA credentials are needed. The dial is read-only in this mode.

On a fresh checkout copy `config.example.json` to `config.local.json` in the root or beside the packaged executable. Set `denon.host` to the receiver's local IPv4 address or DNS name and check `denon.model`. The app only needs the `denon` section of the local file in this mode. It uses direct HTTP on port 8080 by default (`denon.port` overrides it) and checks the advertised model before polling.

The viewer shows power, input, dB, mute and listening mode before asking for audio and HDMI details. The dial shows the incoming codec, conventional channel count, sample rate and HDMI input and output formats when reported. The receiver's listening mode stays separately labeled. An HDMI resolution alone cannot identify the source video codec. The side panel reports compression, Dynamic Volume, Loudness Management and Dynamic EQ when available. In standby it labels the last settings and hides signal details. Power, playback, volume and scene commands are disabled.

The viewer polls the main zone about every two seconds and refreshes signal details on an active input about every four seconds. Changing the input or listening mode clears the previous signal. If diagnostics fail, the viewer still shows the latest main-zone response. If the main-zone read fails, it clears the display and tries again after five seconds. Each reading expires independently after six seconds.

The [standalone Denon module](modules/denon/README.md) also builds a console reader in `build\modules\denon\Release\denon_read.exe`. Run `denon_read.exe --zone HOST` for the main controls alone, or `denon_read.exe HOST` to include available diagnostics.

### Replay a Denon session offline

Run `.\build\Release\puck.exe --denon-replay .\denon.example.jsonl` from the repo root. In the Windows bundle, use `.\puck.exe --denon-replay .\denon.example.jsonl`. The included 22-second example is synthetic. Replay reads the file without opening the live configuration or contacting equipment.

Press **Space** to pause or resume. Turn the rim, use the wheel or press **Left / Right** to pause and move between completed readings. **Home** restarts the timeline. At the end, the last frame stays visible and Space restarts. The time under the puck is elapsed recording time.

<img src="docs/screenshots/denon/denon-replay.png" width="48%" alt="Offline Dolby Digital reading with separate listening mode"> <img src="docs/screenshots/denon/denon-replay-lost.png" width="48%" alt="Offline replay of a connection loss with power unknown">

| Sample time | What to look for |
| --- | --- |
| 2.500 s | Media Player reports PCM 2.0 with 1080p in and 2160p out. |
| 6.500 s | Selecting BD clears the old signal. Step once to see Dolby Digital 5.1 with HDR10 in and SDR out at 6.750 s. |
| 11.000 s | The input signal changes to PCM 2.0 and the range labels clear. The listening mode stays Dolby Surround. |
| 14.625 s | The read fails. Power and level become unknown. |
| 19.750 s | The main zone returns. Mute stays unknown until the next report. |
| 21.875 s | Confirmed standby shows the last level and hides signal details. |

### Record a receiver check

In [Webmin](docs/live-room.md#check-denon-audio-settings), record a minute of status readings and optionally compare HEOS playback. Review the timeline in the browser or download a JSONL file. Neither option records sound.

For a standalone recording, use the [direct viewer configuration](#observe-the-denon-directly) above. With the receiver in a known state, run `.\puck.exe --denon-record .\receiver.local.jsonl` in the Windows bundle. Use `.\build\Release\puck.exe` in the checkout. Choose a new filename each time. The app issues the same read-only queries as `--denon`. Close the window to finish, then run `.\puck.exe --denon-replay .\receiver.local.jsonl` to review the session.

Each line contains the relative completion time, read duration and parsed main-zone result or an unavailable flag. Diagnostic replies can add the signal, HDMI formats and audio settings. Unknown input names become stable labels such as `Input 1` within that session. The file excludes the host, raw XML, credentials, free-form errors and other zones. Receiver-supplied format and mode strings, factory input names, mute and volume remain visible. Review before sharing and use the Git-ignored `*.local.jsonl` suffix for private recordings. The normal viewer creates no recording.

Compare the timeline with the receiver's INFO screen. The dial and the offline tools share the [trace format](rust/desktop/src/recording.rs).

## Rehearse a single half-step

Run `.\run.ps1 -Firmware -DenonStepDemo` for the [Waveshare simulation](desktop/firmware/README.md#one-denon-step) with a receiver on the chip's own HTTP loopback. Use `.\run.ps1 -DenonStepDemo` or `puck.exe --denon-step-demo` for a native Windows rehearsal with an in-memory receiver. Both use the [same controller](rust/app/monitor/src/step.rs) and start at -45.0 dB. Neither connects to your room.

Tap **Arm one step** at the top of the dial. Within ten seconds, turn the rim down, scroll down or tap the highlighted lower sector. With a normal reply the display should change to -45.5 dB and lock. Restart to rehearse again.

![Offline Denon step rehearsal](docs/screenshots/denon/denon-step-armed.png)

Before requesting the step, tap **Cancel** or turn up to disarm it. In the Windows app, Escape or switching windows also disarms it. Further turns after the request do nothing.

### Optional live test on the AVR-X3900H

**Only `puck.exe --denon-step START_DB` can send the step to the configured receiver.** Use the private Denon settings described above. First compare `--denon` with the physical front panel while the main zone is already on, unmuted and quiet. Use the current negative dB reading for `START_DB`, in half steps from -79.5 to -0.5. This is the ceiling for this attempt. Skip the trial if the receiver uses a different scale or if the readings disagree.

The app starts locked. A fresh matching reading enables **Arm one step** on the Windows side panel. Turning down or tapping the lower sector requests a single absolute level 0.5 dB lower. The worker checks the model and main zone again. A second remote can still act between that check and the command. Leave other controls alone until the result appears.

To cancel, turn clockwise or press Escape. Losing window focus also
cancels a pending step. If **Checking** is already visible, wait for the
result. The worker can stop a pending request during its final check.
A command already sent can still take effect, and the trial never
sends a compensating volume increase.

- **Step confirmed** means the same input reported the target while still unmuted. Compare it with the front panel. If another remote then changes the level, the large number follows the receiver and the confirmed level appears separately.
- **No step sent** means the last check blocked the command.
- **Not confirmed** means the result is uncertain. Check the receiver before trying anything else.

Record the starting input and level, target, elapsed milliseconds, observed level and front-panel result. The log measures from your turn or tap, including the last main-zone check and any readback retries. After a lost reply, the worker reads the zone immediately and leaves the outcome unconfirmed.

The app never retries the write. It has no controls for volume up, power, mute, input or playback in this mode. It leaves the final level in place. Physical verification is still pending.

## Change one receiver setting

The separate `denon_set.exe` sends a live input, sound mode, compression or Audyssey change to an already-on X3900H and checks its readback. Run it without arguments to see the choices. See [usage and limits](modules/denon/README.md) before sending a request. The puck's one-step trial has no source or processing controls.

## Observe HEOS playback

Run the sample dial from the checkout after building or from the extracted Windows folder. The demo needs Python 3.11 or newer. It uses synthetic readings and plays no audio.

```powershell
python -B desktop\players\heos_view.py --demo
```

![HEOS player state, track position and remaining time](docs/screenshots/players/heos-playing.png)

The clock uses reported progress. A [station without timing](docs/screenshots/players/heos-station.png) has no percentage or countdown. Try `--display display.example.json` for different display preferences.

For a live comparison, install the [HEOS reader](modules/heos/README.md#setup-and-offline-checks). Substitute one known host and the player ID from `--list`. With only one player you can omit the ID. Add `--title` to include titles and artists.

```powershell
.\modules\heos\.venv\Scripts\python.exe -B modules\heos\heos_status.py receiver.example.test --list
.\modules\heos\.venv\Scripts\python.exe -B desktop\players\heos_view.py --host receiver.example.test --player-id 42
```

For the [combined receiver and player view](docs/screenshots/players/heos-room.png), [configure the Denon](#observe-the-denon-directly) and append `--denon-input "HEOS"` with the actual main-zone label. Changing inputs clears HEOS playback until the selected input returns and a new report arrives. The receiver still supplies volume, mute and audio signal. Playback on the phone's Bluetooth connection needs a [separate room check](modules/heos/README.md#check-phone-audio-in-the-room).

## Observe the LG directly

Try `puck.exe --tv-demo` in the extracted Windows folder or `.\build\Release\puck.exe --tv-demo` in the checkout. The read-only dial cycles every four seconds through two receiver inputs on the same TV port, a TV app, standby and two separate connection failures. It runs offline without Python or local settings. Use `--display .\display.example.json` to preview different display options.

![The receiver reports MPLAY while the demo TV reports HDMI3](docs/screenshots/players/tv-hdmi.png)

For a live comparison, first [pair the LG](modules/lg_webos/README.md#first-visit-to-the-tv) and [configure the Denon](#observe-the-denon-directly). From the Windows folder or checkout root run the following command.

```powershell
.\modules\lg_webos\.venv\Scripts\python.exe -B .\desktop\players\tv_view.py --paired
```

Change sources with the physical remote. The top of the dial shows the Denon input. The bottom shows the TV port or [foreground app](docs/screenshots/players/tv-app.png). Each reader can drop out independently. The dial sends no control commands. The two readings alone cannot establish which screen lit up or why an input changed. Pairing and input mapping in the room remain open.

Use the standalone [LG observer](modules/lg_webos/README.md) for the full identifiers if a long app name gets clipped. The [TV power rehearsal](#rehearse-tv-power-over-hdmi-cec) is a separate simulation.

## Observe the Shield directly

The [Android TV observer](modules/android_tv/README.md) talks to one Shield over the LAN without Home Assistant. It runs separately from `puck.exe`. With the Shield already on, pair once and follow changes while using the physical remote. From `modules`, after the documented Python setup, substitute the Shield's address for the example host.

```powershell
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli pair shield.example.test
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli status
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli watch
```

The observer shares its [client](modules/android_tv/README.md#using-the-client-in-another-program) with the room. Its saved pairing is separate from the [puck profile](docs/live-room.md#connect-the-room). It reports model, manufacturer, power and foreground app. It sends no key or media commands. A foreground app can be idle, paused or playing. The simulator's playback state stays separate. The module has been tested with synthetic reports. Pairing and app behavior on the installed Shield remain open.

### Try the Shield remote

Run `puck.exe --shield-demo` in the Windows bundle or `.\build\Release\puck.exe --shield-demo` in the checkout. Navigate four simulated apps using the arrows and OK. Try [pausing a clip](docs/screenshots/players/shield-pause.png), switching clips, going offline and returning Home. While a clip is paused, choose **Select Blu-ray** and try pressing Play. The [Shield keypad locks](docs/screenshots/players/shield-other-input.png). Select Shield again and the clip should still be paused. **Drop AVR** simulates a lost receiver connection. This runs without a LAN connection or local settings.

![Shield keypad next to the four simulated app tiles](docs/screenshots/players/shield-home.png)

After pairing, open a [manual remote preview](modules/android_tv/README.md#try-the-remote-on-the-dial) from the Windows project or bundle root.

```powershell
.\modules\android_tv\.venv\Scripts\python.exe -B .\desktop\players\shield_remote.py --paired
```

Preview shows power, the foreground package and your last tap. The command above works independently of the receiver. For a [preview with an input check](docs/screenshots/players/shield-linked.png), [configure the Denon](#observe-the-denon-directly) and append `--denon-input "Media Player"`. Replace the example with the exact input shown by `puck.exe --denon`. The dial checks the main zone again after each tap. A different input, standby, connection loss or a one-second timeout cancels the tap.

In either mode, append `--send` only for a visible trial with the audio low. OK and media keys may start playback. The only destination is the saved Shield. Volume and mute stay with the receiver.

### Try one paired wake

After pairing, run `.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli wake` from `modules` for a read-only preview. The [manual wake test](modules/android_tv/README.md#manual-wake-test) uses `--send` to allow one wake key only when Android reports asleep. It waits for a new power report. The simulator never runs this command. The installed Shield still needs a trial with the screen visible.

### Read Cast status without pairing

The optional [Cast status reader](modules/cast_status/README.md) checks the HDMI standby and active-input flags, Cast session and the player's own volume. After setup in `modules/cast_status`, run `.\.venv\Scripts\python.exe cast_status.py player.example.test` with the actual address. It only reads status. The [Shield room trial](docs/design.md#shield-wake-trial) explains what these fields can establish.

### Watch Cast playback on the dial

From the repo after building, or from the extracted Windows folder, run the offline demo with Python 3.11 or newer. It needs no device, configuration or third-party Python packages.

```powershell
python -B desktop\players\cast_view.py --demo
```

![Read-only Cast playback demo](docs/screenshots/players/cast-playing.png)

The demo cycles through playback, pause, a seek at 1.5x speed, a live stream, an absent session and a lost connection. The ring shows completion. The time below is the amount of media remaining. The player level and mute rows describe the Cast player. Receiver volume stays with the Denon.

To observe one known host, install the [Cast reader dependencies](modules/cast_status/README.md#setup-and-offline-checks) first. Replace the example host with the actual address.

```powershell
.\modules\cast_status\.venv\Scripts\python.exe -B desktop\players\cast_view.py --host player.example.test
```

Add `--title` to display reported titles. The viewer reads an existing Cast session and sends no player controls. Native Android apps can play without a Cast report. An app ID alone tells you neither what is playing nor which receiver input is selected. Missing data clears the previous media. The reader stops after three consecutive receiver failures. Close the window to end observation.

### Show Denon and Cast together

Run `.\build\Release\puck.exe --room-demo` from the repo or `.\puck.exe --room-demo` from the extracted Windows folder. This read-only demo needs no configuration, Python or network. Watch the dial switch to Blu-ray while Cast keeps playing, then switch back. The demo also shows a live stream and a dropped Cast connection.

![Room demo showing Denon signal and level alongside Cast playback and codecs](docs/screenshots/scenes/room-playing.png)

For a live check, configure the [Cast reader](modules/cast_status/README.md#setup-and-offline-checks) and the `denon` section of `config.local.json`. Select the Shield using the physical remote and copy the exact **Input** text from `puck.exe --denon`. Both the hostname and input below are examples.

```powershell
.\modules\cast_status\.venv\Scripts\python.exe -B desktop\players\cast_view.py --host player.example.test --denon-input "Media Player"
```

The Denon supplies the volume, mute, listening mode, incoming audio signal and HDMI readings. When the selected input matches, a new Cast report can add playback, remaining time and the player's reported codecs or media type. Add `--title` to include titles. These direct reads need no Home Assistant connection and send no control commands.

Switching inputs or losing the receiver clears the player details. A Cast report of HDMI standby or inactive input also hides them. Each feed expires after six seconds without a fresh reading. If Cast drops out, the Denon display keeps updating. This view cannot confirm that the TV is on or identify playback in a native app without a Cast session.

### Read Panasonic Blu-ray playback

The [Panasonic reader](modules/panasonic_bluray/README.md) reports playback and timing directly from one player. Try the offline dial with Python 3.11 or newer from the repo after building or from the extracted Windows folder.

```powershell
python -B desktop\players\disc_view.py --demo
```

The demo shows playing, paused, elapsed time without a duration, stopped, standby and a connection failure. For a combined example without Python, run `puck.exe --room-demo`. About nine seconds in, the receiver switches to BD and the disc clock replaces Cast progress.

![Simulated Blu-ray playback and Denon signal on the same dial](docs/screenshots/players/disc-room.png)

For a live check, run the [native viewer](modules/panasonic_bluray/README.md#native-viewer) in the folder containing `puck.exe`. Replace the example address with the player's local IPv4 address. The second command also needs the local Denon settings and its exact **Input** label in place of `BD`.

```powershell
.\puck.exe --panasonic 192.168.1.20
.\puck.exe --panasonic 192.168.1.20 --denon-input BD
```

The dial uses measured disc positions and shows remaining time only with a valid title length. A failed read clears playback and leaves receiver polling active. No remote keys are sent. The installed player's capabilities are still unverified.

### Follow the Denon input automatically

Use `puck.exe --room-demo` to try switching between Cast and Blu-ray offline. The demo uses the same input selection code as the live viewer. Add `--display .\display.example.json` to [preview a dial with elapsed time](#preview-the-read-only-dial).

For live observation, put the receiver address and model in the `denon` section of `config.local.json`. Run `puck.exe --denon` and use the physical remote to select each player. Copy the two different **Input** labels exactly, including spaces. Close that viewer before starting the combined one.

From the repo or extracted Windows folder, set up one Python 3.11+ environment with the two existing reader requirements. Skip these two commands if the environment is ready.

```powershell
python -m venv desktop\.venv
.\desktop\.venv\Scripts\python.exe -m pip install -r modules\cast_status\requirements.txt -r modules\panasonic_bluray\requirements.txt
```

Replace the two example hosts and input labels in this command. Add `--title` if you want Cast titles.

```powershell
.\desktop\.venv\Scripts\python.exe -B desktop\players\room_watch.py --cast-host player.example.test --cast-input "Media Player" --disc-host disc.example.test --disc-input "BD"
```

Leave the window open and change inputs with the remote. The dial follows the next main-zone reading. On other inputs it shows the receiver alone. Standby or loss of the receiver clears playback and suspends both players' status checks. A late response from an earlier selection is discarded, even if you switch back quickly.

After three consecutive read failures the affected reader stops. Select a different input and return, or reopen the viewer, to try again. A native Shield app may have no Cast session to report. This viewer sends no control commands, needs no Home Assistant connection and saves no playback history.

## Illustrated remotes

Run `cmake --build build --config Release --target remote_gallery` and open `build/remotes.html`. The [offline library](modules/image_remote/README.md) has full handset layouts for Denon, LG, Panasonic UB420 and UB450, and NVIDIA Shield. Tap a key to check the outline and planned action. The preview cannot send commands.

## Closet infrared controller

### Identify an IR remote

Run `.\build\Release\puck.exe --ir-picker-demo` or `.\puck.exe --ir-picker-demo` in the extracted Windows folder. Choose **Start with Power > Sample Power > Sample Vol + > TV > Aster**. Tap the result for the related models. Use Back to change an answer. No hardware, network or Python is required for the demo.

![The guided picker chooses a second button](docs/screenshots/ir/picker-press.png)

Missing the handset? Try **Choose by brand > Aster > TV > See candidates > Filter by button > Play > Add a button > Menu**. Only the Panel 100 family lists both. **Clear filters** keeps your earlier answers. See the [Panasonic, Denon and LG examples](docs/ir-catalog.md#filter-by-listed-buttons) for the full database.

The new [guided picker](docs/ir-catalog.md#guided-identification-with-beamhound) uses [Beamhound](https://github.com/bfeller/beamhound/tree/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7) to choose one useful question at a time. It can read saved Athom presses, listen through the optional desktop helper or begin with a brand. It never sends IR. The Windows bundle includes `ir/flipper.bin` for broad identification. The separate OpenInfrared finder below remains available for discrete functions.

### Browse remotes offline

Use the [OpenInfrared catalog and device search guide](docs/ir-catalog.md) to compare Denon, Panasonic, LG and Roku candidates. Build the optional menu after configuring the normal desktop build.

```powershell
cmake --build build --config Release --target ir_catalog
.\build\Release\puck.exe --ir-catalog .\build\ir\menu.json
```

In the extracted Windows bundle run `.\puck.exe --ir-catalog .\ir\menu.json`. Choose **Denon AVR > Find by function > Inputs and presets > INPUT... > INPUT B...** to see Blu-ray and Bluetooth candidates. Choose a remote family directly if you know it. Scroll below Roku for **Browse by brand**, **Match examples**, **Trial examples**, **Update examples** and, after a preview, **Recent buttons**. Back restores the previous list. Keep `brands.jsonl` beside `menu.json` for the full directory. This launch adds **IR remotes** to the bottom of Settings. It cannot send a code. Use the [standalone importer](modules/closet_ir/README.md#look-up-a-button-in-openinfrared) for full-database search or saving a candidate. The build archive is pinned, verified and cached outside source control.

At the bottom of a key preview, choose **Link to Home** and a **Save to** position. This updates one simulator button in `config.local.json` and backs up the previous settings. Tapping the linked button previews its identity without sending IR. To link a [learned button](docs/ir-catalog.md#link-an-ir-button-to-home), open the private library with `.\build\Release\puck.exe --ir-catalog .\modules\closet_ir\commands.local.json` instead.

Try **Match examples > Shared LG keys** to see how two families can explain the same two keys. For a real [two-button comparison](docs/ir-catalog.md#match-two-learned-buttons), save two short presses of each button first. The matcher runs offline and generates a separate result menu.

Open **Trial examples > 3. Back** to compare an expected action with the wrong effect. The [private trial journal](modules/closet_ir/README.md#test-one-saved-button-and-keep-the-result) lets you prepare one learned or imported button, test it separately and record the observation. [Review the results on the dial](docs/ir-catalog.md#review-ir-trials-on-the-dial) without loading the database or connecting to the blaster.

To prepare a small offline set for the P4, [build a private manual button pack](modules/closet_ir/README.md#build-a-private-manual-button-pack) from selected successful trial numbers. Add [`--layout config.local.json`](modules/closet_ir/README.md#bind-home-positions-to-a-manual-pack) to match Home IR positions to those trials. The C++17 lookup works without the desktop database. It cannot transmit or trigger a scene.

Open **Update examples > demo.power** to see how a power key can gain a toggle alias even when its signal stays the same. [Review your saved imports](docs/ir-catalog.md#review-catalog-updates) against the pinned OpenInfrared archive offline. This leaves saved buttons and trial records untouched.

### Learn from the closet node

[AR01V3 firmware, learning instructions and fallback policy](modules/closet_ir/README.md) live in `modules/closet_ir`. This is a separate ESPHome node already installed in the media closet. Its Python client uses the encrypted local API directly. From the repo root, `python -m modules.closet_ir.cli send NAME` previews a saved button. Both `send` and `replay` require `--transmit` for physical output. The [standalone client and offline matcher](modules/closet_ir/README.md#reuse-in-another-remote) can run independently. The Windows simulator remains isolated from real IR output. Home Assistant still handles the ESPHome subwoofer switches.

## Try it

If the project has already been built, double-click `build\Release\puck.exe`. In the bundled Windows download, extract the whole folder and open `puck.exe`. The offline wheel can start with no configuration files beside it.

| Action | What happens |
| --- | --- |
| Outside Settings, scroll, drag the rim or click either volume button | Adjusts simulated Denon volume by 0.5 dB per step, up to 3 dB per request. The default demo range is -80 to 0 dB. |
| Tap the top segment or press M | Toggles mute. |
| Tap the center on Home or press Space | Plays or pauses the current player when available. |
| Tap left or right | Changes the mocked track or chapter for the current source. |
| On Home or the keypad press the arrows, Enter, Esc or Home | Sends a single [navigation key](docs/player-navigation.md) to the confirmed player. Use the wheel for volume. |
| Tap **Scenes** or press S | Opens the picker. Choose **Home** to go back without a scene change. |
| Tap **Settings** in the picker | Opens a scrollable list. Tap a row to change its value. |
| Tap **All off** in the scene picker | Turns off both simulated subwoofer plugs, waits three seconds and then powers down the receiver and TV. Pick a scene during the delay to cancel shutdown. |
| Click **Screen off** | Blanks the panel. A touch only wakes it. A turn also adjusts volume if a scene is active. **Shake** models an IMU event. |
| Click **+4 hours** | Advances the simulation clock. A device reporting on or an unfinished scene inhibits deep sleep. Missing readings and a stopped worker let the idle timer run. Use **Wake** or W to resume. |

To try a missing reading during idle, choose **All off**, wait for standby, then choose **Switch test > Lost** on Plug B. Click **+4 hours**. The dial can sleep even with the unknown plug. Wake it to see the warning. Repeat with Plug B lost during shutdown. The receiver stays on and keeps the puck out of deep sleep.

The demo starts during a Shield session. Try **Scenes > All off**, wait for standby, then select **Phone**. Watch the Denon select Bluetooth, the TV stay off and the subwoofers come on after the delay. The titles, formats, input names and durations in this mode are samples. No media is played.

## Code layout

| Directory | What belongs here |
| --- | --- |
| [rust](rust/README.md) | Product, simulator, desktop tools, protocol clients, reusable crates and SDK adapters |
| [src](src/) | Factory JSON, build metadata and the RAM display fixture |
| [modules](modules/) | Webmin assets, IR data, setup tools, independent fixtures and module guides |
| [hardware](hardware/) | Waveshare board setup, ESP-IDF profiles and release packaging |
| [desktop](desktop/README.md) | Windows tools, emulator host and local file access |
| [tests](tests/) | Cross-module tests and board fixtures. Unit tests live under each component's own `tests/` folder. |
| [third_party](third_party/README.md) | Dependency versions, acquisition, build integration and interpreter selection |

Start with [the page painters](rust/app/panel/src/pages/) for a page change, [public configuration](rust/app/config/src/) for settings, [the live dial](rust/app/controller/src/live/) for input and [the firmware controller](rust/app/product/src/board/) for device integration.

[Third-party dependencies](third_party/README.md) lists the libraries and setup commands. Edit [the pins](third_party/versions.json) in one place. Run `python third_party/deps.py updates` for a read-only upstream comparison or `python third_party/deps.py check` for an offline consistency check.

## Format and lint

Run `.\lint-all.ps1` from the repo root in PowerShell to format and check the project. It runs every check and reports any failures together. For read-only checks, use `.\lint-all.ps1 -Check`. Each script also works on its own.

```powershell
.\lint-cpp.ps1       # clang-format in place, then Cppcheck
.\lint-rust.ps1      # Workspace rustfmt and offline Clippy
.\lint-python.ps1    # Ruff safe fixes, formatting and checks
.\lint-js.ps1        # ESLint fixes, Prettier and ESLint checks
.\lint-html.ps1      # Prettier and html-validate, including page fragments
```

The scripts check tracked and new non-ignored source files, including tests. They also flag non-ASCII text in source files and Markdown. Ignored builds and installed dependencies are skipped. Review the resulting diff before committing.

The C++, Python and web checks offer to install missing tools. `-Check` fails on findings, formatting drift or missing tools without prompting. Add `-Install` to either mode to accept tool downloads automatically, for example `.\lint-all.ps1 -Check -Install`.

- Rust uses the [workspace toolchain](rust/rust-toolchain.toml) through rustup and Python 3.11+. Install rustup first. Use `-Install` to install that version and its components. Clippy checks the host workspace including tests. See [Rust checks](rust/README.md) for the separate target builds and package tests.
- C++ and Python use the pinned packages in `build/lint`. Installation uses Python 3.11+ with venv and pip.
- JavaScript and HTML need Node.js 22.22+ on the 22.x line or 24.8+ with npm or pnpm. Both use the same locked npm dependencies under `third_party/web/node_modules`. HTML formatting leaves embedded firmware and script placeholders for the packager. Lint the original JavaScript files before packaging.

Cppcheck analyzes headers through their source files with exhaustive warning, style, performance, portability and inconclusive checks. The SDK stand-ins in `tools/lint/cppcheck.h` let it run without an ESP-IDF installation. Keep running the desktop tests and the relevant firmware builds when changing code.

## Build and test

Use Windows x64, Visual Studio 2022 with Desktop development with C++, CMake 3.24 or later and PowerShell. Install the [pinned Rust toolchains](rust/README.md#prepare-once). Cargo resolves the Rust dependencies from the lockfile. CMake retrieves the pinned LVGL and optional [Beamhound core](rust/libs/ir-picker/README.md) archives. Set `-DPUCK_BEAMHOUND=OFF` for a desktop build without the guided picker. The portable and console-only builds skip it automatically. Later launches of the executable need no build tools or downloads on this PC.

```powershell
Set-Location C:\local\waveshare_p4_media_control
.\run.ps1 -Test
.\run.ps1 -NativeDemo
```

The script looks for CMake on PATH, in Visual Studio and in the local vcpkg tool cache. Close the simulator before relinking. With Python 3 available, CTest also runs a loopback-only mock HA server and checks the compiled HTTP client. The optional LG, Android TV, Cast, HEOS and Panasonic tests run when CMake finds their individual Python environments. Pass `--capture` to `puck_tests` to save PPM snapshots. No ESP-IDF setup is required for the desktop target.

To run the portable input, timing, volume and [headless scene worker](modules/room_sim/README.md#run-without-a-display) tests, use a separate build folder. This skips the external graphics libraries. The [Rust workspace](rust/README.md) supplies the controller, worker scheduling and tests. Cargo needs its registry cache or network access for the initial build.

```powershell
cmake -S . -B build/core-only -DPUCK_CORE_ONLY=ON
cmake --build build/core-only --config Release
ctest --test-dir build/core-only -C Release --output-on-failure
```

For offline console tools and portable tests, build the Rust configuration and planning tools without graphics.

```powershell
cmake -S . -B build/plan-only -DPUCK_PLAN_ONLY=ON
cmake --build build/plan-only --config Release
ctest --test-dir build/plan-only -C Release --output-on-failure
.\build\plan-only\Release\puck_plan.exe
```

### Full test setup

For a fresh Windows checkout, start in the repository root with the build tools above and Python 3.12 on PATH. The ordinary `.\run.ps1 -Test` runs the available tests. To require every client, install the six client environments and the PC host environment once and run `-TestAll`.

```powershell
.\third_party\setup.ps1 -Clients
.\run.ps1 -TestAll
```

The first installation downloads Python packages and their dependencies from your configured package index. Each module pins its direct client in `requirements.txt`. Transitive packages are resolved at install time.

| Module | Direct client |
| --- | --- |
| Closet IR | `aioesphomeapi==46.35.1` |
| LG webOS | `aiowebostv==2.0.3` |
| Android TV | `androidtvremote2==0.3.3` |
| Cast status | `PyChromecast==14.1.1` |
| Panasonic Blu-ray | `panacotta==0.2` |
| HEOS playback | `pyheos==1.0.6` |

On a fresh build, CMake fetches the enabled third-party archives listed above from GitHub. After setup, repeat `.\run.ps1 -TestAll` in the same checkout. It checks the Python interpreters selected by CTest, verifies the client versions and requires the ESPHome infrared model types. This catches a missing or incompatible client before the two transmitter tests can be skipped. The PC host tests use their own environment and temporary profiles.

The [All off test](docs/switch-subscenes.md#rehearse-all-off) checks the dial log against the requests received by local Home Assistant and Denon servers. The [shutdown test](rust/checks/src/bin/scene_shutdown.rs) checks the room policy through interrupted shutdowns. The `denon_step` test drives a hidden copy of the executable with a temporary, loopback-only config. The additional real-catalog rehearsal is opt-in and runs with `.\build\Release\puck_tests.exe --ir-catalog .\build\ir\menu.json`. The standalone `face_press_release` check holds a simulated finger down while the dial changes pages. The tests use mock devices and loopback servers. They require neither `config.local.json` nor pairing data.

The simulator tests render and check the display on every run. To save the PPM screenshots for visual review, run the following from the repository root after building. The files go in `build`. The example `build\dial-preview.json` is still generated by the ordinary test run.

~~~powershell
.\build\Release\puck_tests.exe --capture
~~~

Place `--capture` before `--ir-catalog` or `--ir-picker` to include the corresponding optional screens. See the [desktop test guide](desktop/README.md#build-and-tests) for the individual test files.

For individual IR results, open `modules\closet_ir` and run `.\.venv\Scripts\python.exe -B -m unittest discover -s tests -v`.

## Local configuration

With no `config.local.json`, the wheel starts with the [embedded factory configuration](src/defaults/README.md). A checkout uses the project root for local settings. A standalone Windows copy uses the folder beside `puck.exe`. For an editable copy of the built-in wheel, run the following from the project root.

```powershell
.\build\Release\puck_config.exe defaults | Set-Content -Encoding utf8 candidate.local.json
.\build\Release\puck.exe --config candidate.local.json
```

Restart the preview after edits. [config.example.json](config.example.json) is a complete example with connection placeholders. The simulator does not load that file automatically. Changing demo settings never controls equipment.

The optional `scene_worker` settings are `max_attempts` (default 3, including the first try) and `timeout_ms` (default 4000). Set `max_attempts` to 1 for a single try. Each unresolved device or audio setting gets its own allowance. A missing receiver reading preserves the input retry count. An accepted write blocks further commands and scene completion until it finishes or exhausts the remaining device allowance. A new scene replaces the current request.

### Preview reusable switch groups

See which switches each scene would request with the [version 4 example](docs/examples/switch-scenes.proposal.json).

```powershell
.\build\Release\puck_config.exe switches .\docs\examples\switch-scenes.proposal.json
```

Under **Blu-ray**, look for **Lamp off** before setup and **Audio on** after the receiver confirms the route. **Shield** shares Audio on and leaves the lamp alone. **All off** requires both subwoofers off. The [switch plan guide](modules/switch_plan/README.md) covers timing, feedback and generating the same plan for firmware.

This command only reads the named file. It sends no commands and saves no settings. Use [the offline planner](#rehearse-named-switches) to simulate the transitions. To try the same example on the Windows dial, use `.\build\Release\puck.exe --config .\docs\examples\switch-scenes.proposal.json`. It starts on the first tile when `demo.initial_scene` is omitted.

### Define the scene picker

Version 4 uses a top-level `scenes` array. Put one to four items in reading order, across the top row first. This is the default button order. Use [page definitions](#configure-page-buttons) to move a button without reordering the scenes. Missing targets leave blank, inactive tiles. The default center button requests **All off** for both subwoofers, the receiver and the TV.

For example, replace the `scenes` array in the example file with the array below and set `demo.initial_scene` to `"movie"`. Both choices control the Shield. Home can show Shield playback without guessing which preset is in use. Selecting Late night turns off the subs and increases compression. If two presets on one input name different players, playback waits for a deliberate choice.

```json
[
  {
    "id": "movie", "label": "Cinema",
    "receiver": "on", "tv": "on", "input": "Media Player",
    "after_route": ["audio_on"], "playback": "shield",
    "audio": { "mode": "auto", "compression": "off" }
  },
  {
    "id": "late-night", "label": "Late night",
    "receiver": "on", "tv": "on", "input": "Media Player",
    "before": ["audio_off"], "playback": "shield",
    "audio": { "mode": "auto", "compression": "high" }
  }
]
```

```powershell
.\build\Release\puck_config.exe check candidate.local.json
.\build\Release\puck_plan.exe --config candidate.local.json movie late-night movie
.\build\Release\puck.exe --config candidate.local.json
```

| Field | Meaning |
| --- | --- |
| `id` | Unique name for the planner and `demo.initial_scene`. Use lowercase letters, digits, underscores and hyphens. A leading hyphen and the name `off` are reserved. Use `off` as the initial scene to open the picker. |
| `label` | Short text on the tile. The dial shortens long text to fit. IDs and labels are included in exports. |
| `receiver`, `tv` | Each takes `on`, `off` or `leave`. Leave keeps the current power state. |
| `input` | Optional Denon input. Names and codes such as `Media Player` and `MPLAY` are equivalent. Omit it to leave the input unchanged and disable transport. |
| `ensure` | Optional [named goals](docs/json-controls.md#scene-properties) for receiver input and compression. Add [`tv.input`](docs/json-controls.md#check-the-lg-input) here to wait for the LG port carrying the receiver before running `after_route`. |
| `before` | Optional list of sub-scenes to finish on entry. `["audio_off"]` silences both subs even if the receiver stays on. |
| `after_route` | Optional list to run after power and input are confirmed. `["audio_on"]` starts the factory subs after the receiver delay. Omit a group to leave those switches alone unless the receiver guard applies. |
| `playback` | Destination for play, pause, previous and next, and the tile icon. Choose `disc`, `shield`, `roku`, `phone` or `none`. Playback waits for a confirmed route. |
| `audio` | Optional [Denon preferences](modules/denon/README.md) for mode, loudness, compression, Dynamic EQ and Dynamic Volume. Omitted preferences are left alone. |

Set `receiver` to `on` when specifying an input, requesting subwoofers on or setting audio preferences. Volume and mute stay under manual control. The simulator also accepts custom route names. The simulator, editor and firmware use version 4 wheel layouts.

The worker checks power, routing and the subwoofer switches first. It then checks each requested setting against the reported value, starting with sound mode. It skips unavailable settings and shows the first one on the dial and side panel. To see this, try `"compression": "high"` in the Phone audio object. The simulated Bluetooth source has no compression setting. The example presets only affect the simulator.

### Save the display options

Start `puck.exe` without flags. **Scenes > Settings > Save display** updates the two timers and four switches in `config.local.json` next to the example file. The first save can create the local file from the example. The simulator rereads the file on each save, preserving other fields such as button positions, scene routes and connections. A save with no changes keeps the recovery copy. Use one editor at a time.

| Settings row | Field under `display` | Default in the example |
| --- | --- | --- |
| Screen off | `dark_after_seconds` | 60 |
| Deep sleep | `deep_sleep_after_minutes` | 240 |
| Playback time | `elapsed_time` | `false` shows remaining time |
| Volume ring | `volume_ring` | `true` |
| Audio format | `show_audio` | `true` |
| Video format | `show_video` | `true` |

The last four fields are optional booleans. Omitted settings use the factory defaults. Both **Save display** and the [settings editor](#preview-and-recover-simulator-settings) use the same one-step recovery file. Review `puck_config.exe restore` before using `--save` because recovery includes the previous simulator scenes as well as the display.

### Customize the dial theme

Set `display.theme` in your local configuration. To start small, change `display.theme.colors.accent` to `"#FFBB65"` and reopen the simulator. Removing `theme` restores the default appearance. The [theme reference](modules/page_config/README.md#dial-themes) lists the color roles, built-in Montserrat sizes, button rounding and progress bar height.

Try the amber palette from [display.example.json](display.example.json) with the viewer command below. To use it across Home, Scenes, Settings and the IR menus, copy just its `theme` object into `display` in a full config. Preview that file with `puck.exe --config FILE`. The settings editor validates, exports and restores themes. **Save display** on the dial edits only the six controls above.

### Preview the read-only dial

Compare the same Cast session with remaining and elapsed time. Run the following from the repo root after building. In the extracted Windows folder replace `.\build\Release\puck.exe` with `.\puck.exe`.

```powershell
.\build\Release\puck.exe --room-demo --display .\display.example.json
```

<img src="docs/screenshots/scenes/room-playing.png" width="48%" alt="Default dial with volume ring, video details and 1 minute 31 seconds remaining"> <img src="docs/screenshots/scenes/room-elapsed.png" width="48%" alt="Same dial with 1 minute 9 seconds elapsed, the audio signal and no video lines or volume ring">

The screenshots show the clock choices in the default colors. The example file also applies an amber theme and hides the meter and video details. Volume, mute, playback status, warnings and the receiver's audio signal remain visible. The sidebar keeps its diagnostic fields. The same preferences follow the switch to Blu-ray. A missing duration still leaves the percentage and remaining time blank.

**Live viewers** read the four display switches and theme from `config.local.json` at launch when they already use that file. This includes Denon observation and recording, the Home Assistant observer, and the room viewers with one or two players. Use **Scenes > Settings > Save display** in the normal simulator, then reopen the viewer. Timers, button layout and simulated volume limits stay with the simulator.

**Offline and standalone viewers** use the defaults unless you give them `--display FILE`. Use the example or a file with your saved choices. They use the display switches and theme from the supplied JSON and never save changes. The offline Shield keypad, Denon dial and one-step demos also accept `--display FILE` for their theme. The standalone Cast and disc launchers also accept this option with `--host` when used without `--denon-input`.

```powershell
.\build\Release\puck.exe --denon-replay .\denon.example.jsonl --display .\display.example.json
python -B desktop\players\cast_view.py --demo --display .\display.example.json
python -B desktop\players\disc_view.py --demo --display .\display.example.json
```

**Audio format** controls the Denon listening mode and signal, the HA sound mode and audio-only Cast formats. **Video format** controls HDMI and Cast video formats. A combined Cast codec list stays together. A title, playback state or standby message can still appear with both formats hidden.

### Rearrange the dial and try it without saving

Run `.\run.ps1 -Test` once in the repo to build the simulator and generate a sample with a different layout. Open it in a separate offline window.

```powershell
.\build\Release\puck.exe --config .\build\dial-preview.json
```

In the extracted Windows folder, use `.\puck.exe --config .\dial-preview.json`. Scenes is at the top, mute is on the right and Roku is in the upper left of Scenes. Turn the rim down a few steps, then back up to see **Maximum volume** at -35.5 dB. Closing the preview leaves the local settings alone.

<img src="docs/screenshots/players/custom-player.png" width="48%" alt="Scenes at the top and mute at the right"> <img src="docs/screenshots/scenes/custom-scenes.png" width="48%" alt="Roku in the top left and Shield in the bottom right">

### Configure page buttons

The top-level `pages` object maps button positions to actions on Home, Scenes, Settings and the player keypad. See [the factory bindings](src/defaults/pages/) and [how to edit or restore a page](src/defaults/README.md#edit-one-page). Edit your local copy and restart the native Windows simulator to try a new layout. Rebuild the [board preview](desktop/firmware/README.md#preview-one-wheel) to embed a change in firmware.

For separate Play and Pause buttons and a direct link to Shield, try these bindings in `pages.home`.

```json
{
  "top": { "action": "scene.select", "scene": "shield" },
  "left": "pause", "right": "play",
  "bottom": { "action": "page.open", "page": "scenes" }, "center": "none"
}
```

`play` and `pause` each request one state. The default `play/pause` toggles playback. A shortcut uses the scene ID and shows the current label. Playback and mute still require the available player and receiver controls. Choose `"follow player"` or `"off"` with `pages.keypad.keyboard`.

In `pages.scenes`, [choose a scene by ID or position](modules/page_config/README.md#scene-picker) for each tile. You can also swap Home and Settings or remove the All off button. Change the order and length of `pages.settings.rows` to choose which settings appear. The app adds Switches, IR remotes, Save display and Restore defaults when available. See the [page format and action list](modules/page_config/README.md) for allowed positions and examples.

Run `.\build\Release\puck.exe --config .\docs\examples\shield-keypad.json` or [try the same example on the emulated P4](desktop/firmware/README.md#try-the-player-keypad). Tap **Player keypad** at the top. Use `pages.keypad` to move the four corner buttons or hide one. The `"player keypad"` shortcut opens only for supported players. Back and Home go to the player. **Done** returns to the dial. In the live room and Webmin, [Use PC keys](docs/live-room.md#use-the-dial) lets you navigate straight from Home.

The Home ring accepts [Denon Dynamic Compression buttons](modules/page_config/README.md#equipment-buttons). Assign fixed levels in `pages/home.jsonc` or the offline simulator's **Edit buttons** form. In the live P4 firmware, a tap can change the paired receiver. A disabled button shows the reason. The dial checks the level before retrying and leaves the saved scene alone.

Home ring positions also accept an [IR button object](modules/page_config/README.md#ir-buttons). Try `.\build\Release\puck.exe --config .\ir-buttons.example.json` to preview Denon Info, Panasonic Top Menu and a synthetic sample press. For the same buttons on the [emulated P4](desktop/firmware/README.md#try-ir-buttons), run `.\desktop\firmware\build.ps1 -Preview .\ir-buttons.example.json` and open `build\Media-puck-preview.html`. Both versions log the selection offline. Neither sends IR.

Use `pages.home` for the four ring positions. Assign `scenes` to open the scene chooser.

In the [live room](docs/live-room.md#use-the-dial), open **Denon receiver > Volume limit** after checking the level on the receiver. The form and `room.jsonc` use the same `volume_ceiling_db` setting. The default `null` keeps volume and mute disabled. A limit from -79.5 to 0 in half-dB steps enables both controls.

`demo.volume.min_db` and `demo.volume.max_db` bound the simulated room in 0.5 dB increments. They default to -80 and 0 dB. Choose a range within those limits with the minimum below the maximum. The room starts at -32 dB or the nearest allowed level. The meter spans the selected range. These settings have no effect on a physical receiver or the separate `--denon-demo` mode.

`--config FILE` accepts a single simulator configuration, ignores all connection settings and cannot be combined with observer modes. A preview is read-only on disk. Restart the preview after editing the file.

### Preview and recover simulator settings

Use `.\build\Release\puck_config.exe` from the repo root. In the extracted Windows folder, use `.\puck_config.exe`. The tool and the dial use the same scene parser. It works in the current directory and never contacts equipment.

Use `candidate.local.json` from [Local configuration](#local-configuration) or make a private copy of your current configuration. Edit a timing, button, volume or scene preference in that copy. These commands only check, rehearse and preview it.

```powershell
.\puck_config.exe check candidate.local.json
.\puck.exe --config candidate.local.json
.\puck_plan.exe --config candidate.local.json off shield off
.\puck_config.exe apply candidate.local.json
```

**Apply uses a complete set of simulator settings.** It replaces display timing and switches, button assignments, simulated volume bounds, switch definitions, sub-scenes, the receiver guard, the new-scene template, worker limits, the starting scene and the entire scene array. Omitted display switches, button groups and volume bounds return to their defaults. Omitting an input or audio preference clears that preference. The destination is always `config.local.json`. Without a local file the comparison starts with the embedded factory settings. The tool preserves existing Denon and Home Assistant connection settings and ignores those sections in the candidate.

| Command | Effect |
| --- | --- |
| `.\puck_config.exe links` | Inspect public switch roles and their local assignment status offline. Entity IDs stay hidden. |
| `.\puck_config.exe defaults` | Print this build's factory settings without opening local files. |
| `.\puck_config.exe restore-defaults` | Preview replacing your wheel settings with the built-in ones. |
| `.\puck_config.exe restore-defaults --save` | Save the factory wheel, preserving device connections and a recovery copy of the prior valid wheel. Restart the simulator. |
| `.\puck_config.exe apply candidate.local.json --save` | Save the previous valid scenes in `config.previous.local.json`, then replace the local file. Restart the simulator. |
| `.\puck_config.exe restore` | Preview recovery using the current connection settings. |
| `.\puck_config.exe restore --save` | Undo the last save or reset. Keep the recovery copy. |
| `.\puck_config.exe export` | Print version 4 JSON with public switch definitions, scene IDs, labels and catalog references. Local Home Assistant assignments stay private. Embedded IR buttons become `none` to keep private recordings out of the export. Custom input names become numbered aliases. |

**Volume permissions stay local.** The offline tool writes `volume_ceiling_db` as `null` in exports and recovery copies. Applying a layout or restoring a backup preserves the current valid wheel's limit, even if an older file carries a higher value. Factory reset and recovery without a valid wheel leave volume control disabled. These commands operate on `config.local.json`. They leave the [running room's USB files](docs/live-room.md#use-the-dial) alone.

Start a fresh simulation in an empty folder with `puck_config.exe defaults` or use `--config FILE` with a separate version 4 layout. The editor rejects unsupported wheel versions, including during reset. It leaves the old files alone. An unversioned connection-only file can receive scenes without losing the connection details. That first save has no previous scenes to back up.

A save stages the replacement in the same directory and renames it into place. If the active file is locked, the save restores the previous recovery copy and discards the staged changes. Use one editor at a time. Recovery can repair invalid scene values in a readable JSON object. If the file has broken JSON syntax, fix that first so the tool can preserve unrelated settings. Keep local files private, including the recovery copy with its original route names. To share a rehearsal, export to a new file and run it through the planner.

```powershell
.\puck_config.exe export | Set-Content -Encoding utf8 -LiteralPath shared-scenes.json
.\puck_plan.exe --config shared-scenes.json shield roku off
```

## Check switch assignments offline

From the repo root, check the example room against its fictional assignments with this command.

```powershell
.\build\Release\puck_config.exe links .\docs\examples\switch-scenes.proposal.json .\docs\examples\home-assistant-links.example.json
```

With one file, the tool reads both the room and its assignments from that file. With no files, it checks `config.local.json` in the current directory, using the factory room when needed. **Linked** means the role has a valid explicit assignment. It says nothing about reachability or wiring. The [mapping guide](docs/switch-subscenes.md#check-private-assignments-offline) explains missing and unused roles. The command needs no token, makes no requests and saves nothing.

## Observe Home Assistant

1. In Home Assistant, identify the Denon **main zone** and LG `media_player` entities. Check their attributes under Developer Tools > States. Do not use a HEOS player as the receiver entity.
2. In `config.local.json` replace `home_assistant.origin` with the trusted HTTPS origin of your HA server, including its port if needed. Set `denon` and `lg` to their entity IDs. Optionally set `player` to one media player and `subwoofers` to an array of distinct `switch` entity IDs. With empty optional fields, the observer requests only the Denon and LG.
3. Use a dedicated non-admin HA account and a revocable long-lived token. The client is read-only by design. The token still has the permissions of its owner. Keep it out of files and chat. In PowerShell, from the repo root, run the following with an existing build.

```powershell
$secret = Read-Host 'Home Assistant token' -AsSecureString
try {
    $env:PUCK_HA_TOKEN = [System.Net.NetworkCredential]::new('', $secret).Password
    & .\build\Release\puck.exe --observe
} finally {
    Remove-Item Env:PUCK_HA_TOKEN -ErrorAction SilentlyContinue
    $secret.Dispose()
}
```

For the packaged build use `& .\puck.exe --observe` in that snippet. The build script also accepts `.\run.ps1 -Observe` when `PUCK_HA_TOKEN` is already set. Prefer launching the executable directly so build tools never inherit the token.

The observer uses Windows certificate validation, rejects redirects, and permits plain HTTP only at `127.0.0.1` for local tests. It uses only `GET /api/states/<entity_id>`. Each successful read becomes due again after five seconds. The app requests one entity at a time on a background thread. A slow request can delay the next one. The display checks each reading's age separately and clears it 12 seconds after the request began. A valid state of `unavailable` remains distinct from standby. See the [Home Assistant REST API](https://contributors.home-assistant.io/core/internals/rest-api/) and [token guidance](https://contributors.home-assistant.io/core/internals/auth-api/).

### When a read fails

- A timeout, lost connection, invalid response or temporary server error clears just that reading. The [observer module](modules/ha_observer/README.md) waits two seconds before the second attempt and four before the third. A successful read resets the count.
- After three consecutive failures, click **Retry reads** or press **R** to restart only the stalled reads. Healthy entities continue updating. The aggregate plug count stays unknown if any configured switch is missing or stale.
- A missing or mismatched entity ID stops requests for that entity. A rejected token, redirect or certificate error stops the session. Correct the connection settings and restart the observer for those cases. The retry button cannot override them.

![The media player timed out while the Denon and LG readings are still fresh](docs/screenshots/scenes/observer-retry.png)

The observer reports normalized volume as a percentage, the receiver sound mode if supplied, TV source, optional player state and title, and plug count. It has no write path. The optional player's [position and duration](https://contributors.home-assistant.io/core/entities/media-player/#current-media) supply percentage and remaining time. A playing report with a UTC update timestamp advances locally. Without a usable timestamp the dial displays the last reported position. Paused or buffering playback holds still. Expired data, an idle player or unknown duration clears progress. The configured player may differ from the current receiver route.

![Read-only progress from a simulated Home Assistant player response](docs/screenshots/scenes/observer-progress.png)

Use the separate direct Denon reader for reported signal data. Real scene execution and hardware drivers are future work. The built-in font has limited coverage. Missing characters display as `?`. Long labels stay on one line and end in three dots.
