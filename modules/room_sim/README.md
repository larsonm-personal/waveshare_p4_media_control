# Shared scene controller

The [scene host](../../rust/app/room/src/run.rs) accepts a target and observations from a caller. It asks the [Rust scene planner](../../rust/app/policy/src/scene.rs) for the next action. Live firmware, the Windows simulator, the console planner and the P4 room demo share these decisions.

## Run without a display

Firmware uses `puck_room::Host`. It receives observations and dispatch
receipts separately. [puck_sim::Run](../../rust/app/sim/src/lib.rs)
wraps the same host and [manual controls](../../rust/app/room/src/manual.rs)
with a local equipment loop.

The [equipment tests](../../rust/app/equipment/tests/equipment.rs) supply
readings and record the requested writes. From the repository root,
with the [Rust toolchain](../../rust/README.md) prepared, run

```powershell
cargo test --manifest-path rust/Cargo.toml --locked -p puck-equipment --test equipment
cargo test --manifest-path rust/Cargo.toml --locked -p puck-room --test sequence --test room
cargo run --manifest-path rust/Cargo.toml --locked -p puck-sim --example scene
```

Pass a monotonic millisecond clock to `select` and `tick`. Continue
reporting outstanding writes until a fresh observation arrives. A new
goal waits for the previous request. A changed source cancels a manual
receiver goal. Repeating the same level on the same source keeps the
existing retry budget.

## Compare goals without dispatch

Call `puck_room::preview(cfg, target, seen, receiver, now)` from [preview.rs](../../rust/app/room/src/preview.rs) for a read-only comparison. Each row carries a phase, property, expected and observed values, an optional match and a note. An empty match means unknown. A match on one input never identifies a whole preset. The [planner example](../../docs/json-controls.md#compare-two-shield-presets) uses the same snapshot for several targets.

Stamp `seen.input` with the start of the receiver poll that supplies the receiver reading. For a [codec rule](../../docs/json-controls.md#conditional-compression), call `seen.codec.record_text(codec, Some(started), now)` with the diagnostics poll start. Keep the same signal attached to the input that supplied it. The worker requires both readings and keeps the selected compression level in its private copy of the target. A delayed pre-dispatch sample cannot acknowledge an input, switch or audio change. After a write, continue polling even if the transport loses its reply. Only a new observation can confirm or justify another attempt.

## Add the dial

- [Room](../../rust/app/room/src/) owns the [button dispatcher](../../rust/app/room/src/buttons.rs), [audio rules](../../rust/app/room/src/audio.rs) and [shortcuts](../../rust/app/room/src/shortcuts.rs). Touch and keyboard input share the same typed goal. The simulator's [Home](../../rust/app/sim/src/home.rs) reads the controller status. [Page plans](../../rust/app/panel/src/pages/scenes.rs) draw the scene tiles.
- The [simulator](../../rust/app/sim/src/) adds the demo dial controls and [mock equipment](../../rust/app/sim/src/equipment.rs). It records Roku navigation without transmitting IR. Other hosts must set `run.host.roku_ir` when they have a working route.
- The native and ESP-IDF [live dial](../../rust/app/controller/src/live/dial.rs) builds use [one controller package](../../rust/app/controller/Cargo.toml). Both use [puck_room::Host](../../rust/app/room/src/run.rs). The demo passes an equipment adapter to `tick`. The [live scene controller](../../rust/app/controller/src/live/scenes.rs) calls `advance` with a fresh sample and `dispatched` on a write receipt. Only a subsequent observation can confirm the change.

In the demo, [Manual goals](../../rust/app/room/src/manual.rs) use an independent [Rust planner](../sequencer/README.md) for a single simulated outlet. A tap starts a fresh comparison. A scene selection cancels a pending manual request. The live room uses the same planner with its own state. The [P4 room adapter](../../rust/app/product/src/board/controller.rs) connects the controller to the paired clients. The [simulated HA peer](../../rust/app/product/src/trial/assistant.rs) supplies observations in isolated tests.

## Share the demo across displays

The Windows room simulator and the P4 rehearsal use [Dial](../../rust/app/sim/src/dial.rs) for scene selection, page navigation, mute, playback, knob turns and Settings. The [player keypad](../page_config/README.md#player-keypad) follows the confirmed input. Shield uses a current player report. The simulated Roku IR route works without a playback clock. A change of player or loss of the route closes the keypad. `Dial` handles local exits, highlights and the simulated navigation log. A turn on Scenes opens Home when the receiver can take a volume command. Settings consumes the turn, even at the end of the list. A restore prompt ignores turns until confirmation or cancellation. The host handles local menus, file storage and test controls. [The comparison test](../../rust/app/room/tests/sequence/feedback.rs) checks both input paths against the same clock and equipment log.

The [switch menu](../../rust/app/sim/src/switches.rs) reads the same resolved `Config` as the worker. It builds a list of uses only for the selected role, keeps the new-scene template separate and restores list offsets on Back. The host can supply read-only link status or an editable catalog.

The [outlet picker](../../rust/app/sim/src/switches.rs) takes labels, one optional catalog index per role and a save callback. Display numbers start at 1 and stay fixed as the list filters out occupied outlets. The callback gets the role, old index and proposed index. An empty index means unlinked. Returning false keeps the old choice and offers retry. The [Windows adapter](../../rust/tools/src/settings.rs) owns private entity IDs and file access. In a room with no private map, both hosts use the same five demo choices and keep edits in memory. Neither path needs an equipment client.

The [scene draft](../../rust/app/sim/src/switches/draft.rs) reuses a receiver-on source and seeds its switch groups once. The [editor](../../rust/app/sim/src/switches.rs) handles selection, review and discard. Only **Try draft** returns a scene request to `Dial`, which submits a copy through the existing simulator worker. A host can supply a save callback.

[Windows](../../rust/tools/src/settings.rs) and the [P4](../../rust/app/product/src/demo/room.rs) use [Draft::json](../../rust/app/sim/src/switches/draft.rs) for the same [scene object](../../docs/switch-subscenes.md#save-a-scene-object). The [settings reader](../../rust/app/config/src/wheel.rs) pre-encodes the fixed fields from each public source, including the editor's generated ID and label. The dial finishes the object with the selected group IDs in order. `Dial` shows Save only when a host supplies an export callback. A successful transfer means the monitor can offer the file for download.

[`Dial`](../../rust/app/sim/src/dial.rs) turns the compiled factory settings and simulated equipment into a `Face`. Pass a monotonic millisecond timestamp at construction and use that clock for `press(key, now)`, `turn(detents, now)` and `tick(now)`. Draw the face after a press or when `tick` or `turn` returns true. The controller needs no framebuffer or display driver.

Supply initial display choices in the installed configuration. To enable **Save display**, give [Dial::create](../../rust/app/sim/src/dial.rs) an `Options::display` callback. The [desktop writer](../../rust/tools/src/settings.rs) and [board writer](../../rust/app/storage/src/wheel.rs) own their storage. A failed write leaves the choices available to retry. A confirmed reset clears the saved choices before restoring compiled defaults.

The [hardware demo](../../rust/app/product/src/demo/room.rs) uses the panel, touch, direction pins and LVGL timer. The [board simulator](../../desktop/firmware/README.md) runs P4 firmware. Both hosts consume the same [compiled defaults](../../rust/app/config/src/files.rs) and can run without any live equipment.

## Test room failures

The [room console](../../rust/app/product/src/demo/room.rs) lets either P4 simulator change the mock equipment before the next poll. It accepts link loss, handheld changes, one lost level reply and a fault on one switch. These events neither wake the display nor synthesize a dial tap. Windows uses the same `Equipment` and `Run` methods.

The [board monitor](../../desktop/firmware/README.md#rehearse-a-blocked-shutdown) runs the fault on the current room using normal timeouts. A failed shutdown offers **Retry off** when the center is configured for All off. The tap calls `Run::retry` with the previous goal and a new attempt budget. Restoring feedback alone does not resume the worker. The RAM display's **Test retries** still uses a separate copy and a fast clock.

The [HDMI-CEC trial](../../desktop/firmware/README.md#try-hdmi-cec) changes two things together. `Equipment` applies the chosen TV effect when it acknowledges a TV power request. `Run` guards both TV power directions whenever either can affect the receiver. The console changes this policy only when the room is connected, the last scene is ready and the adapter has no outstanding write. Changing modes keeps the current preset, observations and player clocks. A lost connection can clear the goal before the last write lands.

## Follow the room

Start with `run.tick(&mut devices, now)`. Until a user calls `select`, the worker observes the room with no goal or retries. The [input map](../../rust/app/room/src/observed.rs) resolves Denon names and codes from the configured scenes. A shared input can identify one player if every matching entry agrees. It never identifies a preset. A handheld input change releases a completed selection.

[Home](../../rust/app/sim/src/home.rs) sets `Face::preset` when a chosen scene finishes with fresh playback. This includes trials without a tile. The [player page](../../rust/app/panel/src/pages/home.rs) shows the label only when it differs from the player name. Equipment notices take priority. The label identifies the last completed choice for that route. The worker does not enforce settings continuously.

The simulated players keep separate playback clocks and chapters until receiver standby. Changing a preset on the same player keeps its position. When switching inputs, a paused player stays paused and a running sample advances with the room clock. Home still waits for a fresh report before showing the returning player.

An optional `SwitchPort` supplies outlet observations and handles outlet actions independently of the remaining equipment. `start_scene()` invalidates old observations. `sample()` supplies current readings and any pending write. `poll()` follows the worker's decision and returns a channel name only for a dispatched write. The [HA emulator trial](../../rust/app/product/src/trial/assistant.rs) uses this interface. The simulator module has no HTTP dependency.

[Player::read](../../rust/app/sim/src/equipment/player.rs) updates a `PlayerReport` with the player, poll start time, playback clock and optional audio, video and title strings. Keep these fields together so a late poll cannot put one source's title on another source's timeline. Return an empty report if unavailable. Home requires a fresh report from the routed player, sampled since the current input and receiver power became known. The receiver can still support volume while the player is unavailable. The demo opens Scenes from `Dial::tick` when the TV, receiver and protected switches all confirm off.

Call `set_connected(false, now)` on link loss, then `set_connected(true, now)` before resuming polls. The worker drops the old goal, rejects replies from the previous connection and observes any write the adapter already accepted. The [host comparison](../../rust/app/room/tests/sequence/feedback.rs) checks the same disconnect, handheld change and recovery in both builds.

## Drive a scene

The [runnable example](../../rust/app/sim/examples/scene.rs) uses the
factory wheel and in-memory equipment. It shuts down, selects Shield,
then shuts down again. Its log shows the protected outlets turning off,
the lead time before standby and the corresponding power-on delay.
No device addresses, account, GUI or firmware build are needed.

~~~powershell
cargo run --manifest-path rust/Cargo.toml --locked -p puck-sim --example scene
~~~
Keep one `puck_sim::Run` and one `Equipment` for the session. Call
`run.select(target, now)` with a borrowed `puck_config::SceneTarget`.
Supply monotonic milliseconds to `run.tick(&mut devices, now)` even
between user commands. Inspect `run.host.status()` for the immediate
decision and `run.host.progress()` for the whole goal. After a delayed
callback supply the current time once. Playback catches up without
replaying missed ticks.

Each tick reads the equipment once and issues at most one command. Call `select` again to replace the goal. Any write the adapter already accepted finishes first. The worker checks the new goal against fresh readings and drops the old retry schedule. When `run.host.pending()` becomes false, further ticks can refresh readings without restarting control. Call `run.retry(now)` after a failure to start another attempt budget.

[Home::show](../../rust/app/sim/src/home.rs) fills the dial's source, title, formats, progress, warnings and scene tiles from the current readings. `Home::readings` supplies the monitor summary. `switch_reading(run, slot, now)` uses the same observations and freshness checks as the worker. The [board monitor](../../desktop/firmware/README.md#change-the-simulated-room) can refresh the public values even when the dial needs no redraw.

[IrPreview](../../rust/app/room/src/buttons.rs) handles Home button notices and output in both hosts. It uses only labels and public catalog references. The desktop can show private frame details beside the dial.

To rehearse a stuck outlet, call `devices.set_fault(Fault::Stuck, slot)` and select Off. The isolated [switch_trial](../../rust/app/sim/src/lib.rs) takes an equipment copy and advances the clock while logging the result. Refresh the original with `run.tick(&mut devices, now)` afterwards.

## Home volume and mute

[Volume](../../rust/app/sim/src/volume.rs) passes the main-zone observation to the [demo controller](../../rust/app/sim/src/rehearsal.rs), which uses the [shared volume dial](../../rust/libs/confirmed-volume/README.md). End the input session on loss of the zone and wait for a fresh level before adjusting it. The [simulator](../../rust/app/sim/src/dial.rs) submits any command returned by `update`. Keep ticking while either controller is pending. Call `show` after scene notices so a target never hides a warning.

The [read-only Denon dial](../../rust/desktop/src/device/denon.rs) takes complete readings and has no command path. It shares the display key handler, idle policy and LVGL pages. It needs neither a mock player nor a scene worker.

The mock starts at -32 dB clamped to the configured limits. It changes its physical level on dispatch and normally reports it 125 ms later. A handheld change in the dark supersedes the cached level. The first turn wakes the dial and waits for a fresh reading before choosing an absolute target. A changed input, standby or disconnect clears local intentions. The dial owns the batching, bounds and timeout rules. The scene worker keeps its independent switch and power retry policy.

## Route messages

[puck_room::Log](../../rust/app/room/src/lib.rs) records elapsed
time and public text. Use `drain` to deliver the queued lines to a host.
Call `Host::dispatched` when a write is sent. The [Windows test](../../rust/checks/src/bin/scene_shutdown.rs)
uses the HTTP dispatch callbacks so a lost response still leaves one
entry and a failed model check leaves none.

Commands start with the elapsed time and mode. Each send includes its destination and the channel used. Repeated polling of the same waiting state produces no extra entries. A read retry can consume a policy interval without dispatching a write. Automatic retries exclude the initial attempt in their numbering. With three attempts, the first retry is `Read retry 1/2` or `Write retry 1/2`. A frozen sample can expire during a write attempt. The wait is reported once and the next retry keeps the same budget. Log messages use public switch and sub-scene labels.
