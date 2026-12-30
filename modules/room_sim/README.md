# Shared scene controller

The [scene host](../../rust/app/product/src/room/run.rs) accepts a target and observations from a caller. It asks the [Rust scene planner](../../rust/app/policy/src/scene.rs) for the next action. Live firmware, the Windows simulator, the console planner and the P4 room demo share these decisions.

## Run without a display

Firmware uses `room::Host`. It receives observations and dispatch
receipts separately. [sim::Run](../../rust/app/product/src/sim/mod.rs)
wraps the same host and [manual controls](../../rust/app/product/src/room/manual.rs)
with a local equipment loop.

The [equipment tests](../../rust/app/product/tests/equipment.rs) supply
readings and record the requested writes. From the repository root,
with the [Rust toolchain](../../rust/README.md) prepared, run

```powershell
cargo test --manifest-path rust/Cargo.toml --offline -p puck-product --features fixtures --test equipment --test sequence --test room
```

Pass a monotonic millisecond clock to `select` and `tick`. Continue
reporting outstanding writes until a fresh observation arrives. A new
goal waits for the previous request. A changed source cancels a manual
receiver goal. Repeating the same level on the same source keeps the
existing retry budget.

## Compare goals without dispatch

Call `room::preview(cfg, target, seen, receiver, now)` from [preview.rs](../../rust/app/product/src/room/preview.rs) for a read-only comparison. Each row carries a phase, property, expected and observed values, an optional match and a note. An empty match means unknown. A match on one input never identifies a whole preset. The [planner example](../../docs/json-controls.md#compare-two-shield-presets) uses the same snapshot for several targets.

Stamp `seen.input` with the start of the receiver poll that supplies the receiver reading. For a [codec rule](../../docs/json-controls.md#conditional-compression), call `seen.codec.record(signal.codec, started, now)` with the diagnostics poll start. Keep the same signal attached to the input that supplied it. The worker requires both readings and keeps the selected compression level in its private copy of the target. A delayed pre-dispatch sample cannot acknowledge an input, switch or audio change. After a write, continue polling even if the transport loses its reply. Only a new observation can confirm or justify another attempt.

## Add the dial

- The [room module](../../rust/app/product/src/room/) includes the [button dispatcher](../../rust/app/product/src/room/buttons.rs), [compression picker](../../rust/app/product/src/room/audio.rs) and shortcut menu, plus Home and the scene and switch editors. Touch and keyboard input share the same typed goal. [Home](../../rust/app/product/src/sim/home.rs) reads the controller's status and [draws scene tiles](../../rust/app/policy/src/pages/scenes.rs).
- The [simulator](../../rust/app/product/src/sim/) adds the demo dial controls and [mock equipment](../../rust/app/product/src/sim/equipment.rs). It records Roku navigation without transmitting IR. Other hosts must set `run.host.roku_ir` when they have a working route.
- The native and ESP-IDF [live dial](../../rust/app/product/src/live/dial.rs) builds share [one source list](../../rust/app/product/Cargo.toml). Both use [room::Host](../../rust/app/product/src/room/run.rs). The demo passes an equipment adapter to `tick`. The [live scene controller](../../rust/app/product/src/live/scenes.rs) calls `advance` with a fresh sample and `dispatched` on a write receipt. Only a subsequent observation can confirm the change.

In the demo, [Manual goals](../../rust/app/product/src/room/manual.rs) use an independent [Rust planner](../sequencer/README.md) for a single simulated outlet. A tap starts a fresh comparison. A scene selection cancels a pending manual request. The live room uses the same planner with its own state. The [P4 room adapter](../../rust/app/product/src/board/controller.rs) connects the controller to the paired clients. The [simulated HA peer](../../rust/app/product/src/trial/assistant.rs) supplies observations in isolated tests.

## Share the demo across displays

The native Windows room and the P4 use [Dial](../../rust/app/product/src/sim/dial.rs) for scene selection, page navigation, mute, playback, knob turns and Settings. The [player keypad](../page_config/README.md#player-keypad) follows the confirmed input. Shield uses a current player report. The simulated Roku IR route works without a playback clock. A change of player or loss of the route closes the keypad. `Dial` handles local exits, highlights and the simulated navigation log. A turn on Scenes opens Home when the receiver can take a volume command. Settings consumes the turn, even at the end of the list. A restore prompt ignores turns until confirmation or cancellation. The host handles local menus, file storage and test controls. [The comparison test](../../rust/app/product/tests/sequence/feedback.rs) checks both input paths against the same clock and equipment log.

The [switch menu](../../rust/app/product/src/sim/switches.rs) reads the same resolved `Config` as the worker. It builds a list of uses only for the selected role, keeps the new-scene template separate and restores list offsets on Back. The host can supply read-only link status or an editable catalog.

The [outlet picker](../../rust/app/product/src/sim/switches.rs) takes labels, one optional catalog index per role and a save callback. Display numbers start at 1 and stay fixed as the list filters out occupied outlets. The callback gets the role, old index and proposed index. An empty index means unlinked. Returning false keeps the old choice and offers retry. The [Windows adapter](../../rust/app/product/src/config/roles.rs) owns private entity IDs and file access. In a room with no private map, both hosts use the same five demo choices and keep edits in memory. Neither path needs an equipment client.

The [scene draft](../../rust/app/product/src/sim/switches.rs) reuses a receiver-on source and seeds its switch groups once. The [editor](../../rust/app/product/src/sim/switches.rs) handles selection, review and discard. Only **Try draft** returns a scene request to `Dial`, which submits a copy through the existing simulator worker. A host can supply a save callback.

[Windows](../../rust/app/product/src/desktop/settings.rs) and the [P4](../../rust/app/product/src/demo/room.rs) use `Draft::json` for the same [scene object](../../docs/switch-subscenes.md#save-a-scene-object). The [settings reader](../../rust/app/product/src/config/wheel.rs) pre-encodes the fixed fields from each public source, including the editor's generated ID and label. The dial finishes the object with the selected group IDs in order. `Dial` shows Save only when a host supplies an export callback. A successful transfer means the monitor can offer the file for download.

[`Dial`](../../rust/app/product/src/sim/dial.rs) turns the compiled factory settings and simulated equipment into a `Face`. Pass a monotonic millisecond timestamp at construction and use that clock for `press(key, now)`, `turn(detents, now)` and `tick(now)`. Draw the face after a press or when `tick` or `turn` returns true. The controller needs no framebuffer or display driver.

An optional [DisplayStore](../../rust/app/product/src/device/wheel.rs) supplies the saved display choices when `Dial` starts. Keep the store alive for the lifetime of the dial. Passing no store hides **Save display**. `Dial` handles the save result, retries on the next tap and logs the outcome for both the native file writer and the [board store](../../rust/app/product/src/device/wheel.rs). A confirmed reset must clear the saved choices before the dial returns to its compiled defaults.

The [hardware host](../../rust/app/product/src/lib.rs) uses the vendor panel, touch, direction pins and LVGL timer. The [board simulator](../../desktop/firmware/README.md) runs that binary. The [RAM display fixture](../../rust/app/product/src/display/exercise.rs) supplies test commands, fault injection and a controllable clock. Both ESP-IDF builds use [the same component](../../rust/app/product/Cargo.toml) and native `puck_config` compiler.

## Test room failures

The [room console](../../rust/app/product/src/demo/room.rs) lets either P4 simulator change the mock equipment before the next poll. It accepts link loss, handheld changes, one lost level reply and a fault on one switch. These events neither wake the display nor synthesize a dial tap. Windows uses the same `Equipment` and `Run` methods.

The [board monitor](../../desktop/firmware/README.md#rehearse-a-blocked-shutdown) runs the fault on the current room using normal timeouts. A failed shutdown offers **Retry off** when the center is configured for All off. The tap calls `Run::retry` with the previous goal and a new attempt budget. Restoring feedback alone does not resume the worker. The RAM display's **Test retries** still uses a separate copy and a fast clock.

The [HDMI-CEC trial](../../desktop/firmware/README.md#try-hdmi-cec) changes two things together. `Equipment` applies the chosen TV effect when it acknowledges a TV power request. `Run` guards both TV power directions whenever either can affect the receiver. The console changes this policy only when the room is connected, the last scene is ready and the adapter has no outstanding write. Changing modes keeps the current preset, observations and player clocks. A lost connection can clear the goal before the last write lands.

## Follow the room

Start with `run.tick(devices, now)`. Until a user calls `select`, the worker observes the room with no goal or retries. The [input map](../../rust/app/product/src/room/observed.rs) resolves Denon names and codes from the configured scenes. A shared input can identify one player if every matching entry agrees. It never identifies a preset. A handheld input change releases a completed selection.

[Home](../../rust/app/product/src/sim/home.rs) sets `Face::preset` when a chosen scene finishes with fresh playback. This includes trials without a tile. The [player page](../../rust/app/policy/src/pages/home.rs) shows the label only when it differs from the player name. Equipment notices take priority. The label identifies the last completed choice for that route. The worker does not enforce settings continuously.

The simulated players keep separate playback clocks and chapters until receiver standby. Changing a preset on the same player keeps its position. When switching inputs, a paused player stays paused and a running sample advances with the room clock. Home still waits for a fresh report before showing the returning player.

An optional `SwitchPort` supplies outlet observations and handles outlet actions independently of the remaining equipment. `start_scene()` invalidates old observations. `sample()` supplies current readings and any pending write. `poll()` follows the worker's decision and returns a channel name only for a dispatched write. The [HA emulator trial](../../rust/app/product/src/trial/assistant.rs) uses this interface. The simulator module has no HTTP dependency.

The adapter's `Player::read` returns a `PlayerReport` with the player, poll start time, playback clock and optional audio, video and title strings. Keep these fields together so a late poll cannot put one source's title on another source's timeline. Return an empty report if unavailable. Home requires a fresh report from the routed player, sampled since the current input and receiver power became known. The receiver can still support volume while the player is unavailable. The demo opens Scenes from `Dial::tick` when the TV, receiver and protected switches all confirm off.

Call `set_connected(false, now)` on link loss, then `set_connected(true, now)` before resuming polls. The worker drops the old goal, rejects replies from the previous connection and observes any write the adapter already accepted. The [host comparison](../../rust/app/product/tests/sequence/feedback.rs) checks the same disconnect, handheld change and recovery in both builds.

## Drive a scene

Keep one controller and one set of devices for the session. Supply a `sim::SceneTarget`, a `sim::SceneSet` with its policy and switch list and monotonic milliseconds. Windows and the P4 call `Dial::tick` even between commands. It reads the room, updates the idle timer and refreshes the volume in that order. The P4 samples `esp_timer_get_time()` on input and on a 125 ms LVGL timer. After a delayed callback, supply the current time once. Playback catches up without replaying missed ticks.

```cpp
sim::Run run(room, puck::OutputLog::serial("SIM"));
sim::Equipment devices(room, sim::TvLink::independent);
run.select(target, now);

// Once per tick, then return to the input loop.
run.tick(devices, now);
const auto& step = run.status();
```

Each tick reads the equipment once and issues at most one command. Call `select` again to replace the goal. Any write the adapter already accepted finishes first. The worker checks the new goal against fresh readings and drops the old retry schedule. When `pending()` becomes false, further ticks can refresh readings without restarting control. Call `retry(now)` after a failure to start another attempt budget.

Use `controls(now)` to gate input. Both hosts call [showHome](../../rust/app/product/src/sim/home.rs) with the current receiver reading. It fills the dial's source, title, formats, progress, warnings and scene tiles. Its `HomeStatus` carries the Denon input, TV power, player and audio summary for Windows and the P4 monitor. `switchReading(run, slot, now)` uses the same observations and freshness checks as the scene worker. The [board monitor](../../desktop/firmware/README.md#change-the-simulated-room) gets the public values from `roomReadings` after a poll, even if the dial needs no redraw.

[IrPreview](../../rust/app/product/src/sim/home.rs) handles Home button notices and output in both hosts. It uses only labels and public catalog references. The desktop can show private frame details beside the dial.

To rehearse a fault, set `devices.setPlugTest(sim::Equipment::PlugTest::stuck, slot)` and select Off. To test in isolation, call `sim::runSwitchTrial(room, devices, slot, mode, now, run.output)` when idle. It advances the clock on a copy of the equipment. Refresh the original with `run.tick(devices, now)` afterwards.

## Home volume and mute

[HomeVolume](../../rust/app/product/src/sim/volume.rs) passes the main-zone observation to the [demo controller](../../rust/app/policy/src/rehearsal.rs), which uses the [shared volume dial](../../rust/libs/confirmed-volume/README.md). End the input session on loss of the zone and wait for a fresh level before adjusting it. The [simulator](../../rust/app/product/src/sim/dial.rs) submits any command returned by `update`. Keep ticking while either controller is pending. Call `show` after scene notices so a target never hides a warning.

The [read-only Denon dial](../../rust/desktop/src/device/denon.rs) takes complete readings and has no command path. It shares the display key handler, idle policy and LVGL pages. It needs neither a mock player nor a scene worker.

The mock starts at -32 dB clamped to the configured limits. It changes its physical level on dispatch and normally reports it 125 ms later. A handheld change in the dark supersedes the cached level. The first turn wakes the dial and waits for a fresh reading before choosing an absolute target. A changed input, standby or disconnect clears local intentions. The dial owns the batching, bounds and timeout rules. The scene worker keeps its independent switch and power retry policy.

## Route messages

[room::Log](../../rust/app/product/src/room/mod.rs) records elapsed
time and public text. Use `drain` to deliver the queued lines to a host.
Call `dispatched` when a write is sent. The [Windows test](../../rust/checks/src/bin/scene_shutdown.rs)
uses the HTTP dispatch callbacks so a lost response still leaves one
entry and a failed model check leaves none.

Commands start with the elapsed time and mode. Each send includes its destination and the channel used. Repeated polling of the same waiting state produces no extra entries. A read retry can consume a policy interval without dispatching a write. Automatic retries exclude the initial attempt in their numbering. With three attempts, the first retry is `Read retry 1/2` or `Write retry 1/2`. A frozen sample can expire during a write attempt. The wait is reported once and the next retry keeps the same budget. Log messages use public switch and sub-scene labels.
