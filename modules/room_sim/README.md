# Shared scene controller

The [scene host](scenes/scene_run.h) accepts a target and observations from a caller. Its [typed adapter](scenes/scene_planner.cpp) asks the [Rust scene planner](../../rust/app/policy/src/scene.rs) for the next action. Live firmware, the Windows simulator, the console planner and the P4 room demo share these decisions.

## Run without a display

Firmware instantiates `SceneHost` with the live planner. It receives
observations and dispatch receipts separately. The simulator subclass
`SceneRun` adds the local equipment loop for demos and independent clients.

Link `room_workers` to use `sim::SceneRun` and [EquipmentActions](home/equipment_actions.h). The [small consumer](../../tests/module_reuse/room_workers.cpp) supplies receiver and switch readings and records the requested writes. From the repository root, run the following commands with CMake, a C++17 compiler, Python 3.11 or newer and the [pinned Rust toolchain](../../rust/README.md). The headless consumer uses a private document session with a synthetic clock. A dry decision can reach only the caller's equipment adapter.

```powershell
cmake -S . -B build/core-only -DPUCK_CORE_ONLY=ON
cmake --build build/core-only --config Release --target room_worker_tests
ctest --test-dir build/core-only -C Release -R "^room_workers$" --output-on-failure
```

This target uses the Rust controller, the Denon command library, the standalone C++ sequencer for simulated accessory buttons and the [media types](../../src/media.h) with their output log. It needs no display, JSON, network client or simulated equipment. Pass the caller's clock to `select` and `tick`. Keep reporting a write through `inFlight()` until the adapter has a fresh observation. A replacement goal waits for the earlier request before acting.

For a single receiver setting, use `run.goals.receiver` or construct `sim::EquipmentActions` with the same timeout and attempt policy. `request` takes a typed compression level and the current receiver reading. When using `SceneRun`, `tick` handles the comparison. A separate transport can instead call `poll` directly, report delivery through `sent` and supply a fresh reading before a retry. A changed source cancels the goal. A repeated request for the same level on the same source keeps the existing retry budget.

## Compare goals without dispatch

Call `previewScene(room, target, seen, receiver, now)` from [scene_preview.h](scenes/scene_preview.h) for a read-only comparison. Each row carries a phase, property, expected and observed values, an optional match and a note. An empty match means unknown. A match on one input never identifies a whole preset. The [planner example](../../docs/json-controls.md#compare-two-shield-presets) uses the same snapshot for several targets.

Stamp `seen.input` with the start of the receiver poll that supplies `receiver()`. For a [codec rule](../../docs/json-controls.md#conditional-compression), call `seen.codec.record(signal.codec, started, now)` with the diagnostics poll start. Keep the same signal attached to the input that supplied it. The worker requires both readings and keeps the selected compression level in its private copy of the target. A delayed pre-dispatch sample cannot acknowledge an input, switch or audio change. After a write, continue polling even if the transport loses its reply. Only a new observation can confirm or justify another attempt.

## Add the dial

- `room_panel` adds the [button dispatcher](home/buttons.cpp), [compression picker](home/compression_picker.cpp) and shortcut menu, plus Home and the scene and switch editors. Touch and keyboard input share the same typed goal. [Home](home/home_view.cpp) reads the controller's status and [draws scene tiles](scenes/scene_tiles.h).
- `room_sim` adds only the demo dial controls and [mock equipment](mock_equipment.h). It records Roku navigation without transmitting IR. Other hosts must set `run.rokuIrReady` when they have a working route.
- The native and ESP-IDF [live dial](../live_room/dial.cpp) builds share [one source list](../live_room/sources.cmake). Both use [SceneHost](scenes/scene_run.h). The demo passes an equipment adapter to `tick`. The [live scene controller](../live_room/scene_control.cpp) calls `poll` with a fresh sample and `dispatched` on a write receipt. Only a subsequent observation can confirm the change.

In the demo, [AccessoryButtons](home/accessory_buttons.cpp) uses the [standalone C++ sequencer](../sequencer/README.md) for a single simulated outlet. A tap starts a fresh comparison. A scene selection cancels a pending manual request. Live builds omit that sequencer. The [P4 room adapter](../../hardware/main/room/room.cpp) connects the controller to the paired clients. The [simulated HA peer](../../tests/board/equipment/ha_room.cpp) supplies observations in isolated tests.

## Share the demo across displays

The native Windows room and the P4 use [DialActions](dial_actions.h) for scene selection, page navigation, mute, playback, knob turns and Settings. The [player keypad](../page_config/README.md#player-keypad) follows the confirmed input. Shield uses a current player report. The simulated Roku IR route works without a playback clock. A change of player or loss of the route closes the keypad. `DialActions` handles local exits, highlights and the simulated navigation log. A turn on Scenes opens Home when the receiver can take a volume command. Settings consumes the turn, even at the end of the list. A restore prompt ignores turns until confirmation or cancellation. The host handles local menus, file storage and test controls. [The comparison test](../../tests/desktop/scene_hosts.cpp) checks both input paths against the same clock and equipment log.

The [switch menu](switches/switch_menu.h) reads the same resolved `SceneSet` as the worker. It builds a list of uses only for the selected role, keeps the new-scene template separate and restores list offsets on Back. The host can supply read-only link status or an editable catalog.

The [outlet picker](switches/outlet_picker.h) takes labels, one optional catalog index per role and a save callback. Display numbers start at 1 and stay fixed as the list filters out occupied outlets. The callback gets the role, old index and proposed index. An empty index means unlinked. Returning false keeps the old choice and offers retry. The [Windows adapter](../../desktop/config/switch_settings.cpp) owns private entity IDs and file access. In a room with no private map, both hosts use the same five demo choices and keep edits in memory. Neither path needs an equipment client.

The [scene draft](scenes/scene_draft.h) reuses a receiver-on source and seeds its switch groups once. The [editor](scenes/scene_editor.cpp) handles selection, review and discard. Only **Try draft** returns a scene request to `DialActions`, which submits a copy through the existing simulator worker. A host can supply a save callback.

[Windows](../../desktop/config/config_store.cpp) and the [P4](../../hardware/main/board_room.h) use `SceneDraft::json` for the same [scene object](../../docs/switch-subscenes.md#save-a-scene-object). The [settings reader](../room_config/scene_config.cpp) pre-encodes the fixed fields from each public source, including the editor's generated ID and label. The [compiler](../../desktop/config/dial_defaults.cpp) keeps these strings in flash. The dial finishes the object with the selected group IDs in order. `DemoDial` shows Save only when a host supplies a `DraftOutput` function. A successful transfer means the monitor can offer the file for download.

[`DemoDial`](demo_dial.h) turns the compiled factory settings and simulated equipment into a `puck::Face`. Pass a monotonic millisecond timestamp at construction and use that clock for `press(key, now)`, `turn(detents, now)` and `tick(now)`. Draw the face after a press or when `tick` or `turn` returns true. The controller needs no framebuffer or display driver.

An optional [DisplayStore](../../src/display_store.h) supplies the saved display choices when `DemoDial` starts. Keep the store alive for the lifetime of the dial. Passing no store hides **Save display**. `DialActions` handles the save result, retries on the next tap and logs the outcome for both the native file writer and the [board store](../../hardware/main/storage/display_nvs.cpp). A confirmed reset must clear the saved choices before the dial returns to its compiled defaults.

The [hardware host](../../hardware/main/main.cpp) uses the vendor panel, touch, direction pins and LVGL timer. The [board simulator](../../desktop/firmware/README.md) runs that binary. The [RAM display fixture](../../src/tests/dial_fixture.cpp) supplies test commands, fault injection and a controllable clock. Both ESP-IDF builds use [the same component](CMakeLists.txt) and native `puck_config` compiler.

## Test room failures

The [room console](room_console.h) lets either P4 simulator change the mock equipment before the next poll. It accepts link loss, handheld changes, one lost level reply and a fault on one switch. These events neither wake the display nor synthesize a dial tap. Windows uses the same `MockEquipment` and `SceneRun` methods.

The [board monitor](../../desktop/firmware/README.md#rehearse-a-blocked-shutdown) runs the fault on the current room using normal timeouts. A failed shutdown offers **Retry off** when the center is configured for All off. The tap calls `SceneRun::retry` with the previous goal and a new attempt budget. Restoring feedback alone does not resume the worker. The RAM display's **Test retries** still uses a separate copy and a fast clock.

The [HDMI-CEC trial](../../desktop/firmware/README.md#try-hdmi-cec) changes two things together. `MockEquipment` applies the chosen TV effect when it acknowledges a TV power request. `SceneRun` guards both TV power directions whenever either can affect the receiver. The console changes this policy only when the room is connected, the last scene is ready and the adapter has no outstanding write. Changing modes keeps the current preset, observations and player clocks. A lost connection can clear the goal before the last write lands.

## Follow the room

Start with `run.tick(devices, now)`. Until a user calls `select`, the worker observes the room with no goal or retries. The [input map](home/home_source.h) resolves Denon names and codes from the configured scenes. A shared input can identify one player if every matching entry agrees. It never identifies a preset. A handheld input change releases a completed selection.

[Home](home/home_view.cpp) sets `Face::preset` when a chosen scene finishes with fresh playback. This includes trials without a tile. The [player page](../../rust/app/policy/src/pages/home.rs) shows the label only when it differs from the player name. Equipment notices take priority. The label identifies the last completed choice for that route. The worker does not enforce settings continuously.

The simulated players keep separate playback clocks and chapters until receiver standby. Changing a preset on the same player keeps its position. When switching inputs, a paused player stays paused and a running sample advances with the room clock. Home still waits for a fresh report before showing the returning player.

An optional `SwitchPort` supplies outlet observations and handles outlet actions independently of the remaining equipment. `startScene()` invalidates old observations. `sample()` supplies current readings and any pending write. `poll()` follows the worker's decision and returns a channel name only for a dispatched write. The [HA emulator trial](../../tests/board/equipment/ha_room.cpp) uses this interface. The simulator module has no HTTP dependency.

The adapter's `readPlayer(source, now)` returns a `PlayerReport` with the player, poll start time, playback clock and optional audio, video and title strings. Keep these fields together so a late poll cannot put one source's title on another source's timeline. Return `{}` if unavailable. Home requires a fresh report from the routed player, sampled since the current input and receiver power became known. The receiver can still support volume while the player is unavailable. The demo opens Scenes from `DialActions::tick` when the TV, receiver and protected switches all confirm off.

Call `setConnected(false, now)` on link loss, then `setConnected(true, now)` before resuming polls. The worker drops the old goal, rejects replies from the previous connection and observes any write the adapter already accepted. The [host comparison](../../tests/desktop/scene_hosts.cpp) checks the same disconnect, handheld change and recovery in both builds.

## Drive a scene

Keep one controller and one set of devices for the session. Supply a `sim::SceneTarget`, a `sim::SceneSet` with its policy and switch list and monotonic milliseconds. Windows and the P4 call `DialActions::tick` even between commands. It reads the room, updates the idle timer and refreshes the volume in that order. The P4 samples `esp_timer_get_time()` on input and on a 125 ms LVGL timer. After a delayed callback, supply the current time once. Playback catches up without replaying missed ticks.

```cpp
sim::SceneRun run(room, puck::OutputLog::serial("SIM"));
sim::MockEquipment devices(room, sim::TvLink::independent);
run.select(target, now);

// Once per tick, then return to the input loop.
run.tick(devices, now);
const auto& step = run.status();
```

Each tick reads the equipment once and issues at most one command. Call `select` again to replace the goal. Any write the adapter already accepted finishes first. The worker checks the new goal against fresh readings and drops the old retry schedule. When `pending()` becomes false, further ticks can refresh readings without restarting control. Call `retry(now)` after a failure to start another attempt budget.

Use `controls(now)` to gate input. Both hosts call [showHome](home/home_view.cpp) with the current receiver reading. It fills the dial's source, title, formats, progress, warnings and scene tiles. Its `HomeStatus` carries the Denon input, TV power, player and audio summary for Windows and the P4 monitor. `switchReading(run, slot, now)` uses the same observations and freshness checks as the scene worker. The [board monitor](../../desktop/firmware/README.md#change-the-simulated-room) gets the public values from `roomReadings` after a poll, even if the dial needs no redraw.

[IrPreview](home/ir_preview.h) handles Home button notices and output in both hosts. It uses only labels and public catalog references. The desktop can show private frame details beside the dial.

To rehearse a fault, set `devices.setPlugTest(sim::MockEquipment::PlugTest::stuck, slot)` and select Off. To test in isolation, call `sim::runSwitchTrial(room, devices, slot, mode, now, run.output)` when idle. It advances the clock on a copy of the equipment. Refresh the original with `run.tick(devices, now)` afterwards.

## Home volume and mute

[HomeVolume](home/home_volume.h) passes the main-zone observation to the [demo controller](../../rust/app/policy/src/rehearsal.rs), which uses the [shared volume dial](../../rust/libs/confirmed-volume/README.md). Pass a null zone to end the input session. Use `levelAvailable = false` while waiting for the current level. The [simulator](dial_actions.cpp) submits any command returned by `update`. Keep ticking while either controller is pending. Call `show` after scene notices so a target never hides a warning.

The [read-only Denon dial](../../adapters/denon/denon_dial.h) takes complete readings and has no command path. It shares the display key handler, idle policy and LVGL pages. It needs neither a mock player nor a scene worker.

The mock starts at -32 dB clamped to the configured limits. It changes its physical level on dispatch and normally reports it 125 ms later. A handheld change in the dark supersedes the cached level. The first turn wakes the dial and waits for a fresh reading before choosing an absolute target. A changed input, standby or disconnect clears local intentions. The dial owns the batching, bounds and timeout rules. The scene worker keeps its independent switch and power retry policy.

## Route messages

[OutputLog](../../src/output_log.h) accepts a callback receiving one line at a time. Use `puck::OutputLog::serial("SIM")` for the firmware console. It adds the `OUTPUT ` marker and newline. Windows supplies a callback for a read-only text box. A default-constructed logger stays silent. Callbacks run synchronously on the caller's thread.

An equipment adapter implements `submit(step, setting, now, sent)`. The optional Denon setting is present only for an audio command. Call `sent(channel)` once during submission when the command goes out. Never retain the callback. The mock calls it on accepting the command. The [Windows test](../../tests/desktop/integration/scene_shutdown.cpp) uses the HTTP clients' dispatch callbacks, so a lost response still produces one entry and a failed model check produces none.

Commands start with the elapsed time and mode. Each send includes its destination and the channel used. Repeated polling of the same waiting state produces no extra entries. A read retry can consume a policy interval without dispatching a write. Automatic retries exclude the initial attempt in their numbering. With three attempts, the first retry is `Read retry 1/2` or `Write retry 1/2`. A frozen sample can expire during a write attempt. The wait is reported once and the next retry keeps the same budget. Log messages use public switch and sub-scene labels.

The simulator uses the Rust controller, Denon controls, the C++ sequencer for accessory buttons, the shared `puck_core` types and logger, and C++17. Maintain the shared source list in [CMakeLists.txt](CMakeLists.txt). The native settings compiler links only the `scene_draft` target from this module. The LVGL dial itself has no dependency on the room simulator.
