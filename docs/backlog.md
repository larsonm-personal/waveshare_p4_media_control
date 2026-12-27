# Media puck backlog

**62 open | 151 done | 213 total**

[Completed work](done.md) | [Review findings](done.md#review-findings) | [Simulator checks](#simulator-checks) | [How to choose the next task](#how-to-choose-the-next-task) | [Module boundaries](#module-boundaries)

**Equipment setup.** [Discovery and pairing](#device-discovery-and-pairing) covers the PC and Webmin workflow. PAIR-04 and PAIR-05 can run independently with the installed equipment. [PAIR-06](done.md#device-discovery-and-pairing) covers the [offline Home Assistant search](../desktop/firmware/README.md#using-webmin).

**Next in the room.** [ROOM-01 and AVR-02](#direct-receiver) cover wiring and read-only receiver checks. Rehearse AVR-04 with [`.\run.ps1 -Firmware -DenonStepDemo`](../desktop/firmware/README.md#one-denon-step) or `puck.exe --denon-step-demo`. For the first live change, start with the receiver on and check the zone, units and a comfortable level. Verify one deliberate downward step against the front panel. Other equipment can stay disconnected. Only the separate trial limits you to one downward step. The normal live Home dial can change volume in either direction after you [set a room limit](../desktop/room_pc/README.md#use-the-dial).

| Order | Work | Finish line |
| --- | --- | --- |
| P0 | [Windows and P4 firmware](#windows-and-p4-firmware) | Rehearse discovery on the emulated P4 and compare its behavior with the board. |
| P0 | [Direct receiver](#direct-receiver) | Observe the main zone, then verify one deliberate, bounded change. |
| P0 | [Safe scenes](#safe-scenes) | Run Shield -> All off with feedback, cancellation and both plug confirmations. |
| P0 | [Reusable switch sub-scenes](#reusable-switch-sub-scenes) | Define Audio on and Audio off once, then rehearse arbitrary linked switches on the same firmware controller. |
| P1 | [Bindable equipment actions](#bindable-equipment-actions) | Measure the LG picture controls and bind the supported settings. |
| P1 | [Full equipment remotes](#full-equipment-remotes) | Open a scrollable stock handset for Denon, LG, Panasonic or Shield on the puck and Webmin. |
| P1 | [Keyboard shortcuts](#keyboard-shortcuts) | Pair the physical keyboard and test shortcuts through sleep and reconnect. |
| P1 | [Sources and display](#sources-and-display) | Finish the other three scenes and show measured playback and signal details. |
| P1 | [Closet IR](#closet-ir) | Learn one button independently, then permit only tested fallback actions. |
| P1 | [Physical puck](#physical-puck) | Reuse the same logic on the Waveshare and measure wake and battery behavior. |
| P1 | [Firmware updates](#firmware-updates) | Compare versions on the dial. Install the same signed app from a USB drive, the USB tool or temporary LAN administration. Recover over serial. |
| P1 | [Bluetooth media keys](#bluetooth-media-keys) | Try the handset and direct phone paths separately, then prove two BLE links can coexist. |
| Later | [Optional work](#optional-work) | Take one item only when a real use case needs it. |

Start the IR learning trial any time the closet is accessible. Start the board checks when the package arrives. Neither blocks the Windows work. **Needs** lists prerequisites. **Offline** means no live equipment is required. A first build may still download dependencies. **Room**, **closet** and **board** mark physical verification. An experiment can finish with a documented limitation and the corresponding control disabled.

Add each item as `- [ ] **ID** Title` and indent its notes and steps. Only top-level IDs count. After verification, record the result and mark the parent `[x]`. Run `python tools/backlog.py` from the repository root after adding or completing work. It moves completed items with their notes and updates the counts in both files. Use `--check` for a read-only check.

## How to choose the next task

**Prioritize emulator accuracy across modules.** Run the P4 firmware and its drivers wherever possible. Simulate the missing peripheral, peer or link. Feed it realistic bytes, timing and failures, then check what the firmware draws, sends and saves. Let the device decide the outcome. Document which parts still need comparison with the physical board or room equipment.

**Reuse an existing library first.** For each new device, check whether a maintained client already covers the actions we need on the intended platform. Bring it in through the package manager or build system, pin a tested release, and record its upstream link, license and setup in the module. Keep downloaded source, package caches and virtual environments out of the repo and shared source archives. Avoid copying library code or maintaining a second implementation of the same protocol.

**Keep the integration small.** Add just the code that translates our requests and the library's observations. Leave pairing, protocol details and subscriptions with the library where supported. Put room choices and retry limits in the caller. Reuse the existing scene worker for desired state, bounded attempts and cancellation. Keep volume gestures in the UI. If the library requires a running PC or another service, evaluate that separately for the P4. The desktop can use a diagnostic tool without making the final controller depend on it.

**Work in progress belongs in the repo.** Track prototypes and untested integrations here. The confirmation rules below govern what the running dial shows and what live actions it enables. Keep unverified behavior explicit in the notes and tests.

**With the equipment off**, favor a dependency install, one useful read path, or a fix based on a known failure. Verify with the actual dependency and a small number of synthetic examples. Stop at the first question that needs the physical device. Leave guessed ports, wake behavior, supported commands, timing values and fallback sequences out of live code. Record the next observation and how to check it in the room.

**Current examples.** TV-00a shows the active LG input or app alongside the Denon main zone. SHIELD-00 uses the Android TV client to identify the foreground package. Compare both with the actual receiver input in the room. The LG may show a single HDMI port across all AVR sources, and a running Shield app can remain in front when the receiver switches away. The existing Home Assistant smart plug integration stays in place.

## Module boundaries

Keep one application with a few small libraries. The application decides what this room should do. A reusable module handles one job. A small function and a test are often enough.

| Part | Owns | Keep outside |
| --- | --- | --- |
| Per-device code | Map library calls and results to explicit commands, units and observations | Scene names, other devices, HA entity assignments, screen text |
| Room policy | Scene and sub-scene targets, timing, volume limits, retries, interlocks and routing | Network calls, threads, rendering, system clocks |
| HID media keys | Translate allowed Consumer usages to press and release reports on one selected link | Radio setup, device identity, choosing the scene, playback state, AVR volume |
| Display and input | Round hit map, view data, LVGL drawing, volume step batching and pending dial changes | Device protocols, secrets, deciding which equipment to power |
| Windows and P4 | Clocks, storage, network I/O, physical inputs, scheduling and wiring the parts together | Duplicated scene or volume rules |
| Closet IR | ESPHome package, capture history, durable command format and client | Household codes, Denon fallback decisions and plug timing |

**Example.** A remote can link the [Denon library](../modules/denon/README.md) for input, volume, mute, sound processing, power and readback together. The caller owns room wiring, the volume ceiling and subwoofer timing. The [reuse study](module-reuse.md) shows the required dependency files and a tested headless remote.

**For each reusable change** keep a narrow public header or import, an example with fake data and a test that runs without the room. Pass time and results into decisions. Keep dependencies private to the target that uses them. Prefer plain values, explicit units and named functions. Extract shared code when two real uses agree. Skip plugin registration, a generic device hierarchy, a message broker, a required PC service and separate repositories. Keep room-specific labels, addresses, credentials and captures out of the examples.

**Where to put code**

- Give a reusable device client a folder such as `modules/denon/` with its own sources, tests, short README and minimal build instructions. Do the same for another protocol when its first real use arrives.
- Keep personal decisions in the room configuration and shared controller. A rule like "Phone leaves the TV off" belongs in a scene target. A rule like "never shut down before the last switch confirmation" belongs in one policy function shared by IP and IR.
- Keep the shared equipment model in [room_sim](../modules/room_sim/README.md). Keep Win32 events and virtual board peripherals under `desktop/`. The hardware project supplies board drivers and scheduling. Wire concrete functions together at startup. A new player should require a route, a client and a focused test, with no edits to other device clients.

## Windows and P4 firmware

The [shared firmware](done.md#windows-and-p4-firmware) and [emulator checks](done.md#simulator-reset-network-and-wake-tests) are in place. [PAIR-06](done.md#device-discovery-and-pairing) runs Home Assistant discovery on the emulated P4. [BOARD-02 and BOARD-03](#physical-puck) cover display, input and networking on the hardware.

## JSON pages and scenes

The [thirteen JSON items](done.md#json-pages-and-scenes) are complete offline. [Split the dial between two fixed scenes](json-controls.md#split-the-dial-between-two-scenes). The [page inventory](json-controls.md#what-runs-today), [scene properties](json-controls.md#scene-properties) and [conditional compression](json-controls.md#conditional-compression) describe the current files. The next room check is [SCENE-03](#safe-scenes).

## Bindable equipment actions

The [device picker](button-actions.md#choosing-a-button) supports fixed Denon compression levels, **Choose on tap** and [Home Assistant switches and lights](button-actions.md#bind-a-lamp). [Lighting scenes](button-actions.md#bind-a-lighting-scene) are available as one-time requests. For TV-03, compare the paired LG reports with the on-screen menu before adding picture controls.

- [ ] **TV-03** Identify controllable picture settings on the installed LG (Room, needs TV-01)
  - **Offline verified.** [Check picture settings](../desktop/room_pc/README.md#check-lg-picture-settings) compares original, changed and restored readings in live Webmin. The pinned client handled simulated results, including partial replies and access denial. Tested the report and context checks at phone and desktop widths. No LG pairing was saved and Find TV received no reply on the configured Wi-Fi. Pair the TV and identify the route (TV-01) before the room trial.
  - Using the paired client, compare read-only reports with the TV menu while manually changing one setting at a time. Identify TruMotion, the intended upscaling option and the intended brightness control. Record exact labels, value ranges or presets, read/write permissions and whether input, app, picture preset, SDR, HDR or Dolby Vision changes the result.
  - **Verify** a reversible change and independent readback for each available control in the same context. Restore its original value. Compare the pinned client with the [alternative library](button-actions.md#device-research) only for missing capabilities. Keep sanitized fixtures, document any limitations and distinguish TV processing from scaling by the Shield or player.

- [ ] **ACT-05** Bind supported LG picture values (Offline and Room, needs ACT-01, TV-03)
  - Add only the measured picture options to the LG adapter and expose each independently. Use direct TV control. Bind two different motion presets and a supported upscaling or brightness value without requiring a complete picture-mode change. Keep protocol strings inside the adapter.
  - **Verify** the expected TV menu and readback, including an unavailable preset. Change HDMI input or picture mode while a request is pending. Drop the stale request and refresh the choices. A sleeping TV stays asleep and Denon controls still work. Keep PC-only support explicit until BOARD-03 proves the board path.

- [ ] **ACT-06** Offer separate subtitle On and Off actions on the correct player (Research and Room, needs ACT-01, TV-01)
  - Check TV captions, a built-in app, Shield playback and a Panasonic disc separately as available. Record who draws the subtitles, which tracks and settings are observable and whether each route supports explicit enable and disable. Reuse the relevant player adapter. Label a menu key or blind toggle separately and send it only once on deliberate input.
  - **Verify** On twice and Off twice with visible subtitles. Try a title without a track, an app change and switching away from HDMI during a pending request. Never send to a different owner on a timeout or replay a toggle. Leave unsupported actions unavailable and record the tested route.

## Full equipment remotes

[Interaction, profile examples and device notes](full-remotes.md). The [offline gallery](../modules/image_remote/README.md) covers six reference handsets including the LG C6H and both Panasonic candidates. [Webmin layout editing](full-remotes.md#choose-a-handset) and the ESP-EMU partition reader work. Use the Denon sample to prove the same taps on the P4 and phone-sized Webmin. All profiles share one viewer.

- [ ] **REMOTE-02** Install selected artwork and bindings with the settings (Offline, needs REMOTE-01)
  - [x] Share `room.jsonc` handset selections and per-button overrides between the PC USB folder and authenticated Webmin. Preview the actual regions, change bindings without dispatch, restore default choices and keep editable and template pairs under `remotes/`.
  - [x] Pack each SVG with its button map in a 256 KiB partition. Parse the selected layout in LVGL and [measure storage and decoding](full-remotes.md#esp-emu-measurements) on ESP-EMU. The [room tests](../tests/desktop/room_pc/test_remotes.py) cover edits, stale saves, reboot, mismatched images, a damaged record and vector drawings from private traces. All four layouts survived the [OTA and recovery test](../desktop/firmware/tests/updates/check_ota.mjs) byte for byte.
  - [ ] Bring the profile directory and image import to the physical USB drive. Stage and verify a whole pair before changing the installed selection. Restore shipped images and maps together while preserving private additions and pairing. Keep the update file budget available.
  - **Verify** interrupt a physical drive import before and after the final write. Reboot into the prior or replacement pair, never a partial layout. Restore defaults with a private handset present.

- [ ] **REMOTE-03** Open and operate one full remote on the dial (Offline, needs REMOTE-01)
  - Add a JSON Equipment entry and one reusable device detail page. **View full remote** opens the named handset. Pin the same icon to close. Fit to screen width, clip to the circle, scroll smoothly by drag or knob, show a right-hand thumb and provide one-finger zoom and pan. Use one transform for drawing, hit tests and outlines. Draw the visible area from the LVGL SVG tree. Verify [label rendering](full-remotes.md#remaining-viewer-work), gradients and strokes at every zoom level.
  - **Verify** on the emulated P4 panel with [gesture traces](full-remotes.md#scrolling-zoom-and-feedback). Reach the top and bottom corners. Outline immediately and issue one intent on a valid release. A drag across keys, cancelled press, scroll or close issues none. Restore the prior page and position. Turning the knob here never changes volume.

- [ ] **REMOTE-04** Share the image remote with Webmin and add pinch zoom (Offline, needs REMOTE-02, REMOTE-03)
  - [x] Open **Full remotes** in Webmin. Show the installed SVG, scroll by touch, light the polygon and briefly show the actual transport result. Checked 340 and 390 px setup layouts, a 390 px live view and drag cancellation with local browser fixtures. The on-dial viewer and shared zoom remain open.
  - Add the same toggle to the equipment cards. Extend SVG with an authenticated local image, transform, thumb and polygon outline. Support [two-pointer pinch](full-remotes.md#can-we-pinch) anchored under the fingers. Synchronize the viewport with firmware before accepting taps. Keep the rim, image and outer page gestures exclusive.
  - **Verify** phone-sized HTTPS Webmin and the local panel agree on the button at several scales. A second finger, pointer cancellation, an old frame or a profile change cannot press a key. Confirm the image is cached across scrolls and signed-out requests cannot fetch it. Hardware pinch is a separate BOARD-02 check.

- [ ] **REMOTE-05** Bind each button to one direct command or qualified IR key (Offline, needs REMOTE-01, REMOTE-03)
  - [x] Save [per-equipment routes](full-remotes.md#control-method) in `room.jsonc` from Webmin or USB. The live P4 hit-tests the installed map and chooses IP only, IR only or IP first with IR backup. [Emulator tests](../tests/desktop/room_pc/test_handset_actions.py) cover two IR destinations, an unavailable API, a lost reply, stale views, receiver input and the volume guard.
  - [x] List Home Assistant IR candidates. Support named learned commands and export approved trials for the optional [ESPHome emitter adapter](../modules/closet_ir/home_assistant/README.md). Verified with a local REST peer and recording adapter.
  - Use the same dispatch path from the on-dial viewer. Verify the installed Home Assistant version, token permissions, selected emitter, range and per-key effects on real equipment. Check pairing or app changes during a tap. Keep power and Quick Select behind their equipment guards.
  - **Verify** against local peers and a recording IR sender. A scene change cannot redirect a device key. A lost LAN reply never triggers IR. Check stale app state, offline equipment, rejected IR assignments, volume ceiling and power guards. Use IR-03 and IR-04 for real IR qualification and delivery.

- [ ] **REMOTE-06** Map the Denon AVR-X3900H handset (Offline and Room, needs REMOTE-05)
  - [x] Draft the [RC-1262](../modules/image_remote/profiles/denon-rc1262/profile.jsonc) from the manual. All 45 regions are in the gallery, including the side light.
  - Check the RC-1262 against the physical handset. Start with main-zone source, volume and mute. Inventory sound modes, navigation, Info, Quick Select, zones and handset-local keys. Compare [candidate IR keys](ir-catalog.md#what-the-snapshot-actually-contains) for gaps.
  - **Verify** all button outlines in preview. Exercise one bounded volume step with the local receiver and then under AVR-04 conditions. Neither a preset nor an IR binding can bypass the limit or outlet checks. Check that Zone 2 stays unchanged.

- [ ] **REMOTE-07** Map the LG TV handset (Offline and Room, needs REMOTE-05)
  - [x] Map the [US MR26GA](../modules/image_remote/profiles/lg-ai-mr26ga-us/profile.jsonc) for the 83-inch LG C6H. Its 24 tap regions include four rocker directions and separate wheel and ring keys. Keep the older [MR23GN](../modules/image_remote/profiles/lg-mr23gn-us/profile.jsonc) available for other TVs.
  - Check the TV suffix, handset number, shortcut strip and heart button assignment. Verify short Home Hub versus held Input and volume down versus held mute. Use the paired webOS client for supported keys. Distinguish wheel click, directional edges and wheel motion. Record gaps for app shortcuts, pointer and voice functions. Check closet line of sight before relying on IR.
  - **Verify** after PAIR-04. One arrow produces one move on the TV. Back addresses the TV while the fixed icon closes locally. Check input selection, reconnect and unavailable keys without changing the selected player.

- [ ] **REMOTE-08** Map the Panasonic Blu-ray handset (Offline and Room, needs REMOTE-05)
  - [x] Draft the US [UB420](../modules/image_remote/profiles/panasonic-n2qayb001206/profile.jsonc) and [UB450](../modules/image_remote/profiles/panasonic-n2qaya000217/profile.jsonc) layouts. The 46-key UB420 separates Top Menu and Pop-up Menu. The 34-key UB450 combines them.
  - Once purchased, match the player, handset and remote mode from DISC-01 and IR-07. Verify the menu behavior of that variant and check CC versus disc subtitles. Check the installed client's key support separately from status. Assign confirmed closet IR commands for gaps.
  - **Verify** Home, Return and the available disc menu keys. Check chapter skip once with a lost acknowledgement. No automatic repeat, eject or power toggle. Confirm that missing player status cannot be mistaken for standby.

- [ ] **REMOTE-09** Map the NVIDIA Shield handset (Offline and Room, needs REMOTE-05)
  - [x] Draft the [2019 Shield remote](../modules/image_remote/profiles/shield-2019/profile.jsonc) with 16 regions, including four directions on the ring.
  - Match the generation and programmable key. Use Android TV Remote for navigation and media. Document explicit TV or receiver targets for volume and power. Keep voice, app shortcuts and wake unavailable where unsupported.
  - **Verify** one short key per tap with the Android TV peer and compare with the paired handset under SHIELD-01. Check an app switch mid-press, sleep and reconnect. Opening the image never wakes the player. Do not infer Shield IR support from the stock handset.

## Keyboard shortcuts

See the [assignment menu, shortcut guide and JSON examples](keyboard-shortcuts.md). Keep one global set of bindings. The [virtual keyboard](../desktop/firmware/README.md#virtual-keyboard) is ready. Try [player navigation](player-navigation.md) on the live Shield or in the offline demo. The [direct Bluetooth demo](player-navigation.md#direct-bluetooth-in-the-p4-demo) is ready for testing. HID-02 covers the physical Shield. Use **Settings > Shortcuts**, the **Shortcuts** button in Webmin or `pages/shortcuts.jsonc` to bind actions. Shortcuts and taps share the [button dispatcher](../modules/room_sim/home/buttons.cpp).

- [ ] **KBD-04** Pair the room keyboard as a trusted input (Board, needs BOARD-02, HID-00a, KBD-01)
  - Check the actual keyboard mode and the Waveshare host stack with Wi-Fi active. Share discovery, bonding and Forget with [HID-01](#bluetooth-media-keys). Either the keyboard or clicker can be the first physical input. Follow the negotiated prompt, including displaying a passkey on the puck for entry on the keyboard if requested. Keep setup input private. Enable shortcuts only for the selected keyboard. Record an anonymized report layout if it differs from the simulator.
  - **Verify** pairing keys cannot run an action. Try one navigation key or shortcut against simulated equipment, then repeat after sleep, disconnect while held and reboot. Record wake behavior. Check that an unrelated keyboard, a forgotten bond and a settings import cannot grant input access.

## Direct receiver

- [ ] **ROOM-01** Write down the actual wiring and operating limits (Room)
  - Record the Denon main zone, input names and devices on each HDMI port, LG model and ARC/eARC route, CEC behavior, player models, always-on equipment and the two existing HA plug roles. Compare the physical displays in standby, active and muted states. Agree on a conservative live volume ceiling.
  - [x] **Read the main-zone inventory.** [Check scene inputs](../desktop/room_pc/README.md#check-denon-scene-inputs) compares the loaded scenes with the Denon's source IDs, labels and visibility on demand. The installed receiver answered in standby. All four requested inputs appeared among 12 visible sources. Private observations are in the ignored `room-wiring.local.json` worksheet. It is separate from live settings.
  - [x] **Read assigned HDMI ports.** [Check scene inputs](../desktop/room_pc/README.md#check-denon-scene-inputs) matched three configured video routes to [Input Assign](../modules/denon/README.md#assigned-hdmi-inputs) in standby. The audio-only route had no assignment row. Webmin handled duplicate labels and a missing menu. The emulated P4 passed 36 requests on both ESP-IDF versions. The local worksheet records the receiver's assignments and HDMI control settings separately from physical observations.
  - **Still in the room.** Trace the reported connectors to the players and check the LG input and eARC path. Check whether the Phone scene can keep the receiver on with the TV off. Confirm the outlet assignments and listening limit separately.
  - **Verify** by mapping all four scene names to real routes. Keep unknowns explicit. Put private mappings in ignored local settings and only anonymized examples in tests. Check whether powering down the TV also puts the AVR in standby.

- [ ] **AVR-02** Observe the installed receiver directly from Windows (Room, needs AVR-01, CORE-01)
  - Add an opt-in direct read mode beside the demo and HA observer. Read a main-zone host from ignored local settings. Start with bounded local HTTP reads so HA can keep its existing connection. Capture sanitized standby and active responses. Check standby reachability without changing receiver settings. Time-stamp each result and expire it visibly.
  - [x] **PC watch.** The [PC room](../desktop/room_pc/README.md#watch-the-room) follows saved connections while the host is running. Pause or refresh from the PC. Each reading expires after 30 seconds. Failed credentials stop automatic reads. A stalled HA request cannot hold up a receiver update.
  - [x] **Standby recording and P4 review.** Recorded four main-zone reads over 6.547 seconds with `--denon-record receiver.local.jsonl`. Replayed them in the native viewer with no usable configuration. All four [emulated P4 panels](../desktop/room_pc/README.md#review-denon-readings-on-the-emulated-p4) showed standby without the retained level, input or mode. Confirmed expiry, HTTP 503 and recovery with a loopback receiver and no Home Assistant. Checked the browser notes export by reading number and elapsed time.
  - [x] **Record from Webmin.** [Capture the next active minute](../desktop/room_pc/README.md#record-receiver-readings) from normal polls and download a private JSONL file or a P4 review with INFO screen notes. Verified both downloads with a simulated receiver through mute, source change, outage, recovery and standby. A full minute produced 20 P4 frames, no control commands and no live dial restart.
  - **Active check.** Record a separate session while the system is in use. Note the real input label locally before comparing it with the alias in replay. Mark discrepancies against the INFO screen and save notes. Retain a separate sanitized XML fixture if a field was missing from the parser.
  - **Verify** against the front panel and a manual mute or input change. Block the test endpoint, restore it and confirm recovery without freezing the face. With HA absent the reading still updates. This mode issues no control commands and never substitutes demo values.

  - **In progress**. The read-only `--denon` viewer and standalone reader confirmed the installed receiver in standby. In a separate loopback trial, the packaged viewer received a simulated HTTP 503, checked the model again 5.1 seconds later and resumed polling. It stopped requesting diagnostics when the fake receiver entered standby. Still check the physical front panel, a manual state change and recovery on the room network.

- [ ] **AVR-07** Check the installed receiver's source and processing controls (Room, needs AVR-02, AVR-06)
  - [x] **Standby and offline checks.** All [13 advertised option values](../modules/denon/README.md#what-has-been-verified) on the installed AVR-X3900H matched the parser. Checked the [read-only comparison](../desktop/room_pc/README.md#check-denon-audio-settings) in the local view and phone-sized Webmin with simulated readings. A changed codec or missing final reading cannot confirm a restore. Fixed buttons on the emulated P4 changed a loopback receiver from Off to Medium and back. The comparison captured each step with exactly two writes from the buttons. The console and scenes now use the puck's compression restrictions. Rehearsed skipping an unavailable compression change while still applying Dynamic EQ and Dynamic Volume.
  - With the receiver already on at a comfortable level, record the current route and settings. Confirm factory input IDs against the wiring. Compare the read-only viewer with the receiver menu for PCM and a compatible Dolby or DTS source.
  - **Verify** one explicit change at a time. Check the reported source, compression, Loudness Management and Audyssey options, and restore the original settings. Record any mode-specific availability and automatic decoder names. Compare a [fixed compression button](../modules/page_config/README.md#equipment-buttons) with the same menu and diagnostic readback.

- [ ] **AVR-04** Try one deliberate downward step (Room, needs AVR-02, AVR-04a)
  - [x] **Timing and recovery rehearsal.** Verified all eight [P4 receiver responses](../desktop/firmware/README.md#one-denon-step) and the corresponding Windows guard and readback behavior with local HTTP receivers. Disconnecting during the final check sent no command. A different input at the target level could not confirm the step. After confirmation the display followed another remote without a second write. Restarting while armed discarded the action. The log includes elapsed time from the gesture. These are emulator observations only.
  - Compare the main zone in `--denon` with the quiet, unmuted receiver. Record the exact negative dB level and input. In `--denon-step START_DB`, confirm the starting value and target, arm once and turn down one step. Record the elapsed time, readback and front-panel result. The trial leaves the new level in place. Check explicit mute separately only after confirming the step.
  - **Verify** that the front panel and display agree, a second remote can take over, and disconnect discards pending steps. Demo and observer modes cannot write. Restart disarms the controls. Leave source selection, automatic wake and playback outside this trial.

- [ ] **AVR-08** Use the dial for normal listening on the installed Denon (Room, needs ROOM-01, AVR-04, AVR-08a)
  - [x] **Live firmware on loopback.** The [P4 dial](../modules/live_room/volume_control.cpp) requires a [room ceiling](../desktop/room_pc/README.md#use-the-dial). The [emulator tests](../tests/desktop/room_pc/test_volume.py) verified a downward turn and return, explicit mute and unmute, a -44.5 dB test limit, and no writes with the limit unset. The main zone updates before optional diagnostics. Stale readings triggered at most two repeat reads. A 1.35-second reply missed the 1.2-second deadline. A handheld change or disconnect stopped queued motion. No write was repeated. Home Assistant was offline throughout.
  - After AVR-04, confirm a comfortable maximum on the installed receiver. Use [Denon receiver > Volume limit](../desktop/room_pc/README.md#use-the-dial) or edit `volume_ceiling_db` in `pc_usb/room.jsonc` for the normal live dial. Leave it `null` to keep volume and mute disabled.
  - **Verify** at a quiet level with the front panel visible. Turn down, return to the starting level and check mute. A handheld change takes precedence. Losing HA leaves direct volume usable. Losing the Denon connection drops pending turns. Check the ceiling and delayed replies on loopback.

- [ ] **SIG-01** Separate the incoming signal from the listening mode (Room, needs AVR-02, SIG-00)
  - Compare the receiver's INFO screen with direct diagnostic responses for stereo, multichannel and HDR examples. Record confirmed codec, channels, sample rate, processing mode, HDMI input/output resolution and HDR separately. Keep slow diagnostics off the dial's request path.
  - **Verify** with redacted fixtures. A listening mode never fills a missing codec. A TV app never supplies an inferred resolution. Old diagnostics disappear during an input change and unsupported fields stay blank.

  - [x] **PC receiver details.** The PC monitor and recorder use the same diagnostic fields. In a loopback test, a PCM input and Dolby Surround listening mode appeared separately. Switching the receiver input during diagnostics discarded the previous signal. The [P4 room test](../desktop/firmware/tests/updates/check_room_reset.mjs) checks a one-time copy of compression and Audyssey choices. That update demo uses simulated media.
  - [x] **Live P4 display.** The live room shows the reported audio codec, sample rate and HDMI input on the dial. The listening mode stays on the receiver card. The offline example loses diagnostics on an input switch, then changes Dolby Digital to PCM on the same source. A missing codec stays blank. The live loopback test also covers a failed diagnostics request.
  - [x] **Channel and HDMI replay.** The same diagnostic request now includes the input channels. The [offline replay](../desktop/room_pc/README.md#review-denon-readings-on-the-emulated-p4) switches from Dolby Digital 5.1 to PCM 2.0 while Dolby Surround stays selected. Synthetic HDR10 input and SDR output labels clear when the next response omits them. Webmin and the saved report keep the individual channel names. The P4 passed all 34 loopback requests on ESP-IDF 6.1 and matched 33 native frames pixel for pixel in the display test.
  - **In progress.** The installed AVR accepted the combined request in standby and returned 20 positions with none active. Standby suppresses retained signal values. Compare [read-only reports](../desktop/room_pc/README.md#check-denon-audio-settings) with INFO during stereo, multichannel and HDR playback, including a format change on one input. Confirm whether the AVR supplies range labels at all.

## Safe scenes

### Reusable switch sub-scenes

Start with the [design and measured baselines](switch-subscenes.md), [offline switch example](examples/switch-scenes.proposal.json) and [proposed local HA mapping](examples/home-assistant-links.example.json). The demo uses simulated switches. The [live room](../desktop/room_pc/README.md#run-a-scene) uses the same [factory scenes](../src/defaults/README.md) with outlets linked through Home Assistant.

- [ ] **HA-07** Connect the enrolled account to the physical board switch adapter (Board, needs HA-07a, BOARD-03f)
  - [x] **Read saved links on the emulated P4.** [Check saved links](../desktop/firmware/README.md#using-webmin) reads each assigned switch or light once using the approved account. The [Webmin test](../desktop/firmware/tests/updates/check_ha.mjs) covers reboot, swapped roles, a pending edit, revocation and removal. A [Wi-Fi interruption](../desktop/firmware/tests/updates/check_ha_discovery.mjs) closed Webmin and discarded the result. The snapshot cannot authorize a write or satisfy a scene guard.
  - [x] **Stop the shared session on rejection.** A [lighting refusal](../desktop/firmware/tests/updates/check_ha_lighting.mjs) stopped both services and blocked receiver standby even though the server still accepted switch reads. The [switch adapter test](../tests/desktop/ha_switches.cpp) discarded a late reading.
  - [ ] **Physical board.** After BOARD-03f, verify the actual Wi-Fi station, protected storage, trusted time and installed HA certificate chain. Bind by stable role ID and compare the targeted reads with HA before separately enabling any actions. Never forward the token to a changed server or log it.
  - **Verify on hardware** reboot, replacement, revocation, reauthorization and removal. Try a lost reply and network loss with test loads first. Require fresh feedback for each dependent action.

- [ ] **HA-02** Verify the two installed outlets through the generic switch adapter (Room, needs HA-07, SCENE-10, SCENE-11)
  - [x] **Rehearse both outlets on the emulated P4.** [Loopback tests](switch-subscenes.md#check-both-outlets-on-the-emulated-p4) kept both outlets on from Shield to Roku and avoided duplicate commands with delayed feedback and lost replies. Losing only B at the final check named B, blocked standby and left manual volume usable. After shutdown, Webmin withdrew confirmation when B stopped reporting. [Retry off](../desktop/room_pc/README.md#run-a-scene) rechecked both and switched off only B when it came back on.
  - Keep the existing Home Assistant ESPHome integration unchanged. Identify two distinct outlet IDs for this room. Check the individual channel on any multi-outlet device. Confirm the load and state feedback independently for each outlet before binding Subwoofer A and B. Start read-only, then verify opt-in on/off with loads disconnected. Record whether the first read after each change still reports the old state, how long confirmation takes and what happens on reconnect. Compare with the [delayed feedback trial](switch-subscenes.md#delayed-feedback).
  - **Verify** Shield -> Roku keeps both plugs on. Shutdown waits for fresh off reports from both, including the final recheck. Loss of either reading holds the dependent power action and identifies the missing outlet. Direct AVR volume remains usable. No direct plug client or HA configuration changes are needed.

### Device discovery and pairing

- [ ] **PAIR-04** Confirm LG and Shield enrollment in the listening room (Room, needs PAIR-00)
  - **Room check so far.** On the saved Wi-Fi, Find Shield returned one Android TV Remote device. The client's read-only name check also identified it as SHIELD. Two Find TV attempts and additional SSDP and AirPlay discovery found no LG. TV power and the active input were unknown. Neither device was enrolled. No code, wake, input change or playback was requested.
  - **Restart check.** The [enrollment test](../tests/desktop/room_pc/test_enrollment.py) used simulated approvals and a temporary profile. After reopening, the installed clients reused the LG key and Shield credentials, reported a fresh HDMI input and foreground app, and started the P4 emulator without another pairing request. Use [Settings > Pair equipment](../desktop/room_pc/README.md#connect-the-room) in the running room for the physical checks below.
  - [ ] With the LG on, try **Find TV**. If it still gives no result, compare manual entry using the address on the TV. Approve **Pair TV** on screen. Reopen Media Puck and check a fresh input or app reading without a second prompt. Record which path worked for TV-01.
  - [ ] With the Shield visible, choose its Android TV Remote result and request a code. Enter the six characters in Webmin. Reopen Media Puck and compare the reported app with the screen. Leave wake and playback tests to SHIELD-WAKE and SHIELD-01.

- [ ] **PAIR-05** Confirm the real Home Assistant outlet assignments without switching loads (Room, needs PAIR-00)
  - **Room check so far.** Discovery on the saved Wi-Fi found one Home Assistant server matching the saved suggestion. Its HTTP API required authentication without redirecting to HTTPS. The room has no enrolled token or linked outlets. No credentials were sent, settings saved or loads switched.
  - **Read-only rehearsal.** The [outlet test](../tests/desktop/room_pc/test_accessories.py) uses two simulated dual-channel plugs with the P4 emulator. **Check states** read only the selected channels and left the profile, USB settings, dial readings and pairing deadline alone. Save rejected an offline channel. After saving with both available and restarting, the readings matched the new states and the token stayed out of USB files and the dial log. The physical channels still need confirmation.
  - Choose **Pair equipment > Home Assistant** and follow [Connect Home Assistant](../desktop/room_pc/README.md#connect-home-assistant). Check the suggested address, port and protocol against the intended server. The room advertised HTTP. Review the unencrypted connection warning or use a trusted HTTPS address. Enter the token only in the setup form.
  - **Verify** each role against the correct outlet channel in Home Assistant. Both installed plugs expose multiple channels. Compare the full IDs and use **Check states**. If the mapping is unclear, stop before saving. Reopen the PC controller and compare both fresh states with Home Assistant. Check that `home_assistant.jsonc` contains the server and entity IDs and that the token stays out of the USB files and logs. Leave power tests to HA-02.

### Equipment and room trials

- [ ] **TV-01** Identify the actual LG route (Room, needs TV-00)
  - Use the LG connection from PAIR-04 or run its TV check first. The standalone viewer below uses its own pairing file. To use that workflow, run `pair` once and `status` from a fresh process. Use `desktop/players/tv_view.py --paired` with the LG environment and the Denon settings, or `watch` for TV-only readings. Compare a built-in app and the HDMI input that carries the AVR. Switch sources on the Denon using the existing remote. Record which fields change, the LG model, input ID, sound output and any CEC side effects for ROOM-01. Leave missing data unknown.
  - **Verify** key reuse after reconnect, app-to-input mapping against the TV menu and how the receiver route differs from the TV route. Check whether the TV reports standby before losing the connection. A lost connection alone cannot confirm power off.

- [ ] **TV-02** Check whether a separate LG command is needed (Room, needs TV-01, ROOM-01)
  - Compare the installed behavior with SCENE-07. With the room prepared for power testing, record TV off -> AVR standby and TV on -> AVR wake separately from the reverse directions. Note delayed input changes and the time until the route stabilizes. Keep unobserved directions unknown.
  - If the TV already follows the receiver reliably, record that observation and close this item. Otherwise use the existing library for the first missing action. For an input change, check the current route before sending and wait for a matching reading. Only test wake or standby after verifying the CEC and subwoofer power rules.
  - **Verify** the physical display and receiver agree, a failed TV request leaves direct receiver controls responsive, and no always-on PC is required by the proposed board path. Select a board-compatible dependency separately during BOARD-03.

- [ ] **AVR-05** Verify explicit wake, standby and input commands (Room, needs AVR-02, HA-02)
  - Keep command encoding in the Denon module and the interlock in room policy. Use observed standby behavior to choose a direct main-zone wake method. Test one explicit command at a time behind the subwoofer checks. Measure readiness before selecting an input. Read back the native source, power and zone. Record any CEC effects. Keep IR optional.
  - **Verify** on an idle system. An already satisfied target sends nothing. A lost response triggers a read, never a power toggle. Other zones stay unchanged. Restore the initial state and document which operations worked with HA media entities unavailable.

  - **In progress**. The discrete main-zone power paths are covered by offline tests. No sender is connected to the viewer. Both subwoofer devices exposed two outlet channels, so confirm load mapping before an automated sequence.

- [ ] **SHIELD-WAKE** Confirm sleep, wake and HDMI behavior with the display visible (Room, needs SHIELD-WAKE-CLI, CAST-01)
  - Pair Android TV Remote. Compare its power report, both Cast HDMI flags, the physical screen and the Denon input at Home, asleep and awake. Record the actual network connection and CEC effects. Confirm whether [simplified wake buttons](https://www.home-assistant.io/integrations/androidtv_remote/) affect the installed remote.
  - **Trial so far**. One Wake-on-LAN packet caused no observable change. An empty Cast launch returned an error while the HDMI reports changed to active. No media session started. Neither method is a confirmed wake action.
  - **Verify** from `modules` with `python -m android_tv.cli wake` for the preview and `python -m android_tv.cli wake --send` for the trial. Check the display after the asleep case. Repeat while already on and expect no key. Check that an existing app stays in place and that the receiver and plugs follow the intended power sequence. Leave automatic wake disabled until confirmed.

- [ ] **SHIELD-01** Route transport to the selected Shield app (Room, needs ROOM-01, CORE-01, SHIELD-01b)
  - [x] **Check the live input on each press.** The [emulated P4 tests](../tests/desktop/room_pc/test_navigation.py) caught a switch from Shield to Roku between polls. [Routed keys](player-navigation.md#decide-once-per-press) now require a fresh main-zone match within one second. A late reply, an app change or a disconnect dropped the press. A new tap after returning to Shield sent one short key. Verified the equipment log and missing-app controls in the local browser and HTTPS Webmin. The Android TV client emitted separate Play, Pause, Play/Pause, Previous and Next keys. App behavior still needs the room check.
  - With the Shield visible, pair the observer once. Start `status` from a new process, then use `watch` while switching apps, opening search, entering standby and waking with the physical remote. Record model, package IDs, keyboard behavior and whether standby drops the connection. Switch the Denon away and back to check which observations identify the active route.
  - Run the paired preview with the exact Denon input label. Compare the delay with the standalone remote. Change inputs on the physical remote, tap once and return to the Shield. Check that the dial stays quiet until the next press. Record any slow checks or ambiguous input labels.
  - Compare the paired preview with the visible app before enabling `--send` at low volume. Try directions and Back first, then play/pause and skip in each app. Record separate capabilities for accepting a key and reporting playback. Use a small mapping at the app boundary. Use these results as the IP baseline for the [direct Bluetooth trial](#bluetooth-media-keys).
  - **Verify** play, pause, previous and next against each app used. Unavailable actions are disabled. Changing source mid-press cannot send the release or the next command to Roku. Volume and mute always stay with the AVR.

- [ ] **SCENE-03** Rehearse one complete evening on Windows (Room, needs AVR-04, AVR-05, TV-02, SHIELD-01, SCENE-06, SCENE-13)
  - [x] **Rehearse on the live P4 image.** The [room tests](../tests/desktop/room_pc/test_live_scenes.py) ran Off -> Shield -> All off with local Denon and HA servers and simulated TV and player reports. The [dial and Webmin](../desktop/room_pc/README.md#run-a-scene) distinguish a sleeping Shield from missing feedback. No automatic wake or playback.
  - [x] **Interrupt shutdown.** A Cancel tap before dispatch prevented the write. During an outstanding plug request it stopped the remaining steps. Replacing Off with Phone read both plugs again and restored only the one that changed. Losing the LAN stopped shutdown and reconnecting did not resume it.
  - Use the offline trace from SCENE-05 as the reference for Off -> Shield -> All off. Compare the actual ordering and waits with the loads disconnected before normal use. Exercise a manual input change, a scene switch during shutdown, an HA outage, a TV timeout and a full LAN outage.
  - With the Denon already on the Shield input, pick Shield once with the player awake and once with it asleep. If CEC leaves the player asleep, show that it needs waking. Only automate a wake confirmed by SHIELD-WAKE, then recheck the route after CEC settles.
  - **Verify** actual device state against a timestamped, redacted sequence. Discard unsent work on cancellation or reconnect. Account for already accepted writes with fresh readings before declaring success. Unknown power never displays as confirmed off. Losing the LAN leaves local navigation and a visible retry. No PC service is required by the eventual board.

## Sources and display

- [ ] **ROKU-01** Add the Roku route (Room, needs SCENE-01, ROOM-01)
  - Identify the model and check [IR eligibility](https://www.roku.com/products/accessories) and line of sight from the closet Athom. For an IR-capable player, try one visible arrow with IR-10, then qualify each of the [seven navigation keys](player-navigation.md) separately. Reuse saved IR references and the direct ESPHome path in IR-04. Keep unsupported keys disabled. Check app observations and power behavior independently. Allow a continuously powered player to stay on.
  - [Roku's ECP guidance](https://developer.roku.com/dev/docs/external-control-api) restricts third-party commands. Clarify applicability before implementing direct IP keys. If IR is unavailable, test the two LG remote paths in the [navigation plan](player-navigation.md) before relying on HDMI-CEC.
  - **Verify** one visible move per tap, including a fast second press. Measure hold behavior and check that a lost Athom reply cannot repeat a command. Test play and replay separately in the channels used. An unsupported skip never becomes a guessed second press. Switching away leaves other players untouched.

- [ ] **DISC-01** Add the Panasonic route (Room, needs DISC-00, SCENE-01, ROOM-01)
  - The player has yet to be purchased. Expect a UB420 or UB450. Check the network and status capabilities of the chosen model first. Record the player's model and firmware. Run `disc_status.py HOST --watch` from the module environment on the same subnet. Compare the player's display with the reported states and times before and after a title or chapter change. Record ambiguous states and any missing duration. Repeat with `desktop/players/disc_view.py --host HOST --denon-input "INPUT"` and the exact Denon label. Switch away and back with the remote.
  - Check the model's IP support for arrows, Select, Return, power, play, pause, chapter, disc menu and time. Keep Top Menu distinct from player Home. Record unsupported actions for manual IR learning. Prefer named buttons over menu macros.
  - **Verify** no disc, menu, paused and playing states. A missing duration hides remaining time. An ambiguous chapter response never triggers a second skip. Eject and power toggles stay manual.

- [ ] **HEOS-01** Find out which player data follows the phone (Room, needs HEOS-00, PHONE-01a)
  - Run `heos_status.py HOST --list` and identify the receiver. Follow that player with `--watch` during a known HEOS session, then compare its reported state and source ID with the main-zone input when switching to Bluetooth. Use `--title` locally if needed. Keep track names and IDs out of shared notes.
  - **Verify** that a pause, track change, phone lock and disconnect produce the expected changes. Check for a stale HEOS title or position after changing inputs and for a missing clock. Keep phone progress unavailable unless the readings consistently match the phone. Record missing information separately from which endpoint accepts a media key.

- [ ] **PHONE-01** Play phone audio with the TV off (Room, needs AVR-05, SCENE-01)
  - Pair the phone directly to the AVR and select the confirmed Bluetooth input. Keep audio off the puck. Check reconnection, metadata and which endpoint actually accepts transport keys under [PHONE-01a](#bluetooth-media-keys). Leave unsupported buttons disabled.
  - **Verify** a switch from Shield to Phone retains the subs, avoids an unintended CEC shutdown and clears the video fields. A disconnected phone never appears as playing.

- [ ] **VIEW-04** Check the dial in use and match formats to the active source (Room, needs VIEW-04a, VIEW-04b)
  - Follow the README instructions under **Follow the Denon input automatically**. With the physical remote, go from a Cast session to a playing disc, then to an unrelated input and back. Check for a blank clock between players, a receiver-only view on the unrelated input and a fresh title or position on return. Note the actual labels, time to first useful report and any stale fields. Repeat once with one player unavailable.
  - Compare Home with the Denon INFO display, LG display and player during a disc, a Shield app, a live stream and a switch to Phone. Record which source identifies the encoded video, resolution and HDR. Keep receiver mode, input audio, HDMI output and video codec distinct. Verify the optional HA player clock against pause, seek and app changes.
  - Record the Shield input exactly as `puck.exe --denon` reports it. Run `desktop/players/cast_view.py --host HOST --denon-input "INPUT"` in the Cast environment during a known session. Compare progress across pause and seek. Switch the Denon away and back while casting and check the HDMI flags and when the title and timing clear or return. End the session and check for stale media. Check which formats include explicit codec strings. Repeat with a native app and record gaps separately from Android foreground package and Denon INFO data.
  - Save a display preference, relaunch the live room viewer and check legibility from the listening position. Compare elapsed and remaining time during a pause and a player change. Check that the hidden format choices still leave enough information to tell a lost connection from standby.
  - Try changing scenes and scrolling Settings one-handed. Record missed taps, accidental volume steps and labels that are hard to read. Check whether the defaults, timer choices and persistence are useful before saving options to the board. Cover return from Settings while a source change is still in progress.

- [ ] **ROOM-02** Check all scene changes and physical overrides (Room, needs SCENE-03, ROKU-01, DISC-01, PHONE-01, VIEW-01)
  - Keep the 25 simulated start and end pairs passing for each TV power mode in `tests/desktop/simulator/scenes.cpp`. Check the distinct physical paths in the room, including video > audio, audio > video, player > player and partially completed shutdown. Record actual timing and discrepancies.
  - **Verify** a source change clears old titles and routes controls only when confirmed. A manual change can supersede the target. Repeated selection does not cycle sound equipment. All off leaves independently owned devices alone.

## Closet IR

See [catalog findings, menu paths and experiments](ir-catalog.md). Start with IR-02 and IR-07 when the physical remotes are handy. The IR-09 finder is ready for the one-handed IR-12 trial. Try **Trial examples** in the catalog to rehearse reviewing results without equipment.

- [ ] **IR-02** Learn and confirm one reversible button (Closet)
  - Use the current learning guide in `modules/closet_ir/README.md`. Capture two short presses of Denon Info, compare frames and save one in the ignored local library. Preview, then explicitly transmit once with the doors closed while observing the display. Record placement and carrier assumptions. Both CLI paths preview by default. Named `send` works offline for preview, while `replay` reads node RAM. Add `--transmit` only for the physical trial. The firmware's direct `ir_replay` action is always live.
  - **Verify** a visible result without relying on the blaster hearing itself. Confirm that a saved waveform survives a client restart, while an expired RAM reference is rejected. Keep device keys and learned signals out of the shareable package.

- [ ] **IR-03** Qualify individual backup commands (Closet, needs IR-02, HA-02)
  - Test Denon discrete on, standby and input selection separately from Panasonic menu, audio and subtitle buttons. Classify each as repeat-safe, manual only or unverified. Check optical reach. Keep RF433 disabled. Treat received remote keys as reasons to refresh state.
  - **Verify** repeat-safe power commands from both starting states under the plug interlock. Retain only independently observed successes. Volume steps, toggles, play/pause and menu sequences remain excluded from automatic recovery. Self-echo never produces another burst.

- [ ] **IR-04** Use one qualified fallback without a permanent bridge (Room, needs IR-01, IR-03)
  - Test a narrow direct ESPHome send path usable by the target board. Keep learning and editing in the desktop tool. Check API availability and memory cost before adding a board dependency. If impractical, keep manual IR available separately. Refresh state before and after one approved fallback per action and selection.
  - **Verify** a dropped IP response, confirmed success before fallback, no Wi-Fi, unavailable blaster, delayed acknowledgement and cancellation. Never equate an accepted IR send with a changed appliance. No duplicate or delayed output. HA failure still blocks plug-dependent shutdown.

- [ ] **IR-07** Check two remote families against the Athom (Closet, needs IR-02, IR-05)
  - Record the Denon remote ID, Panasonic player and handset models and their selected remote modes. Learn two short presses of each of two distinct keys per remote. Save only private local recordings. Record whether the receiver sees repeats or long gaps. Compare against DNK-04-01, the RC families and PAN-B0-00.
  - **Verify** the 44 versus 48 data-pair discrepancy, carrier assumptions, lead timings and command identity. Preserve a mismatch as evidence. Keep the learned button if it is the only reliable option. Check that the TV and Roku are optically reachable before adding them to the trial.

- [ ] **IR-08** Find a profile using two learned buttons (Offline and closet, needs IR-05, IR-07 for physical validation)
  - [x] **Offline matcher.** `modules/closet_ir/ir_match.py` compares four local presses in A1 A2 B1 B2 order against one cached database. Each press must fit the same candidate frame as its partner. Preserve tied names, reject indistinguishable buttons and require one family to explain both keys. Use the measured spread of each pair by default. Make a repeat separator or different tolerance an explicit diagnostic choice.
  - [x] **Windows preview.** `desktop/ir/ir_match_menu.py` produces a separate result menu with family scores, press details and the original preview warnings. The normal catalog has [three simulated examples](ir-catalog.md#match-two-learned-buttons). The generated results carry no saved command names, raw recordings or carrier estimates.
  - **Verified offline** with synthetic jitter, a shared power key, one-button hits in different families, tied remotes, aliases, noise, repeat gaps and a deliberately wrong carrier. Searching all 5,368 profiles for synthetic Info and Back timings recovered DNK-04-01. The Panasonic workflow rejected different recording lengths until an explicit gap isolated the repeated frame. The input library stayed byte-identical.
  - [ ] **Physical validation after IR-07.** Compare the same four captures against the actual handset and record the spread, frame lengths, repeated sections and ties. Resolve the Denon frame length discrepancy before drawing a conclusion. Keep no-match captures in the private library. Confirm that a failed search never changes an assignment.

- [ ] **IR-10** Test one candidate and record the observed effect (Closet, needs IR-02, IR-10a)
  - Start with a reversible overlay. Compare the single transmitted frame with an independent observation, record the actual remote mode and result, then reopen the private snapshot. Test cancellation before attempting a different candidate. When assignments exist, provide a way to undo a proposed assignment.
  - **Verify** cancelling, holding a finger down, timing out, hearing self-echo and switching scenes cannot issue a second send. One successful key leaves the rest unverified. A toggle alias or unresolved Denon mismatch stays out of automatic fallback. Keep receiver power trials under IR-03 and both HA plug prerequisites.

- [ ] **IR-11** Use a private button pack on the installed P4 (Board, needs IR-03, BOARD-02, IR-11b)
  - Build a private set from physical trials and measure it with the display and network active. Check the reported source, revision, warning and trial against the journal. Keep the desktop catalog optional. Use IR-11a to review candidate changes before replacing a local pack. Review the upstream license, notices and source distribution before sharing a generated pack.
  - **Verify** cold boot and normal control with the PC, database and internet absent. A changed waveform requires a new observation. An interrupted import retains the previous pack. Keep learned signals and credentials private. Measure direct ESPHome connectivity separately under IR-04.

- [ ] **IR-14** Validate guided questions against handsets (Closet, needs IR-13, IR-02)
  - Run the [listener](ir-catalog.md#use-saved-presses-or-the-athom) with the real receiver. Check a short press, a repeat, background IR, a missing key, a restart and the same key on a second remote. Check whether the requested key label is recognizable on the handset.
  - Compare the top candidates and number of answers for Denon, Panasonic and LG against the four-press matcher. Keep raw-only Denon results distinct. Check a second reversible button independently and record unresolved cases before enabling any transmit path.

- [ ] **IR-12** Playtest the finder one-handed (Room, needs IR-09)
  - Try the same Denon input, Panasonic top menu, ambiguous LG power label and missing brand with the dial. Start from IR remotes and alternate which path is tried first. Check that the distinction between a remote ID and a device model is clear.
  - With no handset, find the three Panasonic disc profiles that list both Menu and Next. Compare wheel travel with browsing the full list. Check whether the raw-only exclusion on Denon makes sense before and after **Clear filters**.
  - **Verify** elapsed time, detents, wrong taps and lost places after Back. Compare the filter with the family list. Leave transmissions off and check the volume before and after. Repeat with a small local menu on the physical dial after BOARD-02 before deciding whether it needs the full directory.

## Physical puck

- [ ] **BOARD-01** Establish a recoverable hardware baseline (Board)
  - Check the exact Waveshare revision, battery and radio module. The first hardware build targets ESP32-P4 v3.1 through v3.99 and 32 MB flash. Verify both against the actual unit before installation. Build the vendor example first. Record working ESP-IDF, BSP, wireless and LVGL versions, USB orientation, restore steps and a known-good artifact outside source control. Test panel, touch, direction pulses, IMU and wireless in isolation.
  - **Verify** clean rebuild and repeatable boot. Record actual encoder pulses per revolution, direction, bounce, button behavior and baseline memory. Do not assume the simulated 60 steps or a pushable knob.

- [ ] **BOARD-02** Drive the shared face and input map (Board, needs BOARD-01, BOARD-02c, CORE-01, VIEW-02)
  - Check the existing `FaceView` mount and vendor LVGL touch driver on the real screen. Verify CW/CCW pulse polarity, measure bounce and tune filtering if needed. Map motion and power to the existing actions. Give LVGL one owner. Check color format, clipping, font availability and memory. Keep haptic feedback optional. Before choosing buffers, check the vendor driver's PSRAM, DMA and alignment requirements and measure refresh latency with the actual touch driver active.
  - **Optional [pinch check](full-remotes.md#can-we-pinch).** The current CST9217 driver reports one point. Test whether the panel reports two moving contacts before changing the driver, LVGL or emulator. Record the result. Keep the one-finger zoom control either way.
  - On the physical puck, save a display preference, power-cycle and verify it persists. Choose **Restore defaults** and restart again. Check that the embedded value returns, private connections stay intact and no scene starts.
  - **Verify** the same input traces on both hosts across center, edges, directions, long turns, and wake tap. A real turn counts once per detent. Haptics cannot trigger a motion loop. No physical media commands are needed for this test.

- [ ] **BOARD-03f** Provision and join the actual Wi-Fi network (Board, needs BOARD-01, BOARD-03e)
  - Establish [protected device storage](../modules/wifi_settings/README.md#device-integration) and confirm entropy before generating the first key. Use the same USB mass storage endpoint as FW-05. Restore the blank entry before sharing and after clean eject. Use the stored station settings with RAM-only driver storage. Allow another USB import without a working network.
  - **Verify** editing the template in Windows, eject, unplug before confirmation, an unavailable access point and a wrong passphrase. Check that the next connection shows the blank template. Verify a successful join, reconnect, firmware upgrade, rollback and recovery with the same device key. Check for unintended plaintext copies and measure startup and memory. Confirm the admin listener stays off after changing to an unapproved SSID.

- [ ] **BOARD-03** Run the proven network paths on the puck (Board, needs BOARD-02, BOARD-03f, AVR-02)
  - The [protocol test](../modules/denon/README.md#emulate-the-receiver-test) and [display test](../desktop/firmware/README.md#read-only-denon) passed on the vendor SDK in emulation. Use the same `EspReader` over Wi-Fi for a read-only session with the installed receiver. Add other paths only after their Windows trials. Keep keys private and refresh observed state after reconnect. Measure peak RAM and response time during network timeouts. Compare the free internal heap and largest block to BOARD-03c with the real panel buffers and Wi-Fi enabled. Repeat with a representative full diagnostics reply before adding another reader.
  - **Verify** with the PC off. The face remains responsive through HA restart, lost Wi-Fi and receiver standby. No stale command survives a reboot. Repeat the one-step and Shield trials only after BOARD-03d, AVR-04 and SCENE-03 pass.

- [ ] **BOARD-04** Measure wake, idle power and first-turn behavior (Board, needs BOARD-03, BOARD-04a)
  - Compare panel-off, light sleep and deep sleep with the actual battery and IMU. Start at 60 s dark and four idle hours to sleep. Inhibit deep sleep during active AV or a transition. Check the idle timer with stale readings. Measure whether the 1,200 ms wake-read window is practical on Wi-Fi. Try a handheld level change in the dark and a source change before the first reply. Test PWR and motion separately. Treat overnight knob wake as unproven.
  - **Verify** first detent applied once against fresh state after a dark-screen turn, wake tap consumed and no startup from an off-room turn. Record first-action latency, false wakes, idle current and runtime for each mode. Choose a measured light-sleep option if deep sleep loses the required input.

## Firmware updates

- [ ] **FW-03** Upload with the USB tool and recover over serial (Board, needs BOARD-01, FW-03a)
  - The [board driver](../hardware/main/usb/device.cpp) queues vendor packets for the [receiver](../modules/firmware_update/README.md#usb-receiver). Set [USB IDs](../hardware/release/README.md#physical-usb-configuration) and verify the native connector, local PWR entry and Windows driver binding. Check room idle and outstanding writes. Use the [PC tool](../desktop/firmware/usb/README.md#physical-interface) with observed descriptors and the router off.
  - **Verify** cable removal during a write, prompt expiry, final reply delivery, reboot and driver rebinding. Use the [serial package](../hardware/release/README.md#inspect-the-serial-package) with an unbootable app. Record both cable orientations, recovery steps and the saved wheel after repair.

- [ ] **FW-04** Add Firmware to temporary LAN administration (Board, needs ADMIN-02, FW-04a)
  - Use the real [HTTPS session](firmware-updates.md#lan-administration) for a browser upload and status. Use the configured Wi-Fi station and its current IPv4 subnet. Keep the listener closed at boot and the trial certificates, password and fake addresses out of the board profile. Preserve local approval and the room idle check.
  - **Verify** a local upload, refused guest access including IPv6, expired session, router loss, simultaneous USB attempt, interrupted reply and explicit closure. Check display responsiveness and internal memory under TLS load.

- [ ] **FW-05** Copy an update through a USB drive in Explorer (Board, needs BOARD-01, FW-02)
  - The [driver](../hardware/main/usb/device.cpp) exposes only the dedicated volume through espp/usb_device. Verify initial provisioning on erased flash and refusal of a damaged or missing partition. Check host handoff, clean eject versus detach and private ownership during review. The [shared drive reader](../hardware/main/usb/drive.cpp) handles settings, one-use credential forms and firmware. Confirm the second read rejects a changed file and neither app slot is touched before approval.
  - **Verify** Explorer copy and eject with the router off, competing uploads, unplug mid-copy, multiple binaries, a changed or truncated file, insufficient space, cancel and a stale file after reboot. Confirm normal rollback and that the PC sees just the one shared volume. Check that Explorer respects the read-only templates, that replacing a live file from a template leaves it writable and that the next connection repairs any missing or altered templates.

- [ ] **FW-05a** Check whether a separate USB stick is practical (Board, needs BOARD-01)
  - Check the exact board revision for [USB host support and power to a stick](firmware-updates.md#usb-drive-mode). If supported, mount a test stick and read the same release record offline.
  - **Verify** insertion and removal alone leave both app slots untouched. Record any hardware limitation and keep this independent of the Explorer workflow.

## Bluetooth media keys

Keep the phone audio path direct to the AVR. Use one button path at a time. Start with PHONE-01a while waiting for the board. Use the [standalone router guide](../modules/hid_remote/README.md) for the demo controls and P4 check.

- [ ] **PHONE-01a** Try the receiver's existing transport controls (Room)
  - At a low, known receiver level, use the phone as the Bluetooth source with the TV off. Try one Play/Pause from the Denon handset while listening to a familiar app. Repeat while locked. Check Next separately and note exactly which title or progress data is observable.
  - **Verify** one input gives one action on the intended app. If it works, check for a supported receiver control that invokes the same function or qualify one learned handset command under IR-03. Test each route in isolation. Use HEOS-01 to compare metadata separately. Do not assume generic HEOS transport controls operate Bluetooth. Never retry a toggle.

- [ ] **HID-03** Pair directly with one phone (Board, needs BOARD-02, HID-00a)
  - Confirm the radio model and firmware with Waveshare's Bluetooth and Wi-Fi examples. Check which host stack can use the [esp-extconn link](../hardware/README.md) before connecting the HID profiles. Bring up only the HID device role first. Open advertising for one minute from the dial. Use the stack's negotiated pairing prompt, allow cancel, remember one bond, support disconnect and confirm Forget. Never treat a matching display name as identity.
  - **Verify** the bonded phone subscribes to the input report and receives neutral before the first press. Try Play/Pause, Next and Previous with a locked phone and with two apps recently active. Check audio stays on Denon and wheel turns stay local to the receiver. No playback claims from sent keys.

- [ ] **HID-01** Accept one external keypad (Board, needs BOARD-02, HID-00a, HID-01a)
  - Use the BLE HID host alone. Start scanning from the dial, choose one nearby clicker, read its Report Map and check how the SDK supplies the Report Reference ID and value. Feed those into the tested decoder and save only the chosen usage and action against the bonded identity. If the layout differs from the samples, add a small anonymized fixture before extending support. Consume a test press, support a new binding, cancel and forget. For a screenless clicker, explain the available pairing method. Consider USB after checking VBUS and the connector.
  - **Verify** an unknown peripheral cannot send keys, repeats do not retrigger a toggle and unplugging a held button releases it. Reboot and reconnect to the saved identity. Verify a changed binding and that the clicker decoder ignores keyboard and volume events. Use [KBD-04](#keyboard-shortcuts) for an explicitly linked keyboard.

- [ ] **HID-04** Check simultaneous input and output with Wi-Fi active (Board, needs HID-04a and the two roles under test)
  - Test keyboard and Shield after KBD-04 and HID-02. Run the phone and clicker case independently after HID-03 and HID-01. Connect in both orders and disconnect each one first. Trace role, connection handle and subscription state without storing addresses. Check each arm independently while polling Denon, while Wi-Fi is unavailable and after sleep.
  - **Verify** an input connection cannot replace the player's notification handle. Loss of the input releases the output. Loss of the player clears pending keys, with only neutral on resubscription. The wheel and touch keep working after either loss. Use the explicit per-connection sender from HID-04a. Verify actual bond restoration and input subscriptions after sleep. Keep touch-only output usable independently.

- [ ] **HID-05** Try deliberate control during a LAN outage (Board, needs HID-03, HID-05a)
  - After the receiver reading expires, offer an explicit **Control Phone** choice only for a ready bonded phone. Keep the destination visible and hide unobserved playback state. A scene change, disconnect or exit cancels the selection.
  - **Verify** automatic routing stops on stale input. One deliberate press works with Wi-Fi off, the TV stays off and reconnection triggers no replay. Compare usability with the original Denon remote before keeping this mode.

- [ ] **HID-02** Try the puck as a Bluetooth remote for Shield (Board, needs BOARD-02, HID-00a, KBD-06)
  - Pair the puck as a HID device to Shield. Start with dial taps so the keyboard can be tested separately. Compare all seven navigation commands with Android TV Remote in the launcher and one playback app. Check cursor Home versus launcher Home, Escape versus Back and Enter versus Select. Record compatible reports and app differences.
  - **Verify** selection alone cannot wake a sleeping player. Try a short tap, held arrow and release, then the explicit offline route with Wi-Fi down. Check latency, wake behavior and reconnection. Keep one output per press. Never replay an uncertain command over IP or IR. Combine with a real keyboard under HID-04.

## Optional work

- [ ] **TEXT-01** Try a paired phone keyboard (Room, needs SHIELD-01)
  - Start with an existing paired control surface for D-pad, Back, Select, Next and short text. Show the destination before sending. Consider a wired USB HID output only after checking native-port availability and the cable to the target.
  - **Verify** changing the scene cancels unsent text. Keep text out of logs and saved settings. The physical remote remains usable without the phone.

- [ ] **ADMIN-02** Enable local administration temporarily (Board, needs ADMIN-01, ADMIN-02a, ADMIN-02c, BOARD-03)
  - Provision [private settings](../modules/local_admin/README.md#private-settings) and a per-device TLS key outside the firmware bundle. Compare the per-device certificate in the browser with the fingerprint on the dial before signing in. Repeat after certificate replacement. Start the [portal](../modules/local_admin/portal.h) on physical request only. Show the one-hour countdown and immediate off action. Stop on IP change, disconnect or expiry. Keep normal controls independent. [FW-04](#firmware-updates) reuses this listener.
  - **Verify** closed at boot, after manual closure and on Wi-Fi loss. Check a real browser with a trusted certificate, same-subnet access, a routed guest, DHCP renewal, stale sessions and password change. Measure full-cost login latency, watchdog behavior and display responsiveness with TLS and the radio active. Keep administration disabled without a matching network, credentials and certificate.

- [ ] **ADMIN-03** Extend the setup page to the physical puck (Board, needs ADMIN-02, ADMIN-03a, ADMIN-03b, ADMIN-03g, ADMIN-03h)
  - Before enabling live equipment, verify the local sharing indicator, stop action, disconnect handling and local confirmation boundaries on the board. Measure input latency and peak heap use on Wi-Fi before considering partial updates.
  - Reuse the display, button, scene and room editors from ADMIN-03a, ADMIN-03b, ADMIN-03g and ADMIN-03h. Confirm that form and JSON edits enforce the same live limit and that restoring a layout cannot enable volume control. Compare PAIR-06 with discovery on the configured Wi-Fi using the physical puck with the PC off. Check Home Assistant and each supported Denon, LG or Shield client. Keep manual entry available and show the address and any reported model before saving.
  - **Verify** both editors produce the same validated file. A mistaken suggestion is dismissible, no background network sweep runs, and the previous configuration survives a rejected edit.

- [ ] **DOCK-01** Compare a removable Qi receiver with USB-C (Board, needs BOARD-04)
  - Use the measured wired baseline. Check physical clearance, alignment, temperature, charging time, strain and continued access to the recovery port before choosing a dock.
  - **Verify** consistent charging and easy wired recovery. Keep the wired setup if the dock adds heat or unreliable contact.

## Sharing a module

The [six modularity tasks](done.md#module-reuse) are complete. See the [standalone test results](module-reuse.md#what-worked-outside-the-checkout). Before offering any one module to another project, export just the module's own files and dependency declarations to a scratch project. Install the declared packages there using the documented commands. Build or import the smallest example, run the offline tests and confirm that the public API contains no personal scene names, addresses or hidden global state. Include supported versions, error behavior, limitations and attribution. Confirm licensing before distribution. Keep this a per-module check when sharing is useful.

See the [design notes](design.md) for device research and wiring assumptions. The [IR guide](../modules/closet_ir/README.md) covers learning and restoring commands. Keep protocol details with the module that owns them.

## Simulator checks

**First setup.** Try [USB drive > Edit Wi-Fi > Fill sample > Save file > Eject drive](../desktop/firmware/README.md#usb-wi-fi-setup) in the signed simulator. Tap **Save Wi-Fi** on the dial. Restart, check the saved network and open `wifi_password_entry.json` again to see the blank template.

**Update trial.** Run `.\run.ps1 -Firmware -Ota` to [rehearse three update paths](../desktop/firmware/README.md#signed-firmware-updates). Try [LAN admin > Sign in > Lose HTTPS reply > Upload](../desktop/firmware/README.md#temporary-lan-administration) to recover a comparison. Try **USB drive > Copy to drive > Eject drive** and review both builds on the dial. Try **No touch controller on first boot** or **Power cut before confirmation**. Open [Boots](../desktop/firmware/README.md#boot-history) to check which app returns. For a damaged slot, install 1.1.0 normally and expand **Serial recovery rehearsal** on the Setup & updates menu. The trial uses signed emulator images and virtual flash.

**Offline play tests.** [Block standby with a stuck switch](../desktop/firmware/README.md#rehearse-a-blocked-shutdown) and recover from the dial. Try [linked TV standby](../desktop/firmware/README.md#try-hdmi-cec) when switching from Shield to Phone. Try [Late night and Cinema](../desktop/firmware/README.md#preview-one-wheel) with a paused Shield movie. Both presets share the same player and use different switch and compression settings. Open the [player keypad](../desktop/firmware/README.md#try-the-player-keypad), then switch to Blu-ray to check the shortcut dims. Try [Home IR buttons](../desktop/firmware/README.md#try-ir-buttons) with the Equipment log open. For receiver feedback, try **Slow signal** and **Input switch** in [the read-only board simulator](../desktop/firmware/README.md#read-only-denon). Once MPLAY appears, try [Cast playing and Cast paused](../desktop/firmware/README.md#follow-the-player) and watch the player data expire.
