# Waveshare media puck design and integration survey

**Assume the household has no PC.** The P4 owns setup, credentials, connections, device decisions and Webmin. A phone can be the setup screen. See the [live room guide](live-room.md) for a fresh start and the [architecture diagrams](rust-ownership.md) for the current Rust and native responsibilities.

The [desktop viewer](../desktop/README.md) and [offline firmware exercises](../desktop/firmware/README.md) provide separate diagnostics, simulated equipment and board tests. A [handset](full-remotes.md#control-method) can use a learned IR command through Home Assistant when no direct API is available before the send. The [closet IR client](../modules/closet_ir/README.md) is a separate capture and test tool.

## Standalone room control

**Acceptance requirement.** With no desktop software or imported PC profile, start from factory settings, join Wi-Fi, pair equipment and save the room. Close the browser, power-cycle the puck and operate it from the dial. Reopen Webmin from a phone for settings and routine updates. Losing Home Assistant affects the actions that need it, including the existing subwoofer switches. Direct LG and Denon controls remain usable while those devices are reachable.

**What runs today.** An LG arrow press follows one path on both targets.

1. A physical tap or [Webmin input](../rust/app/product/src/board/webmin.rs) reaches
   the [dial](../rust/app/controller/src/live/dial.rs). The dial resolves the configured
   button against the installed handset and reported capabilities.
2. The [room](../rust/app/product/src/board/controller.rs) passes the command to the
   [TV task](../rust/app/equipment/src/drivers/players.rs). Network waits stay off
   the display task.
3. The [webOS client](../rust/clients/players/src/webos.rs) writes to its input socket.
   The room processes the result and updates both views. The [fixture](../tests/standalone/tv.mjs)
   receives ordinary webOS traffic, never internal actions.

ESP-EMU replaces the screen, encoder, network and storage interfaces.
The physical board supplies its own Wi-Fi, NVS and USB drive. Explicit
pairing, retry rules and command composition all run on the P4. The USB
editor in the Windows panel models a file handoff, while the board mounts
a FAT volume for the host and reviews changes on eject.

The [remaining checks](backlog.md#windows-and-p4-firmware) include real
commissioning, LAN behavior and board timing. A passing fixture test cannot
establish what an installed TV displays or how quickly it responds.

### Remote navigation

The picker and handset share one overlay above the current page. Choosing a
handset replaces the picker. The fixed Close action dismisses the overlay and
leaves the underlying page history intact. A direct handset link follows
the same path and skips the picker.

LVGL can repaint after touch release and before the next room update.
The [panel](../rust/app/controller/src/live/panel.rs) records the requested
destination and keeps the current view drawable. The dial changes the
overlay and its contents together under the display lock. Equipment
updates preserve the open overlay. The [display test](../rust/app/controller/tests/live_display.rs)
forces a repaint between release and the update to catch transient pages
that a final Webmin snapshot would miss.

## What to build first

The [backlog](backlog.md) tracks priorities, dependencies and acceptance tests. The [archive](done.md) records completed work and review findings. The playback clock and duplicate switch checks are in place. The simulator exercises scene changes with delayed and missing feedback. Next verify a direct receiver read during use, then a bounded volume step. The board bring-up and IR learning trials can proceed independently.

Keep the portable parts small enough to use outside this project. Prefer a maintained client pinned through its normal dependency manager. Keep third-party source outside the repository. Device adapters translate calls and return data in explicit units. The application owns the room map, settings and decisions. The display receives view data. The host supplies time, I/O and storage. The [module boundaries](backlog.md#module-boundaries) include a standalone reuse check.

The [library survey](library-survey.md) compares two Denon parsers using synthetic input and half-dB changes. Keep the existing command and diagnostic code together. Reuse the board package and ESP-IDF HTTP client for the P4. The survey also lists the useful parts of the LG, Shield and ESPHome candidates.

## Simulator and physical board

[Waveshare's board reference](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) identifies a round 1.75-inch 466 x 466 CO5300 AMOLED over MIPI-DSI, CST9217 capacitive touch, 32 MB PSRAM, 32 MB flash, QMI8658 IMU, AXP2101 power management and a vibration motor. The radio is a separate ESP32-D0WD-V3 with 2.4 GHz Wi-Fi, Classic Bluetooth and BLE. Check the exact package on arrival. Battery versions include a separate 800 mAh cell. Runtime remains unmeasured.

The knob gives **two active-low direction pulses**, CW on GPIO20 and CCW on GPIO21. The [factory guide](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Instructions-For-Use) describes rotation only. Use signed step counts, debounce each direction, and reserve confirmation for touch. The demo uses 60 steps per virtual revolution and 0.5 dB per step. Measure the mechanical count. Run the vendor switch, vibration, display/touch, IMU and wireless examples separately before combining them.

| Development route | What it proves | Recommendation |
| --- | --- | --- |
| Windows LVGL host | The real drawing code, round crop, input geometry, timing model and LAN client can run on this PC. | Use for fast edits, diagnostics and live readers. The [LVGL desktop approach](https://lvgl.io/docs/open/integration/pc/windows) works with a Windows host. Our host presents an LVGL memory buffer through Win32 and uses that same buffer for headless tests. |
| [Waveshare simulator](../desktop/firmware/README.md) | Boots the hardware image on Windows with a virtual CST9217, real GPIO interrupt handlers and MIPI DSI output. | Use for end-to-end dial testing with ESP-IDF 6.1. Compare the captured RGB565 pixels with the same gestures on native LVGL. The default room is simulated. The [optional Denon build](../desktop/firmware/README.md#read-only-denon) reads a receiver on the chip's own TCP loopback with the same panel and input drivers. Both modes work offline. |
| [Espressif esp-emu](https://github.com/espressif/esp-emulator/blob/main/docs/guides/BROWSER.md) | P4 ROM, bootloader, FreeRTOS, LVGL drawing and input, local TCP, Denon XML reads and a guarded loopback volume step | The [RAM display test](../src/tests/esp_idf/README.md) runs from one offline HTML file. The chip draws RGB565 into RAM and the browser supplies touch and turn events. The [Denon display](../tests/denon_display/README.md) adds a loopback receiver and an independent HTTP worker. The [protocol-only test](../modules/denon/README.md#emulate-the-receiver-test) still runs on its own. All use ESP-IDF 5.5.4. Check the physical panel and radio separately. |
| [Wokwi P4 preview](https://docs.wokwi.com/guides/esp32) | The beta P4 dev kit can help with a GPIO interrupt or firmware experiment. Its published peripheral table does not establish support for this exact display, touch stack, IMU, radio pairing or battery behavior. | Optional for isolated firmware checks. It cannot establish end-to-end behavior of this assembly. |
| Physical Waveshare | Display timings, first pulse after wake, current draw, radio coexistence and touch ergonomics | The [hardware target](../hardware/README.md) uses ESP-IDF 6.1, Waveshare board definitions 0.3.9 and LVGL 9.5.0. Test the [vendor examples](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/ESP-IDF) on the actual revision before trying this image. |
| Other dial displays | The [Elecrow 1.28-inch](https://www.elecrow.com/crowpanel-1-28inch-hmi-esp32-rotary-display-240-240-ips-round-touch-knob-screen.html) is 240 x 240. The [2.1-inch](https://www.elecrow.com/crowpanel-2-1inch-hmi-esp32-rotary-display-480-480-ips-round-touch-knob-screen.html) is 480 x 480. | Keep a board adapter boundary. The Waveshare is the only first target. Revisit type sizes and hit areas for a smaller display. |

Windows and the P4 receiver demo share the [Rust receiver model](../rust/app/monitor/src/lib.rs). The Denon client produces readings without a UI dependency. The receiver model checks freshness, then presents a snapshot to the dial. The host supplies the clock and moves completed reads from the worker to the display owner.

The [combined P4 test](../tests/denon_display/README.md#memory-and-hardware) puts its 434,312-byte RGB565 framebuffer in PSRAM. This left 457,916 bytes of internal memory free at the lowest point of the original 30-step test. The frame belongs to the host, so the board adapter can follow the panel driver's buffer requirements without changing page code.

### Wake behavior that can ship

1. **Awake.** Touch controls use the four radial sectors. The center plays or pauses. By default the top toggles mute, the bottom opens Scenes and the sides skip. Rotate for Denon volume or to scroll a list. Use a short haptic tick only for accepted input and test whether vibration triggers the IMU.
2. **Dark after 60 seconds by default.** Turn off panel output and keep input monitoring alive. Start with the CPU awake. Then measure light sleep and Wi-Fi recovery. A shake, key or touch wakes the face. Consume the wake tap. Retain the first detent and apply it once against fresh AVR state, or scroll once in Settings. A turn with the receiver off must never silently start a scene. In the [volume module](../rust/libs/confirmed-volume/README.md), keep a bounded relative change for up to 1,200 ms while reading the current level on the same source. The Windows Denon demo models this delay. The main room simulator can read its mock immediately.
3. **Deep sleep after four idle hours.** A fresh on report from the receiver, TV or either plug keeps the puck out of deep sleep, as does an active transition. In the simulator, the configured idle interval counts from the last such activity or user input. A missing report or an exhausted retry budget alone cannot restart that timer. The scene worker still requires both plugs confirmed off for shutdown. The [P4 GPIO table](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/peripherals/gpio.html) and [sleep reference](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/system/sleep_modes.html) put the native deep-sleep GPIO wake range at 0-15. The stock knob pins 20/21 fall outside it. If first-turn wake is essential even overnight, stay in a tested light-sleep mode with the GPIO domain available and measure the battery cost.
4. **Wake from deep sleep.** The simulator requires **Wake**. On the board, qualify a short PWR press on GPIO2 with the PMIC and test QMI8658 wake interrupts on GPIO4/5. Confirm the sensor rail stays on and the interrupt stays asserted long enough. Verify desk bumps, motor feedback, wake latency and false wakes. Touch interrupt GPIO26 is also outside the native deep-sleep wake range. Reconnect and refresh before allowing a volume write. Full power-off is a separate PMIC state.

For charging, keep USB-C as the baseline. A removable external Qi receiver or dock is a mechanical experiment. The metal enclosure, cable clearance, strain, alignment, temperature, available current and loss of the USB data port all matter. Verify the receiver and charger as a pair and retain wired access for recovery. The [Wireless Power Consortium](https://www.wirelesspowerconsortium.com/blog-pages/how-do-magnetic-chargers-work/) explains alignment and foreign-object detection. The board documentation makes no claim of built-in Qi.

## Module boundaries

The [module reuse study](module-reuse.md) traces current dependencies, tests standalone consumers and identifies the smallest changes needed to reuse each piece. The diagram below shows the target design.

```text
Windows host                 ESP-IDF board adapter
mouse / wheel / keys         touch / direction GPIO / IMU / PWR
         \                     /
          shared input map and wake policy
                      |
          LVGL face + local feedback
                      |
        intents out       observations in
                      |
        scene coordinator in P4 firmware
        /            |             |          \
  direct IP     Bluetooth HID   ESPHome IR   Home Assistant
  AVR, TV,      Shield          AR01V3       plugs, lights,
  players                       in closet    extra telemetry
```

| Owner | Responsibility | Current boundary |
| --- | --- | --- |
| Shared domain | Enabled controls, display values, power and the timestamped playback clock | [The model](../rust/app/dial/src/model/) accepts values and timestamps from its caller. |
| [Rust scene planner](../rust/app/policy/src/scene.rs) | Decide the next action from a target, timed observations and pending work | The [scene host](../rust/app/room/src/run.rs) passes observations and dispatch receipts through a [typed adapter](../rust/app/policy/src/scene.rs). |
| Shared face | Draw a 466 x 466 dial with a circular active area | [Pages](../rust/app/panel/src/pages/) draw individual screens. [Widgets](../rust/app/panel/src/pages/home.rs), [touch](../rust/app/dial/src/gestures.rs) and [theme](../rust/app/dial/src/model/layout.rs) are shared. The [factory JSON](../src/defaults/) supplies the initial bindings and appearance. |
| Host and board | Initialize the display and translate physical input | [Windows](../desktop/README.md) and the [P4](../rust/app/product/src/lib.rs) host the same dial. The P4 keeps [storage](../rust/app/storage/) separate from [update screens and boot checks](../rust/app/product/src/device/update/). |
| [Firmware simulator](../desktop/firmware/README.md#source-layout) | Boot the P4 image and display its panel | [Emulator](../desktop/firmware/emulator/) models the board. [Monitor](../desktop/firmware/monitor/) supplies the browser controls and logs. |
| [Webmin](../modules/local_admin/README.md) | Serve HTTPS and route browser inputs | The [live server](../rust/app/product/src/admin/web.rs) embeds its [dashboard](../modules/local_admin/room) and delegates session and route decisions to [Webmin](../rust/app/webmin/src/). The live dashboard shares one setup session for [pairing, editing, backup and signed updates](../modules/local_admin/README.md#live-room-sessions). [Phone Wi-Fi setup](../rust/app/product/src/admin/phone.rs) replaces that listener temporarily. The offline update trial has its own simulated portal. |
| [Room model](../modules/room_sim/README.md) | Simulate equipment and drive scenes | [Room](../rust/app/room/src/) owns the observations and scene decisions used by production and simulation. [The simulator](../rust/app/sim/src/) adds mock devices, controls and an in-memory equipment loop. |
| [UI volume dial](../rust/libs/confirmed-volume/README.md) | Convert knob steps and mute requests to bounded absolute changes | The app supplies limits and fresh observations, then maps requests to receiver commands. The dial has no protocol or display dependency. |
| Direct Denon | Main-zone control and readback | [ESP-IDF client](../rust/clients/transport/src/http/idf.rs), [worker](../rust/app/product/src/board/dispatch.rs) and [receiver tests](../tests/standalone/check_receiver.mjs). |
| [LG webOS](../modules/lg_webos/README.md) | Pair, monitor inputs and send keys | [Rust client](../rust/clients/players/src/webos.rs) with persistent control and input sockets. |
| [Android TV](../modules/android_tv/README.md) | Pair, follow apps and route keypad presses | [PIN exchange](../rust/clients/players/src/android.rs) and [remote](../rust/clients/players/src/android.rs) run on the device. |
| [Cast status](../modules/cast_status/README.md) | Read the current Cast timeline | The [reader](../rust/clients/players/src/cast.rs) stops on a route change. |
| [HEOS](../modules/heos/README.md) | Compare playback with receiver readings | The [observer](../rust/clients/players/src/heos.rs) selects the player by receiver IP. |
| [Panasonic Blu-ray](../modules/panasonic_bluray/README.md) | Read disc playback, elapsed time and duration when supported | Native Windows observer and an isolated P4 test. The dial shares the Cast playback view. |
| [Home Assistant](../modules/ha_observer/README.md) | Read switch feedback and handle linked controls | [Enrollment](../modules/ha_enrollment) and the [ESP-IDF adapter](../rust/app/equipment/src/drivers/assistant.rs) serve the same controller on both targets. |
| Real coordinator | Own the scene generation, retries, sequencing, fault state and manual overrides | Run the same decision logic on Windows and the P4. Inhibit sleep during a transition. Re-read state after a reset and discard superseded requests. |
| Device adapters | Discover capabilities, normalize feedback, send explicit commands, retain each field's origin and timestamp | Prefer the device's local protocol for AV control. The AR01V3 is a separate encrypted IR endpoint. HA owns plugs and lighting. Keep pairing secrets with each adapter. |

For the live protocol, use a small set of requests such as `Turn(+2)`, `SetMute(true)`, `Transport(next)` and `ChooseScene(shield)`. A request carries a sequence number, creation time and scene generation. Observations carry device, field, value, source, receive time and availability. Keep desired, pending and confirmed values separate. Treat stale, unsupported, off and unreachable as different outcomes.

The Windows app and `puck_plan` both drive the `simulated_room` library. This library and the P4 demo call the same [SceneRun controller](../modules/room_sim/README.md). It stores the goal and observations, updates the sequencer once per tick and enables controls from confirmed readings. Windows and the P4 share the [dial update](../rust/app/sim/src/dial.rs) for fresh readings, playback and screen idle. The [board simulator](../desktop/firmware/README.md) advances the chip, which runs the firmware timers. Pausing the chip freezes the room and all deadlines. Only the RAM test fixture accepts explicit clock ticks from the browser.

Scene changes, countdowns and output messages come from firmware. The console runs simulated time in 125 ms increments, records the worker's decisions and stops on the first failed scene. Use `--interrupt-ms` to change the goal at a chosen millisecond during the first transition. It does not use the Windows network transports. Its timeline shows the simulated delay between requests and observations. Use the timestamps to check ordering and interlocks. Measure real equipment latency separately.

The example simulator opens with an active Shield session. Version 4 uses an ordered `scenes` array. Each entry has a stable ID, a tile label, receiver and TV power goals, optional switch groups and receiver input, a playback recipient and optional audio preferences. Multiple entries can use the same player. The host maps a tapped position to the matching entry and highlights the completed selection independently of playback. The center action always requests All off.

**Switch plans.** The [switch compiler](../modules/switch_plan/README.md) expands named groups into entry, guard and after-route lists. The Rust document service checks version 4 for local and public wheels. The editor saves the original group references. The worker uses numeric indices for one loaded room, finishes entry actions once and rechecks the guard before any receiver power change. The native fixture and P4 use the same [Rust file catalog](../rust/app/config/src/files.rs) from the [factory files](../src/defaults/README.md). Private Home Assistant mappings stay separate.

The simulator can delay or lose the second plug reading or force it to remain on. The timer runs a worker that checks the latest readings against the desired scene. It stops on success, when the current device runs out of attempts or when the whole scene times out. A new selection replaces the goal. The mock transport accepts one write at a time. Replacing the scene drops its old retry schedule while preserving an accepted write. The adapter reports the pending device to `ScenePlanner::poll` until its next observation accounts for the effect. An outstanding input change keeps playback disabled. The replacement scene cannot complete while the earlier request is pending. The worker then checks the new goal against the latest readings. If the wait expires, later feedback can update the display without restarting control. A real adapter must establish when its command has taken effect using device feedback.

The simulator defaults to independent power. On Windows and in `puck_plan`, `--tv-link standby` models a TV that sends the receiver to standby. `--tv-link both` also wakes it when the TV turns on. The mock applies the effect with its TV acknowledgement. It reports power changes separately from worker commands. These options apply only to the simulation.

The worker guards both TV power directions in either linked mode. For a linked start, it checks whether the TV already woke the receiver. A power poll started before the latest TV change cannot justify a second wake. The input must be sampled after both the TV and receiver changes. The later confirmation starts the plug-on delay. A countdown identifies the pending device, and only the send phase authorizes a request. Playback and volume stay disabled during an outstanding linked power request, including one accepted before a replacement selection.

Measure both directions and late input changes separately in the room. This rehearsal covers the receiver following TV power. It leaves receiver-to-TV effects, repeated CEC events and real settling times for the physical trial.

The observer polls [individual REST states](https://contributors.home-assistant.io/core/internals/rest-api/) one at a time in the background. Each read has a separate dispatch timestamp and retry count. A success schedules a new read in five seconds. Temporary failures get two retries after waits of two and four seconds. The app can restart exhausted reads on request. A missing entity stops only its own reads. Authentication failures and redirects halt the session. Readings expire after 12 seconds even while a response is outstanding. This display timeout is independent of the tighter power sequencing rules.

Start with fresh reads of the two HA-managed switches. If measured latency requires subscriptions, use [HA WebSocket](https://contributors.home-assistant.io/core/internals/websocket-api/) for changes and resync after reconnects. The P4 should use narrowly scoped authorization where possible. Retain the subwoofer interlocks on every transport. Failure to reach HA blocks plug-dependent transitions but should leave receiver volume and player controls usable. No always-on PC service is planned.

### Dial pages and touch

The desktop, emulator and hardware builds pin LVGL 9.5.0. [Waveshare's ESP-IDF examples](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/ESP-IDF) use LVGL 9.x for the display and touch. The shared widget uses LVGL press, motion, release and draw events. The simulator uses native LVGL buttons and labels for its rectangular tools. The circular sectors keep their own geometry, which is also testable without a display.

Each page in [Rust page plans](../rust/app/panel/src/pages/) pairs its drawing code with its active keys. Related views share drawing and input helpers. Firmware, browser previews and the demos use the same planner. [Presenter::record](../rust/app/panel/src/presenter.rs) replaces the snapshot and tap map together. By default the Home center plays or pauses when the current route supports transport. The lower sector opens Scenes by default. Home in the picker returns without submitting a target. The picker can offer All off in its center. A tap fires on a matching release. A dark dial wakes on press. Sleep has no actions. An observer can optionally open display settings. The observer's optional Retry reads button belongs to the desktop panel.

Settings and the list browser delay a tap until release over the same option. Moving more than ten pixels cancels the tap. The list scrolls one row per 40 pixels of vertical travel, or one per wheel step. Turning at either end stays on the list. A gesture starting on a different page cannot activate a setting. Display timers and visibility choices stay in memory for playtesting. Keep addresses, pairing and free text off the puck.

The [page config adapter](../modules/page_config/README.md) turns the top-level `pages` object into typed page bindings and optional IR button sources at load time. It knows the allowed action names and positions. It has no dependencies on LVGL, the room, or the equipment clients. The simulator supplies these typed bindings in `Face::pages`, Home IR labels through `Face::set_ir` and scene labels and checkmarks in `Face::scene_tiles`. The scene number identifies the destination even when its tile moves. A button's icon, availability and action move together. The page code resolves each tap against the current control capabilities. The host owns playback state, scene execution and storage.

To embed the view, use [puck-panel](../rust/app/panel/) with its `graphics` feature. Follow [the dial guide](../src/README.md) and the [off-screen press and release example](../rust/app/panel/examples/press_release.rs). The example exercises a held press across a page change. Keep device work outside the LVGL callback.

### Scene audio settings

The room simulator converts each requested audio option into a Denon command when it loads the file. On each update it passes the first known difference to the sequencer. After the room reaches its power and input targets, the sequencer permits one setting at a time, with the same retry limit as other actions. Only a matching report confirms the change. Missing controls are skipped and the display names the first one. A new scene replaces pending work. The simulator deliberately delays the CBL/SAT input and omits compression and loudness for Bluetooth to exercise these cases. Actual receiver behavior still needs verification.

### Cast playback viewer

[Watch Cast](../modules/cast_status/README.md#watch-cast-on-the-puck)
uses a firmware worker on the paired Shield route. The puck reads the
existing session directly and clears the timeline on a route change.
The desktop viewer below is an independent diagnostic.

The desktop launcher holds a single connection to the specified Cast receiver and forwards one JSON line per reading over its child process's input pipe. The Windows UI reads only available bytes on its timer. There is no server or snapshot file. The optional launcher uses the Python client. The shared playback page knows only the current face, progress and labels.

The reader asks for status on the current app's existing media channel. It avoids the library's general media helper, which can launch a default app when the channel is absent. The session and transport must still match after the reply. A media failure clears track information while the receiver fields remain visible. A receiver failure clears both. The launcher waits two seconds between reads and stops after three consecutive receiver failures. The dial expires a stalled feed after six seconds.

Progress advances only from a reported playing position and positive speed. A paused or buffering position stays fixed. Remaining time uses the media timeline. Live streams and unknown durations have no completion estimate. Cast media type and explicit codecs describe the player report. They cannot establish the receiver's actual audio signal or the TV's HDMI output. This observer never selects the active scene.

### Disc playback viewer

The [native Panasonic viewer](../modules/panasonic_bluray/README.md#native-viewer) runs its Rust observer separately from the Denon worker. It reads playback, elapsed time and duration. The optional [panacotta 0.2](https://pypi.org/project/panacotta/0.2/) reference can also feed the desktop viewer over a pipe. A library result of `off` can mean a network failure, so the reference marks it unavailable. A stopped report may also represent a menu or an empty tray. Neither outcome authorizes a wake, toggle or retry of a playback key.

`desktop/players/disc_view.py` sends the latest report through the same private pipe as the Cast viewer. Disc playback speed is unknown, so progress moves only on a new position. If the player omits duration, the dial can still show elapsed time. The Denon supplies signal and HDMI formats. The optional Python client stays out of the shared dial and the board build.

### HEOS playback viewer

In [Webmin](live-room.md#check-denon-audio-settings) a one-minute comparison
runs inside the [P4 recorder](../rust/app/product/src/board/capture.rs).
It selects by the current receiver address. HEOS failure leaves the
receiver recording active. The recording works without a computer.

The independent desktop [HEOS observer](../modules/heos/README.md) connects directly to a known host. One host can report multiple players. Require an explicit ID if there is a choice. The library owns event handling. Use fresh progress events for a running clock and hold a measured position while paused. Report milliseconds as supplied by the client. Clear the clock when a new track has no timing. The viewer reads no artwork or queue and includes song, station and artist text only with `--title`.

HEOS player state, AVR input selection and the Bluetooth connection describe different things. Compare them during a [phone audio trial](../modules/heos/README.md#check-phone-audio-in-the-room). If an old HEOS session remains visible while the phone is playing over Bluetooth, it cannot provide the phone's progress. Keep transport forwarding under PHONE-01a until verified.

### Matching a player to a Denon input

[The desktop room view](../rust/desktop/src/views/room.rs) combines observations when a player matches the active main-zone input. The Denon reader owns volume, mute, listening mode, signal and HDMI formats. The selected reader supplies player state and timeline, plus any explicit Cast media format. The device modules are independent. The shared dial accepts a separate labeled player format so a movie's audio codec can appear alongside a PCM input signal.

A power or input change, failed zone read or expired zone breaks the match. The next match waits for a player read that began after the active input was observed. The launcher includes the read duration so a slow reply crossing the switch can be ignored. Volume and processing changes alone preserve playback. Both feeds expire independently after six seconds.

An explicit HDMI inactive or standby flag suppresses Cast media. Missing flags leave the input match usable, with the player data labeled Cast. Even a match cannot establish what the TV is showing. A stopped or stale player reader leaves the receiver monitor running. The offline `--room-demo` cycles between two simulated players. For a direct check of one player, pass `--denon-input` to `desktop/players/cast_view.py`, `desktop/players/disc_view.py` or `desktop/players/heos_view.py`.

For a route check, `desktop/players/tv_view.py --paired` samples the LG module's subscription once a second. The same receiver monitor continues to own the main zone and signal. The TV can identify one HDMI port across several AVR inputs. A built-in TV app can have no external port. Keep both sources visible, age each feed independently and leave any inference about HDMI-CEC to the room trial. `--tv-demo` exercises this display offline.

For automatic switching, `desktop/players/room_watch.py` takes a known host and exact input label for each player. The existing Denon poll drives `RoomWatch` in the simulator. Each change sends only a reader name (`cast`, `disc` or `none`) and a session number over the return pipe. Each Python reader waits until selected. A pending read can finish while the other player starts. Reports carry the session number so even a rapid switch away and back cannot revive a queued title or clock. The offline demo uses the same selector.

Standby, an expired or failed receiver read and unmapped inputs leave both readers idle. Three consecutive failures stop the selected reader until a new selection or relaunch. The Python launcher uses the two standalone viewers' sample generators and their existing library pins. No player package is required to build the simulator or run the offline demo.

### Display choices in the viewers

`displayOptions` reads just the four optional switches in `display`, using the same boolean checks as the simulator. A receiver connection can stand alone without a demo scene, timers or button assignments. The host passes settings into each snapshot before calculating the playback time. A switch of player keeps the same clock preference. Ring and format visibility affect presentation only. Observations, recordings and side panel diagnostics stay available.

Viewers that already use the local connection settings load these choices on startup. Offline demos, replay and standalone players can explicitly open a display file with `--display FILE`. They have no implicit dependency on the room configuration. The armed Denon step trial keeps its own display and limits.

### Volume and metadata

The dial and Denon library each build independently. Only the application connects them. The dial is tested without Win32 or LVGL. In `--denon-demo`, it uses a 75 ms aggregation window, 3 dB maximum change, 1.2 s confirmation deadline and 3 s freshness window. These are initial testing values. The simulator generates the absolute receiver path and changes only an in-memory main zone. Its -30 dB ceiling never applies to a physical receiver. The direct viewer stays read-only.

The [live P4 controller](../rust/app/controller/src/live/volume.rs) needs an explicit [room ceiling](live-room.md#use-the-dial). The receiver task verifies the model and main zone before sending. A second turn waits for confirmation. On an ambiguous response the firmware clears queued turns and reads the level again without replaying the command.

The [emulator](../desktop/firmware/emulator/open.mjs) runs the P4 clock and peripheral model. The [room](../rust/app/product/src/board/controller.rs) times retries, expiry and confirmation with the firmware clock. Measure wall time separately for UI responsiveness.

The read-only viewer uses one worker at a time. Each cycle publishes the main zone first. On a new active input or listening mode, and about every four seconds while stable, it requests diagnostics and then checks the main zone again. It accepts the signal only across matching active inputs and modes. A volume or mute change keeps the same signal. Both kinds of reading expire six seconds after dispatch. An unusually slow diagnostic request can delay the next poll. The one-step trial uses a separate schedule.

[The Denon recorder](../rust/desktop/src/recording.rs) is an optional desktop adapter. The recorder sees completed Denon observations with relative dispatch and completion times. It writes one JSON line per result, uses session-local aliases for custom inputs and collapses transport errors to an unavailable flag. The replay reader runs those observations through [Poll](../rust/app/monitor/src/poll.rs) once, retaining a copy of its state per reading. Seeking and playback use the recording clock for expiry. Memory use grows with the number of readings, so use short sessions for room checks. No replay object owns a transport. Raw XML and device configuration stay outside the recording.

[The one-step model](../rust/app/monitor/src/step.rs) holds one target, 0.5 dB below the supplied starting level. `--denon-step-demo` uses an in-memory zone. In `--denon-step START_DB` the worker polls the real main zone every second. A fresh reading matching the known starting level and reporting an active input with mute off allows ten seconds to request a step. A changed input, mode, mute or level cancels arming. An expired reading also disarms it.

One worker rechecks the model and main zone, requests the absolute level once and calls `read_for(command)` immediately. A still-unchanged level permits two more reads at least 250 ms apart. The three-second deadline starts with the gesture. A late reply may refresh the level but cannot confirm a timed-out step. No diagnostics or automatic writes compete with the trial. The final check and write are separate HTTP requests, so another controller can still intervene.

The [ESP-IDF protocol test](../modules/denon/README.md#guarded-commands-on-esp-idf) exercises the same absolute step against a receiver on chip loopback. The two transports share the command encoder and `same_control_state` check. After a lost reply the P4 test reads fresh state without issuing another command. The read-only display uses the [Rust receiver client](../rust/clients/denon/src/lib.rs). The separate [step rehearsal](../desktop/firmware/README.md#one-denon-step) uses the same client with a [fixed loopback endpoint](../rust/app/product/src/receiver/loopback.rs). Its browser controls choose the receiver response. Only the simulated dial can arm the change. The physical-room trial retains its Windows side-panel control.

A received target level and an acknowledged step are separate observations. An acknowledgement followed by matching readback within the deadline confirms the step. A lost response or late reading leaves it unconfirmed, even if the next observation shows the target. The display updates the level while leaving controls locked.

- Use the Denon main zone as the sole volume and mute owner. Aggregate quick turns for roughly 50-100 ms, cap each batch and allow one in-flight write. On new feedback, reconcile pending steps. On timeout, drop old steps and read again. Avoid delayed bursts after reconnect or fighting another remote.
- Calibrate against the physical front panel at several low settings with a configured household ceiling. Start with one downward step. The demo's 0 dB upper bound is a simulation choice and must not become the live limit. HA's [Denon implementation](https://github.com/home-assistant/core/blob/dev/homeassistant/components/denonavr/media_player.py) exposes normalized volume. Verify any conversion to dB against the installed integration and receiver.
- Separate incoming codec, channel layout, processing mode, HDMI input, HDMI output and TV source. Display the active input or app while formats settle. Keep unknown fields blank. For remaining time use position, duration, playback state and the timestamp of the last position update. Advance locally only while playing and reset on seek or title change. Show the next track only for a real queue.

## Device and source survey

| Priority | Integration | First path and validation |
| --- | --- | --- |
| P0 | Denon AVR-X3900H | Use the unified receiver module for [direct LAN control](https://manuals.denon.com/AVRX3900H/NA/EN/RQIFSYzprtydut.php) for source, volume, mute and power. Test HTTP while [HA Denon AVR](https://www.home-assistant.io/integrations/denonavr/) owns the single Telnet connection. Verify separate IR On and Standby commands before using them. Check [Network Control](https://manuals.denon.com/avrx3900h/na/en/HJWMSYmehwmguq.php) for standby reachability and measure its power tradeoff. |
| P0 | Audio and video diagnostics | The [X3900H INFO page](https://manuals.denon.com/AVRx3900H/na/en/GFNFSYcsmwwkkn.php) distinguishes signal, mode, channel count, sampling rate, resolution and HDR. A [community protocol example](https://github.com/ol-iver/denonavr/issues/363) describes `GetInputSignal`, `GetAudioInfo` and `GetVideoInfo` queries via `AppCommand0300.xml`. The installed AVR accepted the combined request in standby. Compare [saved readings](live-room.md#check-denon-audio-settings) for known stereo, multichannel and HDR sources to INFO during playback. |
| P0 | LG webOS | Use the desktop observer during a manual HDMI and built-in app switch. Compare [HA webOS TV](https://www.home-assistant.io/integrations/webostv/) if useful. Check whether a TV input change is even needed when switching sources. Defer commands, wake and the board transport until the installation is known. Confirm whether sources run through the AVR or plug directly into LG and return over eARC. An LG app name gives no assurance about HDMI resolution or HDR. Treat proprietary signal telemetry as optional. |
| P0 | ESPHome subwoofer switches | Keep the existing [ESPHome integration](https://www.home-assistant.io/integrations/esphome/) in HA. Link each switch through the [puck account](../modules/ha_enrollment/README.md). Check feedback, latency and power restoration for each outlet. |
| P1 | NVIDIA Shield | See the [wake trial](#shield-wake-trial). Run the direct observer while switching apps with the physical remote. Confirm the Denon input separately. Check whether the app report affects the on-screen keyboard. [Android TV Remote](https://www.home-assistant.io/integrations/androidtv_remote/) provides app identity but lacks playback state. Try [Cast](https://www.home-assistant.io/integrations/cast/) or the specific player for track and position. Test each streaming app. The Shield remote's IR emitter may target the AVR or TV. Verify the exact Shield model before assuming IR reception. |
| P1 | Roku | [Roku's ECP documentation](https://developer.roku.com/dev/docs/external-control-api) restricts third-party commands. Check applicability to this controller before choosing a command path. A successful device query does not confirm key access. Check [closet IR compatibility](player-navigation.md) first, then the mobile-control setting and [HA Roku](https://www.home-assistant.io/integrations/roku/) observations. Verify play, replay and forward per channel with a supported remote. A player that stays on only needs an AVR input switch. |
| P1 | Panasonic Blu-ray | Identify the player and compare the direct observer with the front panel. [HA Panasonic Blu-ray](https://www.home-assistant.io/integrations/panasonic_bluray/) requires the same subnet and lists limited status on DP-UB420, UB820 and UB9000. Test power, play, pause, chapter skip, duration and position separately. Use the closet AR01V3 for learned commands that IP cannot reach. |
| P1 | Phone audio | Pair the phone directly with the [X3900H](https://manuals.denon.com/AVRx3900H/NA/EN/SEHFSYvfqpodjf.php). Select Bluetooth with the TV off. Verify reconnect, transport forwarding and metadata. The puck is a controller. Routing audio through its own A2DP sink would create a different playback path. Use [HEOS queue data](https://www.home-assistant.io/integrations/heos/) only for HEOS sources that expose it. |
| P2 | Lutron | Reuse HA lights or scenes after identifying the bridge family, for example [Caseta](https://www.home-assistant.io/integrations/lutron_caseta/) or [RadioRA 2](https://www.home-assistant.io/integrations/lutron/). Lighting failure should never prevent volume control or shutdown. |

### Closet IR path

The [guided IR picker](../rust/libs/ir-picker/README.md) uses Beamhound's index builder, decoder, matcher and button labels directly. CMake builds the upstream core without its Cardputer screens, Linux device handling or installer. The picker exposes questions and rows to a small desktop adapter. That adapter and the static catalog implement the same scrolling menu interface. The round LVGL list owns touch handling and layout. The optional one or two button filter reads Beamhound's ranked code sets without changing its evidence. Clearing the filter brings back raw-only candidates. Candidate selection stays local and cannot call a transmitter. The optional desktop listener uses the existing closet module to collect only new presses for the session.

The [IR catalog and remote search notes](ir-catalog.md) document the optional OpenInfrared build. The desktop generator owns the four room shortcuts. It converts and checks buttons with the isolated IR library and exports a menu of labels and summaries. The host keeps room searches and four recent key previews in memory. It looks up one brand at a time in a separate generated directory. The optional directory stays on the desktop. The shared LVGL page receives four visible rows, a heading and list position. It has no database or transmitter dependencies. The [Home linking flow](ir-catalog.md#link-an-ir-button-to-home) stores the database revision, profile and exact button name in the chosen slot. A separate library view embeds hand-learned frames. Only the host sees the source data. Taps preview the choice offline. The standalone matcher compares two recordings of each of two keys against the pinned archive. The Windows adapter turns the shortlist into the same catalog format. Ties stay visible and no result arms a command. Compare real recordings with the synthetic examples before using a match in the room.

The optional trial client keeps one private SQLite journal on the desktop. Each proposed test names one button, physical target, remote mode, expected effect and independent check. A conditional update commits the attempt before the ESPHome connection opens. The transmitter uses the same checked signal that matched the plan. Timeouts leave the attempt open for observation and closed to further sends. Only a manual observation records an outcome. The [trial menu](ir-catalog.md#review-ir-trials-on-the-dial) displays a separate snapshot. Neither scenes nor the public catalog read the journal.

The [AR01V3 module](../modules/closet_ir/README.md) contains the existing ESPHome firmware configuration, its in-memory history and a Python client with persistent named waveforms. Named sends preview offline. RAM replay previews fetch the complete capture and verify its identity. Both client commands require an explicit `--transmit` to emit a frame. The firmware checks the boot and capture IDs again on replay. The client checks the node name independently of the host address and works directly over the LAN when HA is offline. Losing the access point can also isolate the AR01V3. Use IP feedback to verify an IR effect. Received keys are refresh hints, including possible self-echoes. They never prove a device changed state.

The scene engine should allow at most one tested discrete IR fallback per requested action and scene generation. Keep toggles, volume steps, playback keys and menu navigation manual if there is any ambiguity. Never send IR standby before the existing HA plug confirmations and shutdown delay. An unavailable receiver and a confirmed standby receiver are separate states.

### Scene targets and routing

These are initial wiring assumptions for the demo. Replace the names with the receiver's reported source list and the actual LG port before enabling writes.

| Scene | Denon main zone | LG | Transport recipient | Subs |
| --- | --- | --- | --- | --- |
| Blu-ray | On, Blu-ray | AVR HDMI | Panasonic chapter and playback keys | Delayed on |
| Shield | On, Media Player | AVR HDMI | Android TV Remote or active app | Delayed on |
| Roku | On, CBL/SAT | AVR HDMI | Tested closet IR if supported | Delayed on |
| Phone | On, Bluetooth | Off | Phone or receiver if supported | Delayed on |
| All off | Standby after subs | Off after AVR | None | First off |

Each simulated device reports state independently. The worker corrects one difference at a time. Before enabling real control, confirm which source devices should power down with the room.

### What the dial can show

The [shared controller](../modules/room_sim/README.md#follow-the-room) starts with no desired scene. Home follows fresh readings after boot, reconnect or restore. An input can identify a player when all presets on that route agree. A fresh report from that player supplies the clock. Only an explicit selection starts the worker or earns a check on a tile. A later handheld input change clears the check.

Volume and mute need a fresh main-zone power reading. An input reading from before the latest power-on cannot establish a match. During a switch, the previous player's clock stays private so cancelling can restore it. No play or skip request carries over. A failed plug read leaves a confirmed player usable. During shutdown, the center reports the outstanding device or countdown and the four surrounding scenes remain selectable.

[Playback](../rust/app/dial/src/model/media.rs) takes a position, duration, sample time and playing state. Pass monotonic milliseconds from one clock. On seek or track change, supply a new sample. Paused positions stay fixed. The shared face hides progress when duration is unknown. The Phone example alone has a simulated queue. The live viewers have no transport keys. The optional HA player field belongs to the configured entity and gives no assurance that the receiver is listening to it. For a playing entity the desktop host adds whole seconds since the [reported UTC position update](https://contributors.home-assistant.io/core/entities/media-player/#current-media). A missing or unrecognized timestamp leaves the reported value fixed. Player expiry, stopped playback or a missing duration clears the estimate. Diagnostic audio and HDMI formats in the direct viewer come from the receiver alone. The sample HEVC and H.264 labels in the demo are independent of both viewers.

1. Read observations before acting. An IP response proves reachability only. Return to the scene picker when the room is confirmed off. On unknown state, show unavailable and still allow local navigation.
2. Replace the desired state on each selection. Cancel superseded waits and re-read before every delayed action. With subs unexpectedly on and the AVR off, get the subs off first. Wake the AVR, confirm power, set the correct TV and source, then recheck the route after CEC settles. Start the default 3 s delay at **confirmed AVR on**. Power both plugs only if sound is still wanted and the route is ready. Keep the subs on across sound scenes when no receiver or linked TV power change is needed.
3. On shutdown, request both plugs off and verify **each**. Start the configurable 3 s lead when the last off report arrives. Take new readings of both plugs at the deadline. Only after both confirm off, put the receiver in standby and wait for confirmation before turning off the TV. If a plug is unknown or stuck, report which one, hold the automatic receiver shutdown and offer explicit operator intervention. Test with the subwoofers disconnected first. The timing is a starting point, with no guarantee against pops or external CEC power changes.
4. Prefer explicit power and input commands. The simulator allows three attempts per unresolved device, each with a four-second timeout. Adjust `scene_worker.max_attempts` and `scene_worker.timeout_ms` after measuring response times. Never repeat power toggles, play/pause or relative volume after an ambiguous response. Stop on manual overrides after convergence. A persistent fault should name the device and let the user retry.
5. Separate selection from playback state. Mute and rotation always go to Denon. Route the other sectors by the confirmed active source. Disable unavailable actions instead of claiming a successful skip. Reconcile changes from physical remotes without automatically reversing them.

## Bluetooth media control

The first use case is a phone playing through the Denon with the TV off. A single center tap has two candidate paths. Choose **one** per source. A second Play/Pause can undo the first. Never retry the toggle or send a second copy over IR after a timeout.

| Use | Button path | Evidence to collect |
| --- | --- | --- |
| Existing receiver remote | Remote -> Denon -> phone via AVRCP | [Denon documents A2DP and AVRCP](https://manuals.denon.com/avrx3900h/na/en/OBAOSYucbpurtv.php) and [the supported transport buttons](https://manuals.denon.com/AVRx3900H/NA/EN/SEHFSYvfqpodjf.php). Try the original handset first. An equivalent IP command or learned Athom frame needs its own test. |
| Direct phone control | Puck -> phone via BLE HID | Pair as a media remote. Check foreground, locked screen and competing media sessions with the phone still sending audio to the AVR. No audio goes through the puck. |
| Optional external button | Clicker -> puck -> selected player | Accept a mapped Consumer button, such as a bedside remote that skips tracks. The puck can be the HID host for the clicker and an HID device for the player. Test those links separately, then together. |
| Shield | Puck -> Shield | Keep Android TV Remote as the first route. Try a media key only for a missing action or a deliberately selected offline route. |

The [router](../modules/hid_remote/README.md) emits a press followed by a release. The room owns source confirmation, and the AV receiver owns volume and mute. Media keys supply no progress, codec or play-state feedback. Keep those readings separate even if the UI just sent a key. Automatic control requires a current receiver reading that agrees with the Bluetooth destination. The simulator stops automatic forwarding immediately on known LAN loss. If only the reading ages out between polls, the UI also disables playback.

The outage page treats a saved pairing, an available link and a selected destination separately. **Connect Phone** establishes the simulated link. **Control Phone** selects it without sending a key. A fresh tap sends Play/Pause, Previous or Next. Exit, device setup, loss of that connection or LAN recovery ends the selection. Restoring the LAN releases any held key before the confirmed room destination takes over. No volume, mute or scene request is queued. Only the attached player's playback sample is modeled.

The optional [clicker decoder](../modules/hid_remote/README.md#use-the-rust-libraries) reads the peer's HID report map. A physical button and its assigned action can differ. The input decoder knows the report layout, setup owns the binding, and the router knows only a media key and its current destination.

The optional [NimBLE player adapter](../modules/hid_remote/README.md#check-the-p4-without-a-radio) targets one bonded, encrypted phone connection and its subscribed input characteristic. The emulated P4 reproduced a conflict in the ESP-IDF 5.5.4 device helper when the clicker connected last. The adapter addresses the phone explicitly. It sends all keys up before enabling a new route. The application assigns a fresh router token on reconnect even when the stack reuses the same connection handle.

The [offline demo](../README.md#try-bluetooth-media-keys-offline) runs the same [HID control](../rust/app/sim/src/hid.rs) on Windows and the emulated P4. It wraps [the demo dial](../rust/app/sim/src/dial.rs) so scene selection, receiver state and volume stay with the room. Windows passes in simulated events from its side panel. The [P4 adapter](../rust/app/product/src/demo/hid.rs) accepts peer events over UART and leaves dial input to the board drivers.

The simulation models two remembered players, one active player and one input at a time. Pairing runs for up to 60 seconds with no text entry. It consumes the clicker's identification press and disables forwarding during setup. The simulated phone shows a number for comparison. A real stack chooses the association method according to the devices' capabilities.

The [Waveshare board](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) uses a separate ESP32-D0WD-V3. The vendor's `knob_wireless` helper brings up [esp-extconn](https://github.com/espressif/esp-extconn) over SDIO. The [hardware build](../hardware/README.md) includes the coprocessor link with Bluetooth disabled. Check the vendor Bluetooth example and the host stack it supports before connecting either HID role. Both SDK profile initializers worked with a controller test double. The real radio, coexistence with Wi-Fi and per-peer disconnect handling still need [board trials](backlog.md#bluetooth-media-keys).

## Buttons, keyboard and administration

- **Keypad input.** Map USB or Bluetooth consumer keys to the same semantic actions as the screen. Start with one paired device, explicit pairing mode, a cancel/forget action and rebindable controls. The [ESP-IDF HID host API](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/bluetooth/esp_hidh.html) and [P4 USB host stack](https://docs.espressif.com/projects/esp-usb/en/latest/esp32p4/usb_host.html) describe the two roles to test. Verify the board's USB host wiring, VBUS supply and connector before buying a wired keypad.
- **Keyboard shortcuts.** Bind combinations from a paired keyboard to [the same actions as dial buttons](keyboard-shortcuts.md). Hold Ctrl to review assignments. Modified shortcuts remain global. [Plain navigation keys](player-navigation.md) follow the confirmed player unless the puck is collecting local input.
- **Keyboard output.** Reuse Android TV Remote for Shield navigation on the PC. Try a direct Bluetooth HID output to Shield for operation without the LAN. Confirm the board's radio firmware, key mappings and reconnect with Wi-Fi active. Test input and output independently before attempting a simultaneous Bluetooth relay. Forward only explicitly mapped events. Release held keys on a surviving link and send neutral state after a lost output resubscribes.
- **Phone keyboard.** Prototype a paired HA dashboard with a visible destination and send action. Support D-pad, select, back, next and short text. Do not retain text in logs or send it to a different scene after a switch. [USB HID device mode](https://docs.espressif.com/projects/esp-usb/en/latest/esp32p4/usb_device.html) would require a data cable to the target host. [Plug orientation](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/FAQ) selects USB-to-UART or native P4 USB. Budget for one exposed port shared with charging and debugging.
- **Configuration.** [The wheel reader](../rust/app/config/src/wheel.rs) separates scene values and validation from the screen. The simulator, `puck_plan` and `puck_config` use the same parser. The simulator accepts `--config FILE` for a separate offline preview. The configured dB range applies only to the simulated room. It cannot enable receiver writes or set a physical ceiling. The normal simulator supplies a display writer to the room. The Settings page emits one save action. The host rereads the current file and updates only the two timers, playback clock, volume ring and format visibility. Previews have no writer. The simulator and editor share file replacement and recovery in [the settings writer](../rust/tools/src/settings.rs). The editor previews differences in version 4 and replaces just the known simulator fields. It saves a private recovery copy and exports a separate document with anonymous input names and the configured tile labels. Connection setup stays with each device. Future administration forms should use the same validation and leave local credentials and bonds outside exported JSON.
- **Web administration.** Leave the listener disabled by default. A physical gesture can enable it for one hour with a visible expiry and an explicit off switch. Restrict access to the trusted LAN interface and subnet, enforce HTTPS with a trusted certificate, set or change a unique admin password, throttle repeated login failures, expire sessions and protect writes against CSRF. Follow [OWASP authentication](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html) and [CSRF guidance](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html). Prefer HA's existing discovery for Denon and LG. Offer manual IP or suggested devices with a test and confirmation before saving. No network-wide probing on startup.

## Shield wake trial

On 2026-12-24 the player advertised Android TV Remote v2 and Google Cast on the LAN while the TV was reported off. The device identified itself as an NVIDIA SHIELD Android TV. Its `sif` product code points to the [2019 tube model, P3430](https://www.androidtv-guide.com/streaming-gaming/nvidia-shield-tv-tube/). The connection type was missing. The Android TV service identity and the active network interface reported different MAC addresses. Use the current neighbor entry to identify the active interface. No addresses or pairing material are included here.

| Action | Result observed on the LAN |
| --- | --- |
| Read the Cast receiver and Denon | Cast reported standby, inactive HDMI, no Cast app and an adjustable level of 7/15. Denon main zone reported standby. |
| Lower the Shield volume for the trial | A new Cast report confirmed 1/15. No mute or receiver changes were sent. |
| Send one standard Wake-on-LAN packet for the current interface | No change in the Cast flags or Denon state in 30 seconds or at the later check. This trial did not demonstrate a working wake path. |
| Request the default Cast receiver without providing media | The client returned `RequestFailed`. By the first read at 4.2 seconds, the standby flag had cleared and HDMI was active. Later reads confirmed both flags. No Cast app or media session was present. The Denon stayed in standby. |

These were manual experiments. The Cast reader makes status requests only. [Google describes Cast standby in relation to HDMI](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.CastReceiverContext#getStandbyState). The screen was unobserved, Android power was unavailable and the physical TV state remains unknown. Do not automate the empty launch or retry an apparent failure without checking for effects.

The manual Windows keypad keeps one paired target. It reads power and the foreground package on the same connection used to submit short keys. If either changes between a tap and submission, discard that tap. Successful submission does not establish that the app acted.

The optional `--denon-input` check belongs to the Windows host. It uses the existing Denon main-zone reader. A background observation enables the keypad on the matching input. Each tap then needs a new matching read within one second before the host forwards the original Android TV revision and key. The receiver and Shield are separate devices, so a switch after the final read is still possible. A failed check discards the tap without retry or fallback. Omitting the option keeps the remote usable when only the Shield is reachable. The room controller still owns any future automatic routing.

For the next trial, pair Android TV Remote with the screen visible. Check power and foreground package against the physical display, Cast flags and receiver input. In `modules`, use the Android TV environment to preview with `python -m android_tv.cli wake`. The [manual wake test](../modules/android_tv/README.md#manual-wake-test) sends one [Android wake key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_WAKEUP) only with `--send` and an explicit asleep report. Check whether the Shield's remote service accepts the key and whether the original app stays in front. Keep volume and mute with the Denon during normal operation.

## Denon standby trial

The verified AVR-X3900H answered model, main-zone state and diagnostic reads on TCP 8080 while both zones reported off. One status read took about 15 ms. The optional diagnostic query took about 280 ms. This is a small sample. Signal fields remained populated with the receiver off and are hidden in standby. No Wake-on-LAN packet is necessary to read this installation. Waking it is a separate, unverified action.

Each of the two HA devices labeled for the left and right subs exposed two switched outlets. Confirm which channel feeds each actual load before enabling power coordination. An instantaneous zero-watt sensor reading does not prove a switch is off. Keep the existing integration unchanged.

## Information for room trials

- For the optional observer, the trusted HA origin and non-secret entity IDs for Denon main zone, LG, the Shield media player and remote, Roku, Panasonic and each subwoofer switch. Set a token locally only when using the observer.
- Actual Denon input names, LG model and HDMI port, eARC/CEC settings, player wiring, Panasonic model and outlet model numbers. Record which devices should remain on between scenes.
- A comfortable maximum dB setting, desired step size, and whether preserving overnight rotation wake justifies higher standby use. Establish a wired runtime and battery baseline before adding a dock.

For the first direct Windows trial, identify the Denon host and main zone. Compare read-only observations with the front panel and save redacted responses before enabling any commands. The other devices and HA mappings can wait for their own trials.
