# Rust application migration reference

> Historical checkpoint. For current source paths, diagrams and verification,
> see [the application port](rust-cutover.md). Paths shown as code refer to this checkpoint.

Read [the implemented architecture](rust-ownership.md) for the current diagrams, ownership, ABI sizes and caller review. The [migration record](rust-results.md) reports what was built and measured. This study preserves the original options, estimates and proposed delivery order for comparison. Use the [quick benchmark](benchmarks.md) to test subsequent changes.

[Delivery order](backlog.md#delivery-order) | [First delivery](#first-delivery) | [Pilot interface](#pilot-interface) | [Runtime owners](#responsibility-map) | [Modules](#module-boundaries) | [Generation](#adapter-generation) | [Queue](#queued-device-interface) | [Expanded ABI](#private-interface) | [Handsets](#handset-layout-parity) | [Checks](#native-qualification-sequence) | [Performance](#responsiveness) | [Memory](#memory-and-flash) | [Callers](#caller-inventory)

## Destination

**Before the first switch, 28 December 2026.** The physical and virtual builds already have the standalone controller. The PC hosts development tools, the emulator, a framebuffer panel, byte transport and independent equipment peers. The phone loads the dashboard from firmware. The same equipment clients also run when the PC is absent.

```text
 Physical board                    Shared P4 firmware                 Development only
 +------------------------+      +---------------------------+      +-----------------------+
 | Waveshare BSP, panel,  |<---->| main -> live_room::serve  |<---->| ESP-EMU virtual ports |
 | touch, knob, Wi-Fi, USB|      | Room::tick / Room::api    |      | panel, USB, link bytes|
 +------------------------+      | owner, time, completions  |      +-----------+-----------+
                                 +------+------+------+------+                  |
 +------------------------+             |      |      |              +-----------+-----------+
 | Phone / browser        |      +------v---+  |  +---v------------+ | Loopback test peers   |
 | Webmin JS, SVG, editor |<---->| HTTPS,   |  |  | C++ Dial       | | independent of policy |
 +------------------------+      | auth, API|  |  | goals, pages,  | +-----------------------+
                                 +----------+  |  | JSON, commands |
 +------------------------+                    |  +---+--------+---+    Native rendering
 | LAN equipment          |      +-------------v--+   |        +------> LVGL / ThorVG
 | Denon, LG, Shield, HA, |<---->| FreeRTOS tasks |   |                 RGB565 / panel
 | optional Cast and HEOS |      | clients, guards|   v
 +------------------------+      +----------------+  C++ settings, wheel, maps, SVG
                                                     nlohmann/json, TinyXML-2
 ESP-IDF, lwIP, mbedTLS, storage, device credentials and update facilities stay on P4.
 CMake, Python packing and tests, Node host and native comparison tools run off-device.
```

**Proposed after the larger migration.** Start at the level decision. Expand to the other boxes in Rust only after the relevant gate. There is one active state writer. The C++ owner drives it and checks private authority at the last safe instant.

```text
 Local input and phone               Native firmware host               Independent Rust
 +---------------------------+    +----------------------------+    +------------------------+
 | Physical or virtual ports |--->| Owner, clock, bounded input|    | confirmed-volume       |
 | HTTPS, Webmin JS and SVG  |<-->| and receipts, view publish |    | hit-map                |
 +---------------------------+    +-------------+--------------+    | guarded-sequence       |
                                                |                   +-----------^------------+
                                    generated C ABI and adapters                |
                                                |                   +-----------+------------+
 +---------------------------+    +-------------v--------------+    | Private Rust app       |
 | LVGL, ThorVG, metrics,    |<---| Frame replay, asset pins   |<---| gestures, pages, views |
 | RGB565, Waveshare BSP     |    | and native public sinks    |    | control eligibility    |
 +---------------------------+    +----------------------------+    | goals, routes, timing  |
 +---------------------------+    +----------------------------+    | observations, effects  |
 | AVR, TV, Shield, HA,      |<-->| Workers, native clients,   |<-->| wheel validation,      |
 | optional observers        |    | private guards and pairing |    | drafts and previews    |
 +---------------------------+    +----------------------------+    +------------------------+
                                    Native storage and recovery         one linked staticlib
                                    public bytes and approved commits   DEVICE / DOCUMENTS
 ESP-IDF, FreeRTOS, lwIP, mbedTLS, USB, TinyXML-2 and platform libraries remain native.
 The virtual build substitutes peripheral and network plumbing. No alternate room service.
```

### Firmware profiles

| Target | Current owner and inputs | Evidence for a migration |
| --- | --- | --- |
| Live ESP-EMU | `PUCK_LIVE_ROOM`, entry (`hardware/main/room/app.cpp`), room sources (`hardware/main/room/sources.cmake`), bundled dashboard (`hardware/main/room/dashboard.cmake`), virtual network, drive and entropy | Real firmware plus deterministic peers for setup, dispatch, editing and isolation. The local framebuffer is a peripheral model. |
| Board release | `PUCK_BOARD_RELEASE` selects the shared live application in [CMake](../hardware/main/CMakeLists.txt), plus physical port (`hardware/main/physical/board.cpp`), Wi-Fi, USB, setup and update components | Match client, policy, dashboard and generator inputs. Link and package offline. Verify radio, battery, panel, touch and PC-off control separately on the installed board. |
| Host and narrow builds | Native tests, configuration generator, USB and verification tools, demo and plan-only or core-only targets | Keep a fast reference and independent module builds. No product dependency on development executables. |
| Demonstrations and OTA | Standalone feature demonstrations, including the signed update rehearsal, have their own entry points and capabilities | Useful for fault and installation tests. The rehearsal server cannot establish feature coverage or timing for the live server. |

## From Python to firmware

### Retire the desktop path

This transition already happened for room operation. Treat the heading as a regression check. The earlier 4,644-line PC inventory described a removed implementation. Do not port those files or revive an intermediate desktop dispatcher. Keep the [project rules](../AGENTS.md) and [live setup](live-room.md) authoritative. Inspect both links and exercise each capability with no desktop decision source. A test can supply a packet, contact, simulated USB medium or peer response. The P4 must decide the effect and interpret its outcome.

| Keep on the development machine | Keep in the product |
| --- | --- |
| Build-time Python, asset packing, generator, signing tools, lints and synthetic fixtures | Startup, discovery, selected endpoints, pairing, credential protection and setup cancellation |
| ESP-EMU execution, virtual peripherals, local display, TCP byte relay, test servers and diagnostics | Input interpretation, state, deadlines, device clients, network protocol, decisions, storage and recovery |
| Native tools for optional testing, editing, rehearsal and before/after comparison | Phone login, public projections, command guards, scene execution and application of reviewed changes |

### Where the old estimate stops

The former "86%" option selected 58 of 68 implementation inputs and 8,226 of 9,635 nonblank lines (85.4%) in a smaller live application. The selection described breadth of ownership. Neither code bytes nor speed follows from that percentage.

**Recount at 01:28 UTC, 28 December.** Working tree `75631b1` plus local edits. Match the first-party implementation inputs in `compile_commands.json` to component, archive member and occurrence in each cached `media_puck.map`, before discarded sections. Count nonblank source lines including comments. Use the two checked-in templates for generated defaults and settings. Resolve the duplicate `settings.cpp` in the virtual main archive from `live_room::Settings::open()`. Count each pulled input once, even with some unused functions. Exclude headers, assets, generated expansions, JS, tools, tests, third-party code and the SDK. The cached links have different times. The figures apply current source to their input lists. Rebuild both together before a switch.

| Group | Live files / lines | Release files / lines | Initial treatment |
| --- | ---: | ---: | --- |
| Application candidates | 59 / 8,644 | 59 / 8,644 | Volume, live dial, policy, pages, public definitions, setup layout, geometry, document services. Move by consumer. |
| Mixed ownership | 5 / 1,308 | 5 / 1,308 | `room.cpp`, `reports.cpp`, `remotes.cpp`, `handsets.cpp`, `settings.cpp` under `hardware/main/room`. Separate decisions from device, storage and HTTP integration. |
| Other native room integration | 11 / 1,597 | 11 / 1,597 | Keep tasks, drivers, credentials and server. |
| Device clients and transport | 20 / 2,601 | 20 / 2,601 | Keep qualified implementations and independent packages. |
| Drawing and assets | 7 / 1,091 | 7 / 1,091 | Keep renderer, asset review and projection. |
| Platform and storage | 16 / 1,436 | 32 / 2,967 | Different ports, updates, signing, settings and USB. |
| Total | 118 / 16,677 | 134 / 18,208 | 115 shared inputs, three virtual-only, 19 release-only. |

The 59 inputs cover **51.8% live and 47.5% release**. Even counting every mixed file yields 9,952 lines, about 59.7% and 54.7%. Keep the mixed files split by responsibility. Some of the candidates may also stay native. Additional Rust, generated glue, remaining clients and build/test code change the final denominator. Use [measured code and image bytes](benchmarks.md) for size and [the maintenance log](#maintenance-review) for integration cost.

### Responsibility map

Use one row per capability in RUST-21. For every row record current implementation, reachable build, actual caller, disposition, last C++ decision removed, one positive and one negative test, remaining board check and responsible task. Test operations the product supports. A language switch grants no new permission.

| Current source | Keep native | Candidate to move and proof |
| --- | --- | --- |
| Entry (`hardware/main/room/app.cpp`), board (`hardware/main/physical/board.cpp`), virtual ports (`hardware/main/virtual/`) | Boot, display registration, input capture, task scheduling, Wi-Fi and peripheral I/O | One session consumes ordered events, time and invalidations. Reboot with an idle browser, lost link and pending operation. RUST-05/13. |
| Room (`hardware/main/room/room.cpp`), reports (`hardware/main/room/reports.cpp`), worker (`hardware/main/room/equipment.h`) | Locks, owned job and result storage, socket owner, identity checks, final dispatch, retention of history | Decision state, receipt ordering, scene deadlines, route selection, typed projections and reasons. Test blocked job, duplicate reply, late sample, simultaneous route changes. RUST-22/27/07/08. |
| Receiver (`hardware/main/room/commands.cpp`), control rules (`modules/denon/src/controls.cpp`) | Probe, decoder, device eligibility, preflight, HTTP, readback, link identity | Batching, checked target and mute, confirmation and bounded reads. One changed guard vetoes a write. RUST-06/18, FFI-05. |
| LG (`hardware/main/room/television.cpp`), Shield (`hardware/main/room/shield.cpp`) | Protected pairing, sockets, approval, subscription and reconnect | Public status, direct or shared key selection, release and cancel. Count messages at peers through an app change. RUST-08/19/23. |
| Discovery (`hardware/main/room/discovery.cpp`), HA (`hardware/main/room/assistant.cpp`), HA adapter (`adapters/home_assistant/ha_esp.cpp`) | LAN checks, credentials, verified endpoint, read and write, protected assignment commit | Visible candidates, assignments, goals, readiness, deadline and cancellation. Stall HA during direct input. RUST-23/24. |
| Cast (`hardware/main/room/cast.cpp`), capture (`hardware/main/room/capture.cpp`) | Optional status reader and receiver/HEOS sample collection | Follow only an eligible source, expire or stop on change. Check disabled, disconnected and unrelated controls. RUST-25. |
| Live dial (`modules/live_room/dial.cpp`), [pages](../rust/app/panel/src/pages/), display (`adapters/display/dial_vectors.cpp`) | LVGL, fitting, rendering, native overlays, secure input, final browser encoding | Model, gestures, controls, ordered scene description and revisions. Compare pixels, public commands and controls separately. RUST-09/12, PERF-08/11/16. |
| Handsets (`hardware/main/room/handsets.cpp`), remote actions (`hardware/main/room/remotes.cpp`), artwork (`modules/image_remote/artwork.cpp`) | Asset selection guard, TinyXML-2, bank, drawing, caching, approval | Validated map, filter decisions, visible controls, selection and hit testing. One revision feeds both views and USB. MOD-09/13, RUST-10/11. |
| Settings (`hardware/main/room/settings.cpp`), private store (`hardware/main/room/private_store.cpp`), [USB](../hardware/main/usb/), [wheel](../rust/app/config/src/wheel.rs) | Files, account protection, approved atomic activation, update and recovery | One parser and validator for public bytes, independent drafts and change summaries. Interrupt save and reboot. RUST-14/16/28. |
| Server (`hardware/main/room/web.cpp`), [room JS](../modules/local_admin/room/) | HTTPS, login, owner, revocation, response bounds, DOM and browser interactions | Share the public session and dry previews. Preserve conflict rejection without serializing the whole dashboard per gesture. RUST-26, PERF-11/12/17. |

### Proof for each capability

Check discovery to selection, fresh approval to saved identity, use after restart, loss, replacement and revoked access. Exercise one direct key and one routed key separately. For writes preserve the exact count and target at the peer, the guard snapshot, time of first bytes, result category and subsequent displayed state. For read-only capabilities prove zero writes. A disabled capability remains visible as disabled or absent. Keep negative tests for a missing peer, a stale identity and a half-completed operation. Unmeasured hardware claims stay open.

### Extend the test network only as needed

Start at [the standalone board harness](../tests/standalone/board.mjs) with its existing peers. The firmware opens the connections and processes the bytes. Inject latency, disconnection, stale read and approval race at the smallest existing peer. Use synthetic keys and disposable storage. Record counts and redacted protocol fields at both ends. Avoid adding another simulation of the room controller. Keep all tests on isolated endpoints, with no discovery of installed equipment.

### First boot and pairing

[The current workflow](live-room.md#connect-the-room) is the contract for RUST-23. Check a fresh connected boot, one generated 20-character password, reveal on the physical or emulated panel only, manual hide and automatic hide by 30 seconds. Password and pairings survive normal restarts. Use the current login normalization. Session expiry and logout require a new login. Never expose the password in public commands, normal frame capture, traces, fixture snapshots or the editor. A local overlay stays with its native owner.

Check 15 minutes without requests, the five-minute setup window, the applicable two-minute approval and 90-second Shield code timeouts, local cancellation, a second browser, expired result, device replacement and network change. Distinguish discovery from selection and temporary consent from a saved link. Keep the last protected commit check in C++. Check HA over HTTPS and explicit confirmation for HTTP. A public restore clears the ceiling and keeps protected links. Pre-release formats can change in one coordinated update. Use a fresh location and leave original files untouched.

### Sources and optional tools

Keep [diagnostics](live-room.md#compare-the-tv-and-receiver) separate from normal control. A minute of receiver capture and a HEOS comparison cannot authorize playback. Cast observation follows a selected route and stops when that selection changes. Preserve device-specific key availability and the distinction between a direct named remote and a shared player action. Do not silently replace an uncertain command with IR or another API. Diagnostic and build-time Python can stay.

## First delivery

**The level pilot has run.** See the [measured first switch](rust-results.md) and [build instructions](../rust/README.md). The following checklist describes the original comparison. Use the same checks at each change of owner. See the [current backlog](backlog.md#rust-application-migration) for remaining gates.

### Before changing a line of product code

1. Record revision, local input hashes including untracked sources, tool and dependency versions, LVGL configuration, compiler and optimization flags, profile, map and image hashes, and tests actually run. Include benchmark version and host. Hash a public factory configuration. Avoid private checkout files, pairing data and captured traffic. Do not reset a shared checkout to recreate a reference.
2. Rebuild matching profiles only in an available isolated environment. Pin the test tree for both halves of each comparison. Use [the quick command](benchmarks.md) with `--save build/before.json`. The first saved run here is a smoke comparison. For a future port, refresh it on the same host before switching an owner. Keep the usual core, plan and app builds independent of opt-in timing.
3. Start with [volume tests](../rust/libs/confirmed-volume/tests/dial.rs), the decision wrapper (`modules/live_room/volume_control.cpp`), the live display test (`tests/desktop/live_display.cpp`) and the cases in [the receiver peer](../tests/standalone/check_receiver.mjs). Add a host-only replay to the existing test tree, with a fake monotonic clock and a sink that records effects without I/O. The benchmark supplies the simple success workload. The new replay checks the complete sequence and failure path.
4. Save two deterministic stimulus streams, expected ordered effects, counts, stop and delivery categories, visible level and mute, and expected pending state. Capture public fields only. Keep real times in a separate trace. Assert twice from a fresh owner, including no effects after a final late poll. A malformed record should identify its case and field. Re-run with a different locale and a later clock origin.
5. Hand off a small manifest, the two inputs and expected results, a one-command test, summary of current source ownership and benchmark snapshot. Add the host test to CTest. Keep timings outside pass/fail unit tests. If a current behavior is wrong, capture it, fix it under an explicit case and compare the two languages against that agreed result.

### Two starting cases

Use fake relative ms, one configured main zone, source BD, same listening mode, unmuted, approved ceiling -30 dB. These times specify deterministic stimuli. Timed waits never sleep in the host harness. The native standalone receiver fixture has its own initial level. Keep that fixture and its expected values when checking the real client.

| Time | Common path | Case A. Confirmation | Case B. Lost reply |
| ---: | --- | --- | --- |
| 0 / 20 | Start and receive the initial active observation at -40 dB. | No write. | No write. |
| 100 | One completed Home turn of -1, working link, unchanged gates. | Intent for -40.5 dB. Still show the observed level. | Same intent and pending state. |
| 110 / 120 | Worker validates the displayed snapshot, source, deadline and current zone. | Exactly one accepted write. | Exactly one attempted write. |
| 150 | Finish or lose the transport response. | Receipt alone proves delivery only. | Mark uncertain and stop pending turns. No retry or alternate route. |
| 160 / 190 | A new zone read starts after dispatch and returns -40.5 dB. | Match operation, source, level and mute. Clear pending. | Permit fresh display state without converting the lost delivery to an acknowledged write. |
| 2,500 | Reprocess a late duplicate and fire any expired timers. | No repeated write or change of authority. | No repeated write or pending gesture. |

At the current C++ boundary a result and reading can arrive together. Drive the wrapper with that combined input. In worker tests retain all underlying times and verify both arrival orders. Add unchanged readback twice and once more, blocked preflight, a poll started before the send, changed ceiling, lost association, standby, missing mute, new mode, fresh gesture during wait and reconnect. Distinguish a denied attempt (zero bytes) from uncertain delivery (possibly sent). Preserve existing reason text or map a tested reason code to it at one presentation point.

### Pilot interface

Use [the paired C types](#record-inventory) with [DEVICE fields](#standalone-device-host) and [queue timestamps](#queued-device-interface). Choose one generated variant for the image. Start with four functions called by C++ and **no Rust-to-C++ function**. A level decision needs no option catalog, graphics callback, document parser, JSON serializer, driver vtable or per-record accessor across the ABI.

| Function | Pilot use | Later change |
| --- | --- | --- |
| `pk_query(fingerprint, limits)` | Verify host and Rust agree. Report aligned storage size and capacities. | Extend the same build fingerprint with each actual feature. |
| `pk_init(state, bytes, DEVICE)` | One aligned region under the existing room owner. Clear pending state and establish generations. | DOCUMENTS is an independent instance for dry jobs only. |
| `pk_step(state, batch, reply)` | Pass one bounded batch and return the level decision, deadline, status and at most one normal operation. Preserve cancellation capacity. | Reuse for other typed observations, effects and contacts. |
| `pk_drop(state)` | Quiesce, invalidate late work and destroy once after deferred data has been copied. | Same lifetime rule for each owner. |
| Deferred | `pk_frame` first appears with RUST-09. `pk_avr_eval` appears with FFI-05. | Generate once per consumer, including its negative tests. |

**Concrete sizing option.** Retain the queued draft's envelopes to avoid a second bespoke protocol. The used records are `PkLimits`, `PkSpan`, `PkInput`, `PkSample`, `PkReceipt`, `PkEffect`, `PkBatch` and `PkReply`. Leave the job pointer null and count zero, with a forward declaration only. Validate empty unused spans, unused counters and disabled tags. This is eight concrete layouts and 59 named fields by the draft's declarations. Compare this cost to a smaller generated feature subset before fixing the schema. Never ship both definitions in the same image.

| One illustrative step | RV32 bytes | x64 bytes |
| --- | ---: | ---: |
| Batch and reply headers | 48 + 64 | 80 + 88 |
| One input, four samples, one receipt | 32 + 224 + 40 | 32 + 224 + 40 |
| One effect | 48 | 48 |
| Total referenced fixed storage | 456 | 512 |

These sums describe addressable storage. Preserve borrowing where safe. They exclude session state, extra spans, queue storage, cancellation reserve, independent alignment and native jobs. Four samples might carry power, level, mute and capability for one source. Use typed generated writers for the approved ceiling, presence and permissions. Pass small source and configuration handles. Keep endpoint, displayed zone and full preflight identity pinned natively. Emit explicit mute intent from an already resolved gesture. Never encode mute as zero detents. Count any new semantic tag and payload in the actual report. When adopting a smaller subset, regenerate and replace these estimates with checked offsets and call-site counts.

| Existing C++ point | Rust responsibility | Native responsibility |
| --- | --- | --- |
| `Dial::turn`, `Dial::advance`, `Dial::equipment` | Consume an already selected completed level gesture or a matching result. | Keep hit testing, wake, lists and handset routing, hold deferred relative input and clear it on the returned stop. Preserve existing order around `deferLevel`. |
| `VolumeControl::handle` and `volume::Dial` | Check limit, freshness, pending target, deadlines and outcome. Return a reason, READ, absolute SET or no effect. | Replace this decision once. Map typed facts to and from the current in-process envelope immediately outside Rust. Render human-readable output in one place. |
| `Room::send`, `Worker::submit`, `Driver::run` | No I/O. Recognize busy, expired, blocked and uncertain separately. | Preserve original request identity and guards. Final `sendIfUnchanged`, readback and socket ownership stay here. |
| `Worker::read`, `Room::collect`, `Room::deliver` | Accept only associated evidence. A retry requests a read. | Stamp sample and receipt at origin, preserve independent observations and never convert disconnect to success. |

For the first trial, retain C++ mapping to the existing JSON action for unchanged consumers. No JSON crosses into the level crate. Remove the intermediate mapping once the next caller consumes typed effects. Leave the old implementation accessible only as a host comparison until the switch is accepted. Do not store an old-format fallback.

### Pilot decision

| Observation after RUST-18 | Decision |
| --- | --- |
| Ordered effects, guard denials, receipts, read count, UI and reasons match. Single owner, one sender. Links and standalone tests pass. Benchmark deltas are understood. | Proceed to route evidence, receiver rules and guarded scenes. |
| Correct result but timings, stack, allocation or boundary costs grow. A simple rule change needs an adapter edit. | Keep the proven leaf isolated. Profile the change, move conversion once or narrow the crossing. Repeat the same inputs. |
| Duplicate write, stale confirmation, broken recovery, hidden second owner, exposed secret, blocking input or an unexplained regression. | Stop expansion. Select the last verified implementation at build time, preserve the failing fixture, repair and rerun. Do not fail over in a running session. |

Compare medians using `python tools/bench.py --compare build/before.json --save build/after.json`, plus exact counts and age traces. Separate code growth from packed asset growth. Repeat a noisy result on the same quiet machine. A later run during parallel development moved all six timings together by 34-62%, then independent repeats returned much closer to the first run. The tool flags this honestly. Keep the raw samples, repeat twice and investigate persistent differences. Never equate a host pass to meeting a P4 latency target.

## Module boundaries

One in-repo Cargo workspace can manage the build. Independently useful modules must still work after copying a single directory out of it. The following layout is a proposal for RUST-02 and MOD-07 through MOD-13.

```text
rust/
  Cargo.toml, Cargo.lock                  private build and pinned graph
  libs/
    confirmed-volume/                     limits, input and confirmation
    hit-map/                              projection and polygon queries
    guarded-sequence/                     reusable scheduling and guards
    <protocol>/                           optional independent protocol code
  app/
    model/                                public types and normalized facts
    policy/                               room-specific rules and routes
    pages/                                gestures, page plans, view state
    documents/                            public files, diagnostics, previews
    live/                                 controller, deadlines and effects
    ffi/                                  one linked entry point and raw edges
adapters/                                 existing and new product integrations
  ...                                     product mappings and typed hooks
tools/                                    pinned generator and drift checks
modules/                                  independent native clients and libraries
build/<target>/<profile>/<config>/        generated code and private intermediates
```

Dependencies point inward from hosts to the application and from the application to the libraries. A reusable crate owns its public value types. The product maps those values at its edge. It must be possible to build a crate without a checkout of the model, other crates, hardware components, generated bindings or root scripts. Pass time, observations, target values, outcomes and caller-owned storage explicitly. Keep platform clocks, threads, device calls, globals, protocol objects and callbacks into the application out of reusable decisions.

| Unit | Stable responsibility to try | Product details that stay outside |
| --- | --- | --- |
| Confirmed volume | Private state with limits, level, batch, command and a read-only status view. Observe, reset, turn, wake, mute, poll and expose a deadline. Define supported increments, rounding and invalid input. | AVR names, room limit selection, routes, permission, sleep control, command delivery and display strings |
| Hit map | Validate borrowed regions, return stable IDs and bounds, transform image coordinates. Interior hits only. An ambiguous overlap invalidates the candidate. | SVG, bindings, device protocols, theme, contact lifetime and browser DOM |
| Guarded sequence | Resolved dependencies, fresh observations, replacement, phases, lead/settle waits, retries, bounded attempts and cancellation. Keep guard evaluation local unless a second use justifies a separate package. | Scene templates, TV links, codec rules, household wiring, switch names and default timings |
| Denon and HA observer | Retain standalone C++ APIs and supplied CMake targets or declared packages. Keep the controls-only build. | Puck C ABI, input generation, room retry choices and addresses |
| HID media keys | Retain the C++ router for press/release on an explicitly selected link. Test changing links with a key held. | Radio setup, device identity, choosing the player and room power |
| Protocol references | Transfer LG, Android TV, HA, HEOS, Cast, Panasonic and closet IR behavior into independent client tests where supported. | Application CLI, private credentials, recordings, persistent sessions and cross-device decisions |

Keep the ABI, generated glue, page records, room coordinator, public wheel codecs, editor, Webmin and maintenance UI private. The two drawing sinks share one product's conventions. A new public rendering SDK or device plugin framework would require a separate use case.

### Consumer examples

A first independent volume consumer should be this small. Names are provisional. The application supplies the observations and owns any I/O. A second consumer supplies raw detents and a different step size.

```rust
let mut dial = Dial::new(Limits {
    floor_db: -80.0,
    ceiling_db: Some(-30.0),
    step_db: 0.5,
});
dial.observe(Level { db: -40.0, muted: false }, 1, 2);
assert!(dial.turn(-1, 3));
assert_eq!(dial.poll(3, Batch::Complete), Some(Command::SetVolumeDb(-40.5)));
assert_eq!(dial.poll(4, Batch::Complete), None);
dial.observe(Level { db: -40.5, muted: false }, 5, 6);
assert!(!dial.status().pending);
```

For the map try `HitMap::validate(&regions)`, `hit(position)` and `button_bounds()` without a page model. For the sequencer supply resolved dependencies and ask for a decision and next deadline. Try a different load sequence with no receiver. Keep a common abstraction only when both callers share behavior. Compare a maintained containment library against the project's edge, gap and overlap rules first.

### Portable protocol clients

Keep the current P4 implementations during the decision port. Each independently useful client can remain in [modules](../modules/) in its existing language. Audit the declared public headers, peer fixtures, dependencies, attribution and example with MOD-11/12. Do not create a wrapper package per SDK library.

| Current capability | Keep with the implementation | Product and adapter responsibilities |
| --- | --- | --- |
| Denon | [Device library](../modules/denon/), parser, option and signal rules, final checked write | Ceiling, operation ID, active route and exactly one approved write. FFI-05 batches choices later. |
| LG and Shield | [webOS](../modules/lg_webos/) and [Android TV](../modules/android_tv/) sessions, pair protocol, subscriptions and messages | Credential handle, timeouts, selected role, active app, capability and native guard. |
| HA | [Observation](../modules/ha_observer/), [enrollment](../modules/ha_enrollment/), [switch adapter](../rust/app/equipment/src/drivers/assistant.rs) | Entity assignments, scene dependencies, review, independent progress and scope of consent. |
| Cast and HEOS | [Cast status](../modules/cast_status/) and [HEOS](../modules/heos/) read paths | Stop on source change. Keep capture optional and separate from authority. |
| HID and IR | [Router](../modules/hid_remote/), codes, device-specific receive/transmit and verified permissions | Choose the active link, release held keys and enforce approved operations. Exclude unrelated host tooling. |

If a client is missing a required operation, first verify the need against the relevant backlog and existing dependency. Prefer a small extension to an existing implementation. Consider a new Rust byte codec only with an independent consumer, explicit framing, fragmentation, length, retry and cancellation tests. A firmware driver retains socket, TLS, tasks and authority. Remove the replaced path at the same switch.

### Extraction test

1. Each candidate owns its manifest, dependency versions, feature choices, public API, implementation, tests, examples, synthetic data, README, limitations and notices. List the export files explicitly. Declare package metadata locally. A workspace lockfile can pin the product build without being required by an external consumer.
2. Allow only declared public dependencies, with a supported source outside the product. For a would-be independent crate, remove sibling path dependencies and workspace-only patches. Never refer back to a parent via an include, generator, fixture, package script, symlink, workspace-only feature or install hook. Keep serialization optional when a real client requires it. Pin the tested toolchain in the project.
3. Test within the normal build, then copy the allowlist to a fresh unrelated parent. Hide the repository from include paths, Cargo configuration, CMake package discovery and host module search paths. Use only declared dependencies from a clean prepared cache. Check the copied module and the actual unpacked package. Test normal and minimal feature sets. Require no personal files, secrets, credentials, IR data, raw traffic or third-party artwork.
4. For Rust run unit tests, examples and documentation tests, a host consumer, independent `no_std` compilation where supported and an offline package-content check. Build the volume crate with a terminal consumer supplying completed batches and an embedded consumer supplying raw detents. For C++ try both parent-provided targets and installed dependencies. Break a path deliberately in a negative fixture and check that the test fails.
5. Require another realistic use and review API evolution before promising external stability. Decide who owns changes to public constructors and enum variants. Keep field storage private. Record authorship, licensing, dependencies, supported versions and redistribution rights separately for code, examples and assets. Default to local use and `publish = false`. This plan creates no external repo, registry release or public C ABI.

The [existing module reuse study](module-reuse.md) covers successful independent exports. In the Rust study the volume example also compiled in isolation for Windows and RV32. Its two test consumers demonstrate feasibility. Independent adoption remains untested.

## Adapter generation

**Generate the implementation of repetitive glue as well as its declarations.** Start with a single reviewed description of the product contract and one narrow mapping per selected library operation. Use the pinned upstream header as the authority for its actual C or C++ declarations. The mapping describes intent missing from a declaration, such as unit, lifetime, result and thread. Never manually reproduce a library's entire object hierarchy.

### Inputs and products

| Author once | Generate in a per-build directory | Keep handwritten and review |
| --- | --- | --- |
| Paired records, functions, directions, stable tag numbers, version and modes | C11 declarations with C++ linkage guards, Rust `repr(C)` types and imports/exports, constants, signatures, size/offset/alignment checks, fingerprint and readable contract diff | App decisions, public message semantics and the approved build variants |
| State and buffer lifetime policies | Noncopyable C++ session owner, initialization/drop pairing, frame storage views, required-count queries, checked Rust conversion thunks, copying helpers, default status mapping | Actual allocator pair, synchronization, reader retirement, overflow and retry decisions |
| Library header, pin, target and allowlisted signatures | Direct C++ call bodies, qualified overload checks, C linkage entry points where needed, enums and option conversions, checked narrowing, strings, spans, ownership cleanup, error mapping, matching Rust facade | Semantic selection, units or special conversions unresolved by the mapping, task affinity and genuinely stateful resources |
| Operation payloads, required references and allowed sinks | Tag validation, per-operation unpacking, dispatch to typed native and browser render hooks, coverage table and shape tests | Fitting glyphs, clip restoration, paint order, native object management and actual SVG rasterization |
| Public document operations and capability shapes | Required-field and version checks, envelope reader/writer adapters, named job and response mappings and negative fixtures | Cross-file rules, reference resolution, source and permission checks, approval, bank activation and rollback |

Select the cheapest mechanism that can meet these obligations on both toolchains. Generate paired records, templates and assertions from the same description. The study used a build-time Python emitter. It can stay a build tool if it passes the same reproducibility and coverage checks. Use [cbindgen](https://github.com/mozilla/cbindgen) when Rust declarations are the chosen source of a C header. For a retained native C library consider [bindgen](https://rust-lang.github.io/rust-bindgen/introduction.html) with an [explicit allowlist](https://rust-lang.github.io/rust-bindgen/allowlisting.html) and target flags matching the consuming compiler. For a genuinely useful opaque C++ owner try [CXX in a non-Cargo build](https://cxx.rs/build/other.html) on one isolated adapter. Match its Rust and C++ generator versions and test [fallible calls](https://cxx.rs/binding/result.html) with the actual exception and runtime configuration. Verify RV32, allocation and link cost before adoption. Use one source and one generation direction for each declaration. Avoid stacking these tools over the same types.

### First mapped operation

Start FFI-03 with the simple generated level conversion and native job constructor. Reuse those conversions when FFI-05 adds the pure choice query. An expanded mapping for one of the Denon choices could look like this. The names are illustrative. Limit mappings to a small vocabulary of typed templates. Reject arbitrary C++ fragments.

```toml
[library.denon]
header = "denon/avr.h"
operation_group = "pk_avr_eval"
thread = "session_owner"
reentrant = false
io = false

[library.denon.choice.volume]
property = "VOLUME"
field = "value"
wire_type = "i32"
unit = "half_db"
valid_range = [-160, 36]
token = "empty"
construct = "denon::SetVolume"
conversion = "half_steps_to_db"
on_invalid = "unrecognized_choice"
```

For this mapping, generate a branch that checks the property and empty token, validates the range, converts `-81` to `-40.5` and constructs the existing command value for rule evaluation. Generate expected type/signature checks, a matching Rust constructor and tests for the bounds, wrong token and unknown tag. Invalid encoding or a malformed span fails the request. A well-formed unsupported choice yields an unrecognized verdict. The host still decides whether it is permitted to submit a command. Separate a receiver's supported range from a user's lower ceiling.

Use the same approach for named options calling `parseSetting`, typed booleans and missing observations. Where the real library is already called through a stable C++ target, generate typed adapter functions alongside it. Keep the cross-language surface batched. Adding an internal mapped operation should not automatically add an exported product symbol.

### First library coverage tests

| Existing operation | Generate and verify | Handwritten responsibility |
| --- | --- | --- |
| `denon::parseSetting` and `parseMenuKey` (`modules/denon/include/denon/controls.h`) | Check the two specific `string_view` signatures, construct bounded non-owning views, select the appropriate function and translate an empty optional. Reject a menu key routed through a setting. | Policy selects the allowed property family. The library interprets aliases. |
| `denon::matches` and `compressionBlock` (`modules/denon/include/denon/avr.h`) | Bind the exact reading and command references. Map an absent match to -1. Convert the block reason through the stated storage policy. Exercise an empty optional level and a specific requested level. | Eligibility stays in the library. Pin the backing values during the call. |
| `EspReader::readZone` and `EspReceiver::sendIfUnchanged` (`modules/denon/include/denon/esp_idf.h`) | Make read-only and write-capable bindings distinct. Generate worker-side calls with an approved command, expected zone and checked deadline. Map skipped, acknowledged and uncertain to SKIPPED, SENT and UNCERTAIN, respectively. Acknowledgement still requires observation. | Single worker owns the blocking client and reconnect. Check route, source, zone, limit, permission and remaining time just before sending. |
| `ha::SwitchReader::read`, `SwitchClient::write` and `activateScene` (`adapters/home_assistant/ha_esp.h`) | Keep write bindings out of setup reads. Convert a validated Boolean or role to the typed call and normalize the actual return type per method. Reject an unassigned role and a second activation of an uncertain scene. | Retain account, connection, origin and entity assignment in the native owner. The policy controls eligibility for a later observation or retry. |
| LVGL and remote art | Generate one exhaustive dispatch for panel and one for web. Validate spans, tags, dimensions, indices and revision-bearing arguments before typed hooks. Test removal of a required sink case. | The display owner controls thread access, font and SVG lifetimes, clipping, cache maintenance and completion. |

A generated call into a blocking C++ client belongs in the native worker after dequeuing an owned request. It is never a synchronous Rust callback from `pk_step`. The only proposed synchronous reverse call is the pure receiver query. Keep a binding manifest with source header, resolved signature, target version, direction, task, unit, ownership, error map, generator or manual hook, negative test and final owner for each operation. Review unmapped return variants and unsupported signatures explicitly on every upstream change.

### Generation and build checks

1. Load the schema and selected bindings. Validate field types, direction, counts, units, encoding, discriminants, defaults, ownership, nullable cases, error policy, target conditions and mode restrictions. Resolve against the actual compile definitions and pinned headers via a parser or compiled signature probes. Reject unknown mappings, narrowing without a range, stale overloads and unsupported lifetimes. Never invent a destructor or choose the first overload.
2. Normalize definitions deterministically. Include a semantic revision, resolved variant and generator contract version in the paired build identity. Emit all products into fresh target/profile/configuration output paths in a single dependency step. Make both Cargo and CMake consume that result. No timestamps or absolute paths in the generated interface. Isolate host tools and caches. Avoid a header-build cycle and avoid rewriting identical files.
3. Keep a list of generated files and compare canonical output in two clean directories. If outputs are tracked, a clean regeneration must leave no diff. Otherwise compare the generated manifest with the reviewed API baseline. Detect removed and renamed inputs. Pin all tool versions and include configuration, headers, transitive declarations, feature selection, templates and scripts in dependency tracking.
4. Generate C11, C++17 and Rust compile checks on both targets. Compare sizes, offsets, alignment, discriminants, symbols and calling conventions. Compile generated adapters against the actual pinned library and a deliberately changed fixture. Test independent known-value vectors, including signed halves, empty buffers and wrong-direction calls. Two emitters generated from the same wrong input can agree.
5. Reject a stale host, changed semantic version or mixed profile before state creation. Check public wire bytes and document fixtures independently. The fingerprint detects build drift and grants no authority.
6. Report coverage by library and operation. For each selected operation list the generated parts, each handwritten hook and why, owner, tests and upstream version. Unsupported operations must be explicit. Keep generated files unedited. A repeated manual conversion is a candidate for a new typed template. A one-off decision belongs in the owner. Rehearse adding a Boolean field, removing an upstream parameter and changing a unit without changing field size.

For C++ exceptions, use a generated containment wrapper where the target allows exceptions. Translate known failures and discard partial outputs on failure. For an exceptions-disabled target require a tested nonthrowing library path or mark the operation unavailable. A no-throw annotation alone cannot make a throwing implementation safe. No panic, exception, borrowed exception text, reference to a temporary or native task handle crosses the C boundary.

## Independent device work

The firmware already has one Worker (`hardware/main/room/equipment.cpp`) per active device and a serialized Room (`hardware/main/room/room.cpp`) coordinator. Keep the FreeRTOS tasks. Do not introduce a Rust executor, a second scheduler for network jobs or synchronous I/O inside `pk_step`. The session orders decisions. Each native task owns its driver and sockets. Use the current link generation as part of identity.

| Native data | Generate | Keep native |
| --- | --- | --- |
| `Job` with `Op`, `data`, `shown`, `expires`, `scene`, `handset`, `ticket` and optional `inspect` | Operation ID, subject, property, value, source, config, guard reference, expiry, cancellation and normalized delivery | Immutable snapshot of the displayed facts, credentials, endpoint, inspection callback, ticket and scene binding |
| `Observation` with `value`, `keys`, `inputs` and `sampled` | Only changed public facts and capability updates with quality and provenance | Raw driver response, parser ownership, private pairing data and native diagnostics |
| `Completion` with `Job` and `Response` | Source and operation, transport status, actual completion time and associated public observation | Error conversion, settings to save, pending commit callback and authorization recheck |
| `Room::collect` and `deliver` | Typed arrivals, stale or revoked evidence and explicit effect outcome | Drain under a single owner, atomically check native identity, keep public status history and preserve cancellation |

### Scheduling rules

1. The current worker admits one explicit job until `read` consumes its result. Periodic polls are independent. Configuration changes bump the version, drop pending state and signal cancellation. Reject busy explicitly. Never overwrite a result to admit a second command.
2. There is a latest observation slot and a separate optional job reply. A subsequent poll can replace the sample before the owner reads both. Treat that ordering as a required test. Copy the exact readback facts into the completion, or pin a matching sample ID until consumed. Coalesce unsolicited state only. Never synthesize a receipt from the newest value.
3. Drain link changes, local takeover and all currently available facts before resolving a pending shared-player check. Preserve `job.shown` and the original expiry through the receiver route preflight. A direct named handset targets its own device. An identical label, new endpoint or A -> B -> A route still needs an identity check. Keep deferred turns relative until prior delivery is resolved.
4. Reserve admission, receipt and cancellation space before committing a step. Keep a bounded independent latest view. If full, refuse new discretionary work, cancel affected contacts and reconcile already-started work. Release old held keys on the original connection. Do not reissue a possibly delivered press, mute, scene or light action.
5. Apply `inspect` results and `commit` callbacks only after matching active ticket, setup owner, configuration, device and trust decision. Keep both callbacks on their correct native side. A valid sample alone never approves a save.
6. Start with existing one-job limits. Measure worker task stack minima, demand for copies, peak wait and missed deadlines. A smaller typed guard snapshot may replace whole-room JSON copies only after an independent guard-equivalence test. Keep tasks independent when HA is slow.

### Clocks inherited from the running product

| Clock | Current boundary | Test to keep |
| --- | --- | --- |
| Raw gesture vs complete batch | `volume::Dial` collects raw turns for 75 ms. Live `VolumeControl::handle` asks for `Batch::complete`. | No second 75 ms wait for completed input. Retain a three-dB cap and the existing step grid. |
| Pending and freshness | Volume library has 1,200 ms pending and 3,000 ms freshness limits. The live wrapper currently supplies `now, now` for observations. | Preserve real sample start and arrival for the new path. Distinguish behavior changes from algorithm differences. Verify earlier, exact and later boundaries in the library and wrapper. |
| Sending | `Room::send` sets a two-second latest dispatch time. | A guard check or queue wait consumes the original budget. The decision window may expire earlier. Never extend the original deadline to make a send succeed. |
| Room and signal | `Room::observe` considers samples stale strictly after 8,000 ms. A same-source zone read can carry old signal data and `sceneSample` currently derives signal age from the device time. | Track age by property. A fresh zone cannot rejuvenate a copied codec. Compare stale, missing and standby at 7,999, 8,000 and 8,001 ms and at the scene's own guard limit. |
| Other work | Position save after 750 ms, owner progress after work plus a 20 ms delay, separate UI timers, setup and session expiries. | A position save may batch changes. It must not block a release or renew an approval. Wake for the earliest deadline without depending on a viewer. |

Use one monotonic firmware timebase for capture, intent, preflight, actual dispatch, poll start, receipt, observation and owner processing. Separate simulated time, host elapsed time and a browser clock. Compare intervals only after matching the event identities and time domain.

## Queued device interface

**FFI-06 proposal.** The serialized study assumed a worker reply could be processed immediately and associated with one poll. On a standalone puck several devices can finish while the owner is busy. Keep the four pilot calls. The expanded design still fits its six calls. Add four `u64` fields and one typed effect tag. The changes below are relative to the original 26-record DEVICE draft. Generate one matched definition per build. Do not send these records over UART, a network or storage.

| Record | Added fields and byte offsets | Old / proposed bytes on both targets | Purpose |
| --- | --- | ---: | --- |
| `PkSample` | `received_ms` at 40, `operation` at 48 | 40 / 56 | Separate poll start, worker receipt and owner processing. Tie solicited values to the actual read. |
| `PkReceipt` | `received_ms` at 32 | 32 / 40 | Preserve transport completion time across queue delay. |
| `PkEffect` | `deadline_ms` at 40 | 40 / 48 | Give a worker an absolute latest permitted dispatch time, including preflight. |
| `PkBatch` | Unchanged | 48 / 48 RV32, 80 / 80 x64 | `now_ms` is owner processing time. Receive timestamps travel on the individual results. |

Use `PK_EFFECT_REVOKE = 10` to withdraw a queued operation by its original source and operation. It carries no new command, endpoint or retry. If it wins before dispatch, complete once as SKIPPED. Once the worker has entered the send, revocation suppresses follow-up work and waits for the original outcome. An uncertain request stays uncertain. Receipt duplication, cancellation after completion and late results must free resources once without completing a new request. Reserve room for revocation and completions. Loss of a link or grant invalidates the native guard immediately, even with a full queue.

- `operation` is nonzero for a solicited read, write or other request. Zero identifies an unsolicited observation from a live, generation-bound subscription. Match source, config, boot incarnation, subject and property as well as the operation. Reject old subscriptions. If partial replies are possible, define the exact required property set and close it explicitly before a dependent action.
- For an ordinary completed poll require `started_ms <= received_ms <= now_ms` on one monotonic clock. Preserve the actual poll start for freshness and causal ordering. A locally received subscription event can use its first local observation time for both timestamps. Never treat the time a queued event was processed as the time it arrived. Never use a remote wall clock as the owner's monotonic time.
- For a device request use `now_ms >= deadline_ms` to reject an expired send at the last safe point. Keep network timeouts, latest permissible send, application confirmation and display deadlines distinct. Require finite dispatch deadlines on device requests. Set the field to zero for REVOKE and local non-dispatch effects. Revocation itself must never be dropped as expired. A result already in flight can still arrive after a deadline. Its disposition belongs to the original operation. Respect an existing `sendIfUnchanged` preflight even when Rust approved the intent.
- For example, a poll starts at 100 ms, a write leaves at 140 ms, its reply arrives at 180 ms and the old poll completes at 190 ms. Both are dequeued at 250 ms. The poll is too old to confirm the write. The assigned follow-up read starting at 200 ms and matching the source and goal can confirm it. Test swapped completion order and reconnect as well.

### Two turns while the first write is pending

**The decision time can precede the send.** The [volume library at the start of the study](../rust/libs/confirmed-volume/src/lib.rs) sets its pending timestamp when `next` returns a command. It accepts a matching observation taken later. That is the right contract for its caller to enforce. A queued worker may perform another preflight after the decision. The firmware must distinguish applying an intent, sending a command, receiving a reply and reading back fresh state.

An isolated Windows C++17 probe ran 13 synthetic cases against the existing library, each with three caller policies. Start at -45.0 dB. At 100 ms request -45.5 dB, then turn down again at 120 ms. Model a worker send at 140 ms and an acknowledgement at 180 ms. Most cases deliver a matching -45.5 dB sample to the owner at 250 ms. The table shows whether the library then emitted a second -46.0 dB intent. The probe used no network and ran no firmware image. These are possible inputs to a future adapter, including deliberately inconsistent ones. They do not establish a defect in the single-worker C++ trial.

| Sample offered to the decision owner | Use processing time as sample time | Use read start alone | Require the assigned follow-up read, source and time |
| --- | --- | --- | --- |
| Earlier read at 80 ms or exactly at decision | Yes | No | No |
| Unrelated read starts at 110 ms, before send | Yes | Yes | No |
| Matching read ID with impossible start or same tick as acknowledgement | Yes | Yes | No |
| Old connection or wrong operation at 200 ms | Yes | Yes | No |
| Correct follow-up at 181 or 200 ms | Yes | Yes | Yes |
| Unchanged or externally altered level | No | No | No |
| Correct follow-up processed at 1,299 ms | Yes | Yes | Yes |
| Same follow-up processed at 1,300 ms | No | No | No |

For the queued pilot, bind a follow-up read to the original write. A separate READ gets its own operation with a parent in the native job table. A combined client may return its own ordered readback under the write operation if the adapter establishes the same ordering. Capture the acknowledgement before starting the read. Reject an earlier or ambiguous same-tick observation as confirmation. If necessary schedule a bounded read in the next clock tick. Avoid an extra round trip when the worker already produced a qualifying readback. Check generation, freshness, expected level and mute, and use the actual processing clock for timeout.

Hold the second turn until the first is confirmed. On refusal, timeout, uncertain delivery or replacement discard that held intent. A fresh read may restore the display without authorizing a second write. The probe also checked explicit reset after loss and rejection of a read begun at reset. Carry these cases into FFI-06, RUST-06, RUST-18 and PERF-14 alongside a local drag during the wait.

### Generated layout evidence

| Private draft | Calls | Records | Fields | Constants | C / Rust nonblank lines | Layout assertions per target and language |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Serialized DEVICE | 6 | 26 | 148 | 73 | 292 / 330 | 201 |
| Queued DEVICE | 6 | 26 | 152 | 74 | 297 / 335 | 205 |

The isolated generation experiment appended the fields above, added the cancellation tag and changed the semantic revision. All previous field offsets and the six generated signatures stayed the same. Record sizes and the paired fingerprint changed. Rebuild both sides. Layout checks compiled for Windows x64 and RV32 using C11, C++17 and Rust, plus the vendor C++26 mode on RV32. The RISC-V objects used the single-float ABI. This is compile evidence only. Production dispatch, target behavior and queue timings still require their own tests.

For a trial pool of 16 samples, eight effects and eight receipts, the records change from `16 * 40 + 8 * 40 + 8 * 32 = 1,216` bytes to `16 * 56 + 8 * 48 + 8 * 40 = 1,600` bytes. The increase is 384 bytes. These example depths exclude guard snapshots, byte arenas, queue bookkeeping, native requests, sockets, TLS buffers and task stacks. Derive actual depths from the workload and prove overflow handling. If the host can guarantee identical decisions with a cheaper representation, compare the alternatives on the same traces.

## Private interface

Use the [level subset](#pilot-interface) first. Expand to the queued DEVICE draft by feature. DOCUMENTS handles drafts and public operations. LIVE appears only in historical study records. Never implement a second desktop dispatcher. The private interface belongs inside one build. These sizes are reference measurements from the isolated study. After FFI-02 and FFI-06 replace the inventory below with the checked generator report. Avoid maintaining two definitions.

| Paired build | Calls | Records | Fields | Constants | C / Rust nonblank lines |
| --- | ---: | ---: | ---: | ---: | ---: |
| PC prototype and C++ receiver rules | 6 | 25 | 139 | 56 | 264 / 300 |
| Serialized DEVICE plus receiver rules | 6 | 26 | 148 | 73 | 292 / 330 |
| Queued DEVICE plus receiver rules | 6 | 26 | 152 | 74 | 297 / 335 |
| Alternative typed host if receiver rules leave C++ | 5 | 21 | 123 | 73 | 255 / 282 |

The last row estimates the cost of changing ownership. Keep the tested receiver logic where it is. All counts refer to the study definitions with union alternatives counted, excluding a build fingerprint. Wrapper and test sizes will be larger. Select a single variant per image.

```c
/* Rust exports. These signatures describe the study's paired build. */
uint32_t pk_query(uint64_t fingerprint, PkLimits *out);
uint32_t pk_init(uint8_t *state, uint32_t bytes, uint32_t mode);
uint32_t pk_step(uint8_t *state, const PkBatch *batch, PkReply *reply);
uint32_t pk_frame(const uint8_t *state, uint64_t frame,
                  uint32_t sink, PkFrame *out);
uint32_t pk_drop(uint8_t *state);

/* C++ export. One pure evaluation of a whole choice set. */
uint32_t pk_avr_eval(const PkReceiver *current, const PkReceiver *previous,
                     const PkOption *choices, uint32_t count,
                     PkFacts *facts, PkVerdict *results);
```

Use natural C alignment, fixed-width scalars, signed coordinates, length-delimited data, tagged unions, raw pointers in the FFI layer, Rust `repr(C)` and `extern "C"`. Exclude language enums, bool, C++ objects, Rust references, owned strings, vectors, smart pointers, trait objects, closures and LVGL handles. No packed structs. Do not compare padding, persist memory images or put pointers or struct bytes on the wire.

Read output only on OK, except for required counts on a short frame. Discard all receiver results on error even if a subset was filled. Treat panic as a defect and abort within the selected target policy. Never unwind across this interface.

### Record inventory

These 25 records describe the prototype baseline. See [the DEVICE changes](#standalone-device-host) and [the queue additions](#queued-device-interface) for the standalone build. Each size pair is RV32 / Windows x64 in bytes, excluding pointees. `in*` points to read-only data, including borrowed reply data, `out*` is writable and scalar abbreviations include the width in bits. Repeated consecutive types share one type label. `PkPayload` is a union.

| C type | Bytes | Fields in declaration order |
| --- | ---: | --- |
| `PkLimits` | 16 / 16 | `u32 bytes, alignment, max_in, max_effects` |
| `PkSpan` | 8 / 8 | `u32 first, count` |
| `PkInput` | 32 / 32 | `u64 at_ms, view` / `i32 x, y, value` / `u16 kind, contact` |
| `PkReceipt` | 32 / 32 | `u64 operation, source` / `u32 delivery` / `PkSpan extra` |
| `PkEffect` | 40 / 40 | `u64 operation, source` / `u32 subject` / `u16 kind, property` / `i32 value, ceiling` / `PkSpan extra` |
| `PkJob` | 16 / 16 | `u64 frame` / `u32 slot` |
| `PkBatch` | 40 / 64 | `u64 now_ms` / `u32 kind, config` / `in*PkInput inputs` / `u32 input_count` / `in*PkReceipt receipts` / `u32 receipt_count` / `in*u8 data` / `u32 bytes` |
| `PkReply` | 64 / 88 | `u64 view, frame, next_ms` / `u32 config, flags` / `in*PkEffect effects` / `u32 effect_count` / `in*PkJob jobs` / `u32 job_count` / `in*u8 data` / `u32 bytes` / `PkSpan meta` |
| `PkPoint` | 8 / 8 | `i32 x, y` |
| `PkRect` | 16 / 16 | `i32 x, y, w, h` |
| `PkBox` | 28 / 28 | `PkRect rect` / `u32 fill, edge` / `i32 radius` |
| `PkArc` | 28 / 28 | `i32 x, y, radius, width, start_deg, end_deg` / `u32 color` |
| `PkText` | 28 / 28 | `i32 x, y, width` / `u32 color, offset` / `u16 bytes, font_px` / `i8 align, spacing` / `u16 after` |
| `PkImage` | 28 / 28 | `PkRect rect` / `u32 asset, color, info` |
| `PkInfo` | 32 / 32 | `u32 revision` / `PkSpan points` / `i32 min_x, max_x, min_y, max_y, step` |
| `PkThumb` | 28 / 28 | `PkRect rect` / `i32 travel` / `u32 color` / `i32 radius` |
| `PkList` | 28 / 28 | `PkRect rect` / `i32 position, limit` / `u32 children` |
| `PkPayload` | 28 / 28 | `PkBox box_` / `PkArc arc` / `PkText text` / `PkImage image` / `PkThumb thumb` / `PkList list` |
| `PkOp` | 32 / 32 | `u32 kind` / `PkPayload payload` |
| `PkFrame` | 48 / 64 | `out*PkOp ops` / `out*u8 text` / `out*PkPoint points` / `out*PkInfo info` / `u32 op_capacity, text_capacity, point_capacity, info_capacity, op_count, text_bytes, point_count, info_count` |
| `PkStr` | 8 / 16 | `in*u8 data` / `u32 bytes` |
| `PkReceiver` | 52 / 96 | `PkStr input, mode, codec, compression, dynamic_volume` / `i32 half_db` / `i8 power, muted, loudness, dynamic_eq` / `u8 signal, has_db` |
| `PkOption` | 16 / 24 | `u32 property` / `i32 value` / `PkStr token` |
| `PkVerdict` | 24 / 40 | `u32 known` / `i32 matched` / `PkStr canonical, blocked` |
| `PkFacts` | 20 / 32 | `u32 readable, same_source, same_control` / `PkStr blocked` |

### Tag assignments

The table preserves the numeric IDs from the study. Keep modes and permissions distinct. A compiled tag does not authorize its use. Reserve inactive values. The build fingerprint is separate.

| Prefix | LIVE and DOCUMENTS build | Added in typed build |
| --- | --- | --- |
| `PK_RC_` | `OK=0` `BAD_ABI=1` `BAD_INPUT=2` `OUT_OF_SPACE=3` `STALE=4` `UNAVAILABLE=5` `BUSY=6` | - |
| `PK_MODE_` | `LIVE=1` `DOCUMENTS=3` | `DEVICE=2` |
| `PK_BATCH_` | `INPUT=1` `UART=2` `WHEEL=3` `PROFILE=4` `DOCUMENT=5` `RESET=6` | - |
| `PK_INPUT_` | `DOWN=1` `MOVE=2` `UP=3` `LOST=4` `TURN=5` `USAGE=6` `POWER=7` | - |
| `PK_QUALITY_` | - | `UNKNOWN=0` `KNOWN=1` `STALE=2` |
| `PK_DELIVERY_` | `SKIPPED=0` `SENT=1` `UNCERTAIN=2` `FAILED=3` `UNCHANGED=4` | - |
| `PK_EFFECT_` | `LOAD_PROFILE=4` `ACTIVATE_BANK=5` `SAVE_PUBLIC=6` `PAIR_REQUEST=7` `OPEN_ASSET=8` `RELEASE_ASSET=9` | `READ=1` `SET=2` `PRESS=3` and in queued DEVICE only `REVOKE=10` |
| `PK_PROP_` | `POWER=1` `INPUT=2` `VOLUME=3` `MUTE=4` `AUDIO_MODE=6` `LOUDNESS=7` `COMPRESSION=8` `DYNAMIC_EQ=9` `DYNAMIC_VOLUME=10` `KEY=12` | `CODEC=5` `ROUTE=11` `IR=13` `LIGHT_SCENE=14` `OUTLET=15` `PLAYBACK=16` `APP=17` `TV_INPUT=18` `CAPABILITIES=19` `CONNECTIVITY=20` |
| `PK_SINK_` | `PANEL=1` `WEB=2` | - |
| `PK_OP_` | `BOX=1` `ARC=2` `TEXT=3` `IMAGE=4` `THUMB=5` `LIST=6` | - |
| `PK_REPLY_` | `PIXELS=1` `INPUT=2` `METADATA=4` | - |
| `PK_CONST_` | `NO_REF=65535` `NO_EDGE=4294967295` | - |

## Session and lifetimes

1. Call `pk_query` with the compiled fingerprint. On a mismatch leave the limits untouched. Check state bytes and alignment, input and effect maxima and the profile's other bounded capacities. Allocate a stationary aligned region with the correct deallocator. Successful `pk_init` creates one owner, a new session incarnation and a nonzero config generation. No drop after failed init. Use an empty INPUT step to obtain initial revisions.
2. A callback or ISR queues primitive input only. The session is single-owner and non-reentrant. Validate provenance obligations, lengths, UTF-8, time, generation and availability before mutation. Reserve the complete output or fail without consuming any input. Separate lifecycle/receipt batches from potentially stale touches. Apply invalidations before deliveries, observations, gestures and due deadlines.
3. One successful `pk_step` commits once. The input survives the call only. Reply arrays, jobs, metadata and their bytes are borrowed until the next attempted step or drop. Copy pending work and every referenced byte before handing it to a worker. A read-only `pk_frame` cannot mutate or invalidate a borrowed reply. A session cannot be re-entered from a device, display callback or the receiver query.
4. For a live frame or preview job pass a frame ID, sink and four disjoint caller-owned buffers. On insufficient space report all required counts, copy no prefix and retry only `pk_frame` for the same valid revision. Never replay an input or effect to obtain storage. Preserve the previous complete display and disable stale interaction on failure.
5. Publish the plan and corresponding interaction revision coherently. A command can be handed off before the matching pixels are visible. Keep acceptance, display submission, panel visibility and device confirmation separate. Pin plans, asset revisions and all dependent bytes until their final LVGL, worker and transfer readers retire. Hold no display lock across slow I/O. Quiesce queues, detach callbacks, drain readers, call `pk_drop` exactly once and release storage through its original allocator.
6. Check non-overlap, alignment, valid lifetime, element count versus capacity, checked size conversions, `count * size <= isize::MAX` and `first <= length && count <= length - first`. Handle an empty array before forming a Rust slice. Permit null only for documented absent or empty fields. Numeric checks cannot establish allocation provenance. Confine unsafe code to the generated and audited boundary.

| Status | Required action |
| --- | --- |
| OK | Consume one committed response. A valid document request may report structured user errors. |
| BAD_ABI | Refuse startup and regenerate or rebuild both sides. |
| BAD_INPUT | Reject the whole malformed input. No partial dispatch. |
| OUT_OF_SPACE | No init or step commit. Read only required counts for a short frame. Cancel and resynchronize after event loss. |
| STALE | Discard the obsolete operation, contact, generation or frame. Preserve unrelated receipts. |
| UNAVAILABLE | Report the missing service or unsupported mode. No silent substitute transport. |
| BUSY | Defer at the owner. Concurrent session calls remain invalid. |

### Activity and clocks

Use monotonic `u64` milliseconds and an absolute `next_ms` or `UINT64_MAX` for none. Reject future capture times. Resynchronize after a clock discontinuity. Scope IDs to the current incarnation and renew before reuse or wrap. Preserve signed detent direction, event order, normalized key usage and power transitions. Track one active touch initially. An interrupt semaphore can collapse multiple edges before software sees them. A downstream queue cannot recover those samples.

| Identity | Changes when |
| --- | --- |
| `config` | A complete validated replacement becomes active. Cancel dependent lookups, permissions and gestures. |
| `view` and `contact` | Control targets, bindings or routing change, or the source disconnects. Down/move/up/lost refer to the same contact and original view. |
| `frame` and asset revision | Pixels change or a different drawing is selected, including clock progress under the same control map. Pin assets by ID and revision. |
| `source` and `operation` | A host-pinned route/peer/control snapshot or a dispatch is created. Match both on receipt. Account for session identity at process boundaries. |

Use separate PIXELS, INPUT and METADATA flags. A changed action under an identical label can require INPUT alone. Clock progress can require PIXELS alone. An offscreen diagnostic can require METADATA alone. The native firmware host must independently check the current guard at dispatch. A reference fixture cannot grant authority. Avoid loss of ID precision in browser numbers.

| Batch | Behavior |
| --- | --- |
| INPUT | Ordered DOWN, MOVE, UP, LOST, TURN, USAGE and POWER, or a tick. DEVICE can also deliver samples and receipts. |
| UART | Historical LIVE fixture with `+` chunk acknowledgements, `=` termination and 128 KiB admission limit. Disable the product command exchange. The independent network test UART carries packets. |
| WHEEL | Validate a complete candidate before replacement. Keep the old configuration on failure. |
| PROFILE | Match an outstanding lookup, map bytes, reviewed dimensions and revision. Keep actual drawing native. |
| DOCUMENT | Isolated versioned operation on public input. No access to live effects. |
| RESET | Revoke the affected session or transport, cancel pending authority and require new evidence. A factory erase is separate. |

## Behavioral contract

Use synthetic examples for the policy, product and worker tasks through RUST-29. Compare inputs, ordered work and reasons, including the decisions to wait, refuse, cancel or do nothing. Keep one production owner for each decision. Make comparison runs incapable of sending an extra command.

### One downward turn

Start with a supported, powered, known source at -40.0 dB, unmuted, and an approved -30.0 dB ceiling. Capture one negative detent. Keep the source and ceiling stable until the matching read. The current C++ level decision hands the following action to the in-process room owner. Keep it inside the firmware during the trial.

```json

{"action":{"device":"denon","key":"volume","db":-40.5,"ceiling_db":-30.0}}
```

| Stage | Current firmware C++ | Proposed Rust DEVICE with native workers |
| --- | --- | --- |
| Observe | Public receiver facts on the existing exchange | VOLUME -80 and matching power, mute, source, capability and limit |
| Decide | Drain local steps before consuming the request. Return one JSON action and the display jobs. | TURN -1, then one SET with value -81, ceiling -60, source, operation and latest dispatch time |
| Execute | Native worker checks the original displayed zone and guards immediately before I/O. | Same native driver and final checks, with an operation and deadline bound to the originating request. |
| Confirm | Return `level_result` and readings. Match the requested level and mute on the original source. | Match the receipt and a fresh post-send sample. Require the same source and applicable guards. |
| Slow response | Permit up to two extra `level_read` requests for an unchanged level. Stop on blocked, lost, superseded or expired work. | Reconcile an uncertain operation from fresh state. Do not send another turn. |

Keep [volume limits and deadlines](../rust/libs/confirmed-volume/src/lib.rs) independent of the screen. Collect raw turns for 75 ms. Accept an already completed batch without a second wait. Respect the 3 dB adjustment cap, supported increments, 1,200 ms pending timeout and 3,000 ms age limit. Disable on an invalid limit. A dark-screen turn holds the relative change until a suitable read starts after wake. Confirm a required level reduction before unmuting. Test exactly before, at and after each threshold, including reversal and wrap/discontinuity handling.

Keep a requested level visibly distinct from an observed level. Clear pending turns on disconnect, standby, missing facts, changed source or limit, denied delivery or uncertainty. Never let a paint error retry a successful step. A delayed screen or viewer must not hold up a valid action. Preserve the behavior of the surveyed level exchange (`modules/live_room/volume_control.cpp`) including its stop reasons.

### Replacement and permissions

| Case | Required result |
| --- | --- |
| Poll began before a write and completed after it | Use start time for ordering. Keep receipt time and elapsed stability separate. A late reply alone cannot confirm the new goal. |
| Scene A, then B, then A again | Give each replacement a fresh generation. Supersede the old work and preserve required waits for outstanding delivery. Avoid cycling shared outlets. Compare both the simulation tick and live poll/dispatched paths. |
| Required and optional switches, linked TV, settle, shutdown | Track every configured guard and both required off confirmations. Missing data cannot authorize power removal. Test expired readings at the sequencer's 5,000 ms boundary and changes while a read is in flight. |
| Receiver adjustment after routing | Only `Phase::send` allows dispatch. A lead or settle phase may mention a command. Call the audio decision only after prerequisites pass with no outstanding write. |
| Compression, unknown input format or changed source | Re-evaluate availability against current input, codec, mode and signal. Allow a retryable absolute goal only within its existing time and attempt budget. An identical goal does not renew the budget. |
| One-shot navigation, shortcut, lighting, media, IR or handset key | Check capabilities and route before dispatch. Distinguish unavailable before an attempt from an uncertain result. Never resend or switch transports after possible delivery. Release a held key on its original link. |
| Changed target during contact | Reject the stale release even if the label is unchanged. Preserve valid contact across a clock-only repaint. Block taps through banners and overlays. Test takeover, drag out and back, local-only controls and lost capture. |

Move [`Sequence::pollWithAudio`](../rust/app/policy/src/scene.rs) and `SceneRun::nextAudio` (`modules/room_sim/scenes/scene_run.cpp`) together. The latter can start a timer, select a branch and consume a rule. Speculative execution changes behavior. If a temporary split is unavoidable, resume the same poll with an opaque single-use continuation, the original time and the same remaining budget. Delete the continuation when both sides move.

## Receiver query

Use FFI-05 to replace mechanical conversions around the existing rule owner. `pk_avr_eval` performs no I/O, callback, dispatch or approval. It takes an optional current reading, an optional comparison and zero to 64 options. Without a current reading only recognize names. `PkStr` is 0 to 256 borrowed UTF-8 bytes without embedded NUL. Copy canonical values and reasons at the boundary. Require explicitly stable backing storage or use caller-owned output if names cease to be static.

- Power is standby or on. Represent unknown current state by absence. `has_db` gates signed half-dB. Mute, loudness and dynamic EQ are -1 unknown or 0/1. `signal` gates codec, compression and dynamic volume. Reject non-representable readings or define a reviewed handling rule before enabling the control. Rounding must never weaken a level check.
- Input, sound mode, compression, dynamic volume and menu key take a token. Power, mute, loudness, dynamic EQ and volume use the numeric value and an empty token. Exercise aliases, invalid tokens and controls that remain stored while unavailable.
- Return readability, equality of source and control state, and blocking reason in `PkFacts`. In `PkVerdict`, `known` means recognized. `matched` is -1 unknown, 0 different or 1 equal. An unblocked or recognized option still requires the host's final checks.
- Batch once per changed reading or choice set. Two readings and five options cost `2 * 52 + 5 * (16 + 24) + 20 = 324` fixed bytes on RV32 before strings and C++ temporaries. Profile allocation, exceptions and worst-case choice counts. Never query per glyph or repeated frame.

The isolated Windows trial passed 27 cases with the original rules. Across 31 paired runs of 4,096 menus, median batch speedups were 1.87x for five choices and 3.36x for fifteen. Repeated medians differed. These include conversion and evaluation. The RV32 test was a relocatable link only. Repeat with generated bodies and a final image.

## Drawing and asset contract

Use the current drawing vocabulary (`src/paint.h`) and vector sink (`adapters/display/dial_vectors.cpp`) as the baseline. Call `pk_frame` once per requested projection of a valid revision. Each recorded command is a 4-byte tag and 28-byte union. Four caller-owned buffers carry operations, raw UTF-8, points and image metadata. Use signed coordinates for clipping. Verify every span, dimension, reference, token, angle, child count and color before drawing.

| Draw operation | Meaning |
| --- | --- |
| BOX | Top-left, width, height and radius in pixels. 24-bit RGB fill. Use the no-edge sentinel for no border. A circle is a square box with half-width radius. |
| ARC | Center, radius, thickness, start and end degrees, RGB. Preserve wrapped segments and LVGL angle conventions. |
| TEXT | Center, available width, RGB, raw UTF-8 offset and `u16` byte length. Font is the requested Montserrat pixel-size token, independent of line height. Alignment is 0 left, 1 center, 2 right. Spacing is signed. A valid earlier TEXT index in `after` adds half the earlier raw measured width to x. Use 65535 for no reference. This covers the volume unit offset. Measure, substitute and fit through the same host routines for panel and web. |
| IMAGE | Destination rectangle, opaque asset ID, outline color and index into `info`. The metadata includes the asset revision, point range, pan bounds and knob step. A highlighted polygon uses 3 to 64 vertices. A zero count means no outline. Reject stale revisions and keep the matching raster alive through draw completion. |
| THUMB | Display rectangle, travel, RGB and radius. Webmin uses travel to interpolate a drag. |
| LIST | Rectangle, position, limit and count of consecutive child commands. Current native clips vertically to the row band, restores the parent clip and emits visible rows only. Web projection emits all rows for local dragging. No nested list is needed by the tested pages. |

Emit native list children only for visible and partial rows. The interactive browser needs the full list. Resolve requested font, missing glyphs, spacing, dependent labels and final line heights with the same host routines. Restore parent clipping after the list. Reject malformed child ranges and cyclic or forward text references. Keep stroke extents and effective clips for damage calculations.

| Isolated fixture | Panel / web operations | Panel / web bytes on RV32 |
| --- | ---: | ---: |
| Home | 84 / 84 | 2,831 / 2,831 |
| Settings with 13 rows | 23 / 51 | 880 / 1,926 |
| Mid-scroll Settings | 28 / 51 | 1,046 / 1,926 |
| Pressed handset key | 10 / 10 | 447 / 447 |
| Synthetic 128-row stress | 24 / 392 | 966 / 15,965 |

Size each slot as `48 + 32 * ops + text_bytes + 8 * points + 32 * info` on RV32 before allocator overhead. A 96-op, 512-byte text, 64-point, one-image slot costs 4,176 bytes. Two slots cost 8,352 bytes. Two 96-element arrays of 16-byte bounds add 3,072. Budget fitted text, glyph data, cache and web output separately. The stress case needs a different web limit. Reuse a bounded scratch slot per preview job. Reject, resynchronize or retry the read-only projection on overflow. Do not truncate controls or allocate to an unchecked claimed size.

The study replayed 23 native page states through a Rust relay and C++ renderer, with 46 matching pixel projections, 23 matching web command strings and 300 rejected mutations. These used native page geometry and a placeholder raster for the image. A Rust planner, stock SVG, real browser interactions and target buffers require their own comparisons.

Load the public map independently of opening a drawing. Validate role, API support, ID, revision, dimensions, scale, bounds and bindings together. Preserve map reuse for a first key. Keep actual SVG review, bank choice, image source, strip cache and final reader release in the host. Cancel stale work after a replacement or close. A failed drawing must still allow safe navigation out. Protect the visible plan while preparing its successor. Switch the active control map coherently or reject input until the new view is usable.

### Handset layout parity

MOD-09/13 and RUST-10/11 must preserve [the authoring rules](../modules/image_remote/AUTHORING.md), native preparation (`modules/image_remote/artwork.cpp`), USB projection (`hardware/main/usb/handsets.cpp`) and live selection (`hardware/main/room/handsets.cpp`). Use the same reviewed profile and asset ID, tag set, revision and fitted coordinates for image, regions, pointer, key selection, outline, scroll range and editor preview. Browser transforms can animate values from that projection.

1. Freeze the six stock map/SVG pairs and their hashes. The remote work reported 203 buttons and 161 IR references, including 33 uncertain and 40 restricted references with overlap. Recount on input changes. Presence, visibility and authorization are three different questions. Never infer an IR grant from a visible key or a catalog entry.
2. Test missing `hide_tags` (default `["app_shortcut"]`), explicit empty array (all visible), each of the eleven physical tags, multiple overlapping tags and the last-visible-key rule. Use any matching tag. Include custom button changes, invalid tags, duplicate values and a non-stock profile. Exclude the retired boolean from the new format. Leave source SVG and map files untouched.
3. Collapse only fully vacant vertical rows. Offset surviving key groups, labels and polygons together. Keep a partially occupied or overlapping band. Compare derived image size and `viewBox`, bounds, outline, center, edges, holes, min/max scroll and hit/miss at each scale. Include no hidden buttons with excess footer whitespace.
4. Preserve the native footer rules. Require an eligible case and top-level footer with plain, untransformed text, ordered integer y and explicit positive font size. With width W, set `gap = max(1, floor(W / 40))`. Begin at the original button bottom plus three gaps. Each proposed baseline adds its font size to the cursor and must not move down. Advance from that baseline by `ceil(size / 5) + gap`. End with three more gaps. At W = 480, a gap is 12 and the final allowance after descent is 48. Use the fit only when shorter. Preserve the original footer when ineligible, then apply row removal consistently.
5. Replay profile tests (`modules/image_remote/tests/profile_test.cpp`), [database tests](../tests/desktop/remotes/test_database.py), [viewport checks](../tests/desktop/remotes/check_viewport.mjs) and [live remote checks](../tests/standalone/check_remotes.mjs). Recreate the prior reported 116 filter cases from actual inputs and enumerate any additions. Include MR23GN, dense receiver and Panasonic layouts, zoom, first key, reboot, stale revision, hidden/blocked key and an invalid replacement. Compare button IDs and geometry along with renders.
6. Keep XML interpretation and asset validation native initially. Use one prepared list per asset revision. Bind normalized geometry once at open, no per-key FFI calls on movement. If pure layout arithmetic warrants extraction, accept integers and caller-owned regions and return offsets and fitted bounds. Test with a synthetic unrelated panel. No product tags, SVG nodes, storage, device names or IR data in the portable API.

### Wheel and touch parity

The [framebuffer panel](../desktop/firmware/shared/screen.js) and [Webmin SVG knob](../modules/local_admin/web/dial_knob.js) have intentionally different inputs. Maintain both tests. Keep event ownership exclusive and use coordinates at each wheel event even when Chrome preserves an earlier DOM target. A captured pointer must retain its current interaction until release or cancellation.

| Situation | Local emulator display, loopback 18442 | Authenticated live Webmin, loopback 18443 in development |
| --- | --- | --- |
| Face on Home or another static page | Model a touch swipe. The device may ignore it. No encoder pulse, play/pause or shortcut. | Page-aware dial can turn the knob when the view permits it. |
| Face over Settings or a handset | Send the same kind of touch movement. Firmware scrolls or clamps. | Request scrolling only, with immediate visual movement and a single reconciled position. No knob or volume action at the end stop. |
| Bezel | Turn the knob. Check physical direction and visible ring motion. | Turn once by the correct sign. Separately test focus, keyboard and rim drag. |
| Outside controls | Unused non-scrolling window space turns the knob. Preserve normal browser scrolling in the log, short windows and dialogs. | Leave unrelated content with the browser. Preserve zoom and disabled controls. |

Run [check_panel](../tests/standalone/check_panel.mjs) and Webmin interaction tests separately. Assert both positive and zero encoder counts, visible rotation, actual displacement and effects at the peer. Cover a drag that starts and ends on the same shortcut, threshold crossing and reversal, same-label binding replacement, a stationary tap, long contact, loss, pointer crossing the rim between ticks, high-rate trackpad bursts, refresh, stale view and takeover. Preserve the protection in FaceView (`src/face.cpp`) against accidental activation after a swipe. The local host must not query the page to decide how to emulate a wheel event.

## Document service

For RUST-14 through RUST-16, keep one semantic owner for the public wheel, switches, room roles, public profile overrides, scenes, shortcuts, pages, editor and previews. Use a separate DOCUMENTS session with an explicit facts snapshot and a synthetic clock. It has no equipment, bank activation or storage capability. One proposed internal request and response pair follows. Internal version 1 is separate from the wheel file version.

```json
{"v":1,"op":"preview","base":17,"section":"pages","text":"..."}
```

```json
{"v":1,"ok":true,"base":17,"jobs":[{"slot":0,"title":"Home","ordinal":0}]}
```

| Proposed operation | Input | Result |
| --- | --- | --- |
| load | Public file set or combined wheel | Validated configuration, role manifest, diagnostics |
| render | Validated model and template flag | Public per-file text |
| replace | Base, section and edited text | Public proposal, change list, diagnostics |
| editor | Public wheel and available facts | Editable field definitions and choices |
| preview | Draft, facts, network display subset | Isolated projection jobs |
| profile | Public role, button map and selected overrides | Validated map, geometry and binding diagnostics |
| assets | Candidate map, declared dimensions, revision and host review facts | Consistency check, package manifest and proposed bank generation |
| setup | Approved layout and public logical roles | Maintenance form projection for C++ |
| plan | Public goals, synthetic observations and caller clock | Dry-run trace without I/O |

A `PkJob` contains a frame identity and a metadata slot. Project the matching job before another mutation, retaining a self-contained copy for deferred work. Write the current `commands` or nested previews through a bounded writer. Preserve public names and escaping. Never concatenate unchecked JSON fragments. Keep the output contract of each executable and the internal versioned protocol separate. Generate the mechanical readers and writers, then test each operation's semantics and error location independently.

1. Recount the 23 public wheel file names seen in the study. Allowlist section IDs. Check UTF-8, comments, v4 where applicable, nesting, duplicate keys, unknown fields, escaped strings, exact types, calibration, localized text and references. Test the 8,192-byte per-file and 16,384-byte combined limits on input and after default expansion and normalization. Verify export and reload.
2. Exercise a leading BOM, a duplicate required key, positional array, object-encoded enum, `+1`, `01`, `.5`, `1.`, trailing NUL with extra bytes and malformed multi-byte characters. The study's C++ tree, allocated Rust and bounded Rust decoders disagreed on these shapes in a small probe. Preserve the actual wheel reader's behavior, including duplicate rejection. Record a fixture for each agreed result before relying on parser defaults.
3. Cover missing scenes, guard conflicts, codec branches, invalid map geometry, stale revision, calibration, missing artwork, shortcuts, previews during a live scene and unapproved private fields. Keep credentials, private assignments, raw IR, network management and approval records with the privileged host. Expose only the reviewed public subset to `puck_usb` and the editor.
4. Review the exact proposal, base revision, asset generation and host approval. Recheck them before any persistence. Use existing staging and recovery. Inject failure at each record and bank transition, reboot and validate the active combination. Keep repair, approved restore and stock reset distinct from ordinary replacement. Exercise recovery with the application disabled.

## Standalone device host

The shared firmware has expanded beyond [CORE-18](done.md#windows-and-p4-firmware). RUST-18 repeats the live volume path with Rust. RUST-19 qualifies the other current mappings. Keep a single sender for each device. Define an immutable registry of public roles and capabilities per generation. Map opaque subjects and approved action IDs to private destinations only in the native host. No arbitrary endpoint or command text.

The two rows below show the original serialized DEVICE change to the [baseline records](#record-inventory). The product proposal additionally applies the [queued changes](#queued-device-interface) to `PkSample`, `PkEffect` and `PkReceipt`. Use a single generated definition and fingerprint for the entire image.

| C type | Bytes | Fields in declaration order |
| --- | ---: | --- |
| `PkSample` | 40 / 40 | `u64 started_ms, source` / `u32 subject` / `u16 property, quality` / `i32 value` / `PkSpan extra` |
| `PkBatch` | 48 / 80 | `u64 now_ms` / `u32 kind, config` / `in*PkInput inputs` / `u32 input_count` / `in*PkSample samples` / `u32 sample_count` / `in*PkReceipt receipts` / `u32 receipt_count` / `in*u8 data` / `u32 bytes` |

Use poll start to order observations, worker receipt for arrival and batch time for processing. Match the original operation even if several completions arrive together. Mark quality UNKNOWN, KNOWN or STALE. Missing data cannot stand for false, zero or off. Require complete guard sets for the expected source. Allow independent device polls. Keep one active request per constrained connection until its protocol and implementation support safe overlap.

| Property | Agreed payload and direction |
| --- | --- |
| POWER, MUTE, LOUDNESS, DYNAMIC_EQ, OUTLET | KNOWN 0 or 1. READ or absolute SET where the configured device supports it. |
| INPUT, AUDIO_MODE, COMPRESSION, DYNAMIC_VOLUME | Canonical registry token for a supported value. Receiver labels and aliases are normalized using the pure bridge. Missing signal details stay unknown. |
| VOLUME | Signed half-dB units. The SET ceiling is in the same unit. Negative 81 means -40.5 dB. Validate a fresh matching state, the approved ceiling and device range at dispatch. |
| CODEC | Observation of input format. Optional diagnostic sidecar for sample rate, channels, HDMI and HDR data. Never infer it from the listening mode. |
| ROUTE, APP, TV_INPUT | A bound destination, application or case-sensitive TV port. An active app differs from absent feedback. Observed TV input is separate from permission for an explicit user selection. |
| KEY, IR, LIGHT_SCENE | A one-shot action ID scoped to the subject. Its guard, endpoint, group and command come from the validated registry. No arbitrary URL or secret. An uncertain response disallows automatic repeat or fallback. |
| PLAYBACK | The initial 0 paused or 1 playing draft used a 16-byte little-endian position and duration in milliseconds. It cannot describe Cast faithfully. Before enabling it, specify a versioned payload for watch identity, absent state, buffering, pause, live stream, position validity, duration validity and time anchor. Test expiry and app changes in RUST-25. |
| CAPABILITIES, CONNECTIVITY | Versioned available controls or connection health. Clearing a connection invalidates associated handles. New discovery methods may need a separate metadata schema. |

For rare structured payloads use a documented schema version with per-kind lengths and exact fields. For frequent numbers use typed fields. `extra` is a range into the respective input or reply byte arena. Reject unexpected bytes for kinds with no payload. The presence of a byte span does not make a new shared format free. In particular a complete production implementation still needs the capability, source-guard, diagnostic, error and bank manifests and their negative test corpora.

| Effect kind | Native owner |
| --- | --- |
| REVOKE | In the queued draft, invalidate the pending operation and release capacity exactly once. Never infer that an in-flight command was undone. |
| READ | Targeted fresh observation. Keep expected identity and original poll start through completion. |
| SET | Absolute goal. Check source and preconditions immediately before performing I/O. Confirmation and permitted retries are decided in Rust under the per-device policy. |
| PRESS | Single attempt, including keys and scene triggers. No fallback after uncertain delivery. |
| LOAD_PROFILE | Return public hit-map bytes and revision without opening the drawing. |
| OPEN_ASSET, RELEASE_ASSET | Pin or retire a native picture handle by ID and revision. Release only after the last renderer reference. |
| SAVE_PUBLIC | Save a validated public section or approved proposal. Keep approval identity, secrets and durable storage in the host. |
| ACTIVATE_BANK | Commit an already reviewed staged public record and asset generation through the existing recovery mechanism. Preserve the known-good combination on interruption. A stock reset is a distinct reviewed mode. |
| PAIR_REQUEST | Ask the privileged host for discovery, confirmation or pairing using a bounded opaque selection. Return only a sanitized outcome. |

A queued receipt echoes operation and source and records when the worker received the outcome. SKIPPED means no dispatch, SENT means transport acknowledgement only, UNCERTAIN means it might have happened, FAILED is a definitive failure and UNCHANGED records an already-satisfied request. Additional detail is by versioned, operation-specific span. A confirmed fresh observation is distinct from a receipt. Old-source, cross-config, duplicate and out-of-order receipts cannot resurrect authority. Give each irrevocable request an idempotency entry and serialize delivery. If the process fails after sending, reconcile from reads or explicit user action. This interface cannot prove exactly-once delivery to a remote device.

### Native qualification sequence

Use these commands to repeat the integrated checks. Work in the matching configured environment at the project root. Use independent outputs and temporary test profiles. Coordinate the build mutex, ports and test flash before an emulator run. The default live launcher can operate real equipment. Use the isolated test entry points below, never a live room as an automatic test target.

| Stage | Entry point | Evidence |
| --- | --- | --- |
| Fast host | `python -B -m unittest discover -s tests/tools -p test_bench.py` and `python tools/bench.py --save build/before.json` | Fixed-case comparison tests and saved raw samples. Use `--build PATH` for an isolated native configuration. Repeat with `--compare` after each change. |
| Native regression | `.\run.ps1 -Test` and the configured CTest targets, then `.\run.ps1 -TestAll` with all pinned environments available | Rebuild and test affected C++ consumers, factory generation, controller and editor. Check the normal app separately from plan-only and core-only. Record skipped optional dependencies. |
| Rust | From `rust/` run `cargo test --workspace --locked --offline`, `cargo build --workspace --locked --offline --release --target riscv32imafc-unknown-none-elf` and `python -B check.py`. See [pins and additional commands](../rust/README.md). | Check the host and freestanding builds, extraction, ABI generation and both target layouts. |
| Standalone P4 | `.\desktop\firmware\build.ps1 -LiveRoom -Check` | [Standalone suite](../desktop/firmware/tests/standalone.py) starts independent peer checks. The Windows-only host check and virtual peripherals are development evidence. |
| Update rehearsal | `.\desktop\firmware\build.ps1 -Ota -Check` | [Signed update tests](../desktop/firmware/tests/updates/). Keep their result and feature set separate from active room operation. |
| Board offline | `python -B -m hardware.release.tests.check_release` plus the [release rehearsal](../hardware/release/README.md) in its configured environment | Record final release link, package validation, exact sizes and applicable recovery tests. Use disposable approved test keys. No signing material in fixtures or public output. |
| Source and backlog | `.\lint-all.ps1 -Check` and `python tools/backlog.py --check` | Check source format, docs, tests and counts. Update the bookkeeping after recording actual verification. |
| Physical | CORE-19, TV-04, SHIELD-02 and the applicable board, room and firmware tasks | Record actual connections, permitted actions, equipment identity, observed result, missing tests and physical latency. Hardware or installed services are unnecessary for RUST-29. |

The survey thread reported 68 native tests and 12 standalone checks including the panel at its latest wheel checkpoint. Earlier release and update work reported 14 release tests and 22 update checks. These are dated reference counts, not acceptance quotas. Discover the suite from the current manifests, record names and rerun the matching profiles. This study reran the new host benchmark and its comparison tests independently.

| Existing scripts in [tests/standalone](../tests/standalone/) | Add to the paired runs |
| --- | --- |
| `check_receiver`, `check_room` | Guarded receiver step, delayed read, disconnect, suppression of a second write, LG Up once at the external peer and response while HA is stalled. |
| `check_scenes`, `check_assistant` | Sub-scene, standby dependency, replacement, ambiguous delivery, cancellation during a check, retained settings and safe degraded mode. |
| `check_access`, `check_discovery`, `check_shield` | Local-only reveal, owner transfer and logout, approval timeout, device replacement, correct app and held-key handoff. |
| `check_panel`, `check_remotes` | Distinct wheel contracts, same-button swipe, zoom and fitted polygons, hidden buttons, mappings and denied actions. |
| `check_editor`, `check_usb` | Preview isolation, conflict, approved public import, invalid data, settings restart and recovery. |
| `check_host` on Windows | Emulator launch and restart semantics, local and phone surfaces, updated source selection, profile handling and no dependency on a PC room service. |

### Installation and recovery

Keep a small artifact set for each profile. Label source/build hashes, features, toolchain, dependency locks, firmware and schema identifiers, memory report, asset generation, test outputs, failures and recovery coverage. Keep only redacted facts. Never copy the user's protected flash, Wi-Fi, Webmin password, HA token or equipment pairings into a test.

| Trial | Before and after evidence |
| --- | --- |
| Watcher inputs | [watch.mjs](../desktop/firmware/host/watch.mjs) includes Rust sources, Cargo manifests and lockfile, build scripts and generator inputs. Run [the watcher test](../tests/migration/watch.mjs). Keep outputs, nested Cargo targets, caches and fixtures out. Check add, delete and rename. Keep the existing interlock and single reload of a changed image. A byte-identical image preserves uptime. A failed build leaves the last good image running. |
| Fresh setup | Start a disposable empty profile, provision a test network, reveal locally, sign in on a phone-sized client, select authorized synthetic peers, choose a limit and save. Restart. Public files and paired settings survive. The old browser session does not. |
| First shortcut save | Use [the update regression](../desktop/firmware/tests/updates/check_shortcut_menu.mjs). Change the factory screen timeout from 60 to 120 seconds, then save the first keyboard shortcut. Confirm both after reboot. Avoid reconstructing the whole scene and page graph just to read display settings. Measure stack at this boundary. Exercise the live save separately. |
| Public editing | Preview and discard, submit an obsolete base from another tab, apply a reviewed proposal, reload and compare the exact public files. Preserve independent pending controls and private state. Reopen the editor after conflict. |
| Restore defaults | Cancel once. Confirm locally. Restore the public wheel, stock remotes and unset ceiling, preserving the generated password, Wi-Fi and pairings. Verify there is no level change before a new ceiling is approved. |
| USB and recovery | Rehearse malformed public files, denied approval, wrong bank, interruption before and after activation, stale profile and recovery of the last approved combination. Check access to independent native recovery when the session fails. |
| Update | Separate the source watcher, signed OTA rehearsal and release packaging. Check image identity, rejection, power loss, rollback and recovery in their supported profiles. The live dashboard lacks upload today. FW-04 owns that work. Repeat on an image containing Rust when supported. |

A clean pre-release change updates readers, writers, tests, examples and build scripts together. Do not add old-format readers, aliases, importers or dual passwords. If storage must change, start in a fresh location, explain reset or pairing and leave original data untouched.

## Responsiveness

PERF-07 through PERF-17 share these proposed targets. [PERF-18](benchmarks.md) supplies a small host comparison on every change. Prefer prompt local feedback and a correct command over an intermediate browser picture. The figures below are design and measurement goals. The study used desktop LVGL, offline browsers, existing firmware reports and timing models. It established no measured puck or LAN rate.

| Interaction | Proposed release evidence |
| --- | --- |
| Awake touch or detent | Physical contact or step to first visible local change p50 <= 33 ms and p95 <= 50 ms. Measure release and cancellation separately at p95 <= 50 ms. |
| Continuous warm motion | Fresh intended position on at least 95% of eligible scans, about 57-60 fresh frames/s. Aim for p95 gaps within one scan plus instrument tolerance and p99 within two scans. Include consecutive misses and worst gap. |
| Cold opening or sustained cache misses | Report opening time separately. Keep an immediate local cue and working exit. Aim for 30 useful updates/s during sustained misses, no gap over 67 ms and rapid return to the warm rate. |
| Webmin on a good LAN | During visible motion, 10-15 fresh views/s and p95 <= 150 ms from an available change to that revision or a newer one painted. After idle, first update within 350 ms. Local browser feedback p95 <= 33 ms. |
| One stalled viewer | Increase local p95 by at most 5 ms and reduce fresh scans by at most two percentage points while meeting absolute local goals. No missed release, unintended action, stale target or hidden permission change. |

Drive a path with a real change at every eligible scan. Report sensor sample rate and skipped inputs separately. Repeated pixels receive no credit. Track wake-to-ready, physical touch-to-light, command handoff, acknowledgement and confirmed readback separately. Keep local feedback independent of the 75 ms volume batch, long device calls and periodic state refresh.

### Comparison order

1. Freeze the current C++ baseline and its revision. Include handset redraw, map reuse, browser highlight and scrolling. Trace the room tick (`hardware/main/room/room.cpp`) and dial exchange (`modules/live_room/dial.cpp`). Separate local and network clocks. Exclude emulator scan time when attributing firmware work.
2. Improve current C++ with independent input timing, immediate edge feedback and known local damage rectangles. These improvements can ship independently. Use the same layout, equipment fixtures and artwork. Separate acceleration, network and cache changes.
3. Record the proposed plan in C++ and replay it natively. Measure plan creation, fitting, damage, band skipping, memory and publication. Compare full redraw, replay without culling and calculated areas.
4. Change only the planner to Rust, keeping the presenter, storage limits, renderer flags, clocks, artwork, build profile and test interactions fixed. Compare identical command outcomes, projections, stack, allocations, copies, draw work and latency. Investigate any new missed scan before expanding the migration.

The captured [board](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) configuration uses 466 x 466 RGB565. A 16 MHz pixel clock divided by 534 clocks per line and 500 lines per scan gives 59.93 Hz, or 16.6875 ms. Verify the clock and real scan behavior. Start with 2 ms for owner and plan, 8 ms for drawing, 3 ms for copy and submission and about 3.7 ms in reserve. Sampling can overlap. Scanout and sensor delay are separate. Measure the end-to-end distribution directly.

### Touch and frame scheduling

The captured LVGL 9.5 configuration uses a 33 ms default for both timers. A CST9217 interrupt wakes a binary semaphore before the I2C read. An occupied owner can miss transitions even if the interrupt arrives. Check sensor reports, read latency, [timer periods](https://lvgl.io/docs/open/9.5/main-modules/timer.html), handler blocking and [refresh work](https://lvgl.io/docs/open/9.5/main-modules/display/refreshing.html) independently.

| Read / draw period | Idle press to flush p95 | Busy press to flush p95 | Changed flushes in six seconds |
| --- | ---: | ---: | ---: |
| 33 / 33 ms | 31 ms | 39 ms | 181 |
| 33 / 16 ms | 31 ms | 41 ms | 181 |
| 8 / 33 ms | 7 ms | 35 ms | 181-182 |
| 8 / 16 ms | 7 ms | 18 ms | 375 |
| 8 / 16 ms with edge priority | 7 ms | 7 ms | 375 |
| 4 / 16 ms with edge priority | 3 ms | 3 ms | 375 |

These were virtual-clock results with zero simulated compute cost and a 40 x 40 marker, including 96 ms holds. In a separate busy stress case the 33/33 reader missed 312 of 792 brief 20 ms signals. At 8/33 it saw every signal but 312 never reached the flush as a changed marker. At 8/16 with edge priority all did. A flush may still miss physical presentation.

- Set the individual input and display timers in the native owner after registration. Try 8 ms reads and 16 ms drawing first. Mark the normal refresh timer ready after a changed down or up region when a writable buffer exists. Pace ordinary motion to available scans. If blocked, drain inputs and preserve the next eligible feedback. A valid brief tap can get a one-scan visual cue without prolonging the action. Cancel promptly on invalidation.
- A pending full picture adds latency. With 8 ms of assumed extra work, uniform scan phase and a mid-screen target, the 8/16 edge model gave 36.9 ms p95. One older queued picture raised it to 53.5 ms. Supersede only unsent intermediate pictures. If no slot is free, remember the newest dirty revision and regenerate when safe. Protect required replies, receipts and committed effects separately.
- Preserve down, up, lost, detents, reversal, local takeover, wake and every crossing of the 10 px drag threshold. Coalesce only compatible moves after recording their consequences. A drag that returns to the start remains a drag. On loss, cancel and resynchronize. Try bounded task notification and timestamped capture if required. Keep LVGL and bus access out of the interrupt. Measure idle current and first press after sleep before reducing the idle rate.

### Redraw and artwork

Compare the last committed scene with the proposed one, including skipped states. Union old and new bounds. Cover stroke ends, antialiasing, glyph overhang, thickness, clip ancestors, thumbs, removed elements and labels positioned relative to other text. Compare values and referenced bytes. Repaint intersecting layers in order and clip to each band. Cache fits by content, font revision, style, width and spacing. Cap storage. Use a full redraw when geometry, theme or revision is ambiguous or fragmentation wins.

The half-dB Home example changed 1,104 pixels. The in-memory test reduced work from 217,156 to 13,632 pixels, ten flushes to one and 140 fits to three. The study compared 3,000 timed updates and 4,696 additional transitions with matching RGB565 results. Desktop timings varied by more than 2x across builds. Repeat with real pages and artwork, including a fixed header over a moving list and a notice disappearing over a key.

Keep the existing strip cache (`hardware/main/remote_drawing.cpp`) as the control. Five 466 x 128 RGB565 strips use 582.5 KiB before ARGB scratch. A sixth costs 116.5 KiB. The current viewport key changes on horizontal origin or scale. For vertical movement compare one safe strip ahead at 8, 32 and 80 px per scan. Measure useful lead and wasted work on reversal. If all five sources are pinned, defer. At 1x, 1.5x and 2x compare wider strips or source-space tiles for sustained sideways misses. Test seams, labels, mixed directions, hit alignment, revision changes, interrupted preparation and release.

Keep compact SVG in flash. One 434,312-byte full raster exceeds the present 256 KiB remote partition with two 128 KiB banks. Check compression, decode cost and recovery before storing any alternative. Keep header, feedback, notice and thumb out of the cached art. Use private scratch for background preparation or run bounded pieces on the owner. Retain direct rendering on pressure. Drop speculative work before blocking input or displacing a visible source.

### Webmin transport

Start from the **live** firmware server (`hardware/main/room/web.cpp`), API (`hardware/main/room/reports.cpp`), [dashboard](../modules/local_admin/room/room.js), [live dial](../modules/local_admin/room/live.js) and [SVG controls](../modules/local_admin/web/dial_svg.js). The update exercise has a separate portal. Its conditional fetch behavior provides a comparison only.

**Current path.** The visible dashboard requests `/api/state`, then schedules the next poll after 1,500 ms while watching or 4,000 ms otherwise. Its timer, active input responses, editor requests and dedicated remote view are different paths. Even with zero request time, this periodic poll alone supplies at most 0.67 or 0.25 full responses/s. Do not raise the full-state rate to 12.5 Hz. The server already builds state with the current frame, public output, equipment summaries, theme, handset details and authorized setup information. Scene history is fetched separately.

Dial::show (`modules/live_room/dial.cpp`) builds `liveVectors` to compare the new picture, sometimes syncing controls with unchanged pixels. `exchange` parses those commands for the reply. `Room::render` filters the result and maintains the public frame. `Room::observe` can also advance version. `Room::api` and `tick` serialize under `owner`. A shorter display lock alone cannot eliminate time spent waiting on that owner. First time these steps with the browser closed and during state reads, edits and a slow viewer.

**Proposed implementation order.**

1. PERF-11. Track local damage and control identity apart from encoding. Keep native gestures, local-only cards and command dispatch independent of HTTP. With no viewers or drafts, do no view-only JSON dump or parse. Cache at most one immutable, redacted latest projection per required scope. Pin a revision until copying completes. Publish immediately on a change, without a second 80 ms timer.
2. PERF-12. Add an authenticated `GET /api/dial`. Use existing cookie, `X-Puck: 1`, dashboard build check, method restrictions and HTTPS. On login, no retained view or invalidated session, request a full authorized snapshot. Scope any conditional validator to boot, authorized view, public revision and active assets. Authenticate before answering unchanged. Compare a compact `If-None-Match`/304 response to a revision-only reply if the existing JS response helper makes 304 handling expensive. Use private non-stored responses and keep validators in memory. Drop on hidden logout or reconnect. Never put credentials, tokens or session cookies inside a revision.
3. Keep `GET /api/state` for discovery, setup, summaries and deliberate refresh. Reuse the same public dial projection in full responses. On a changed view return only current page, fitted commands or asset reference, row/position, relevant public feedback and generation fields. A normal dial refresh needs no discovery list, private address, editor draft, full output history or device poll. Fetch a changed SVG once by asset revision. Keep the separate interactive remote and its position persistence.
4. Preserve `POST /api/input` and existing validation. Currently the form includes the displayed decimal `version` and, for handset requests, the saved `revision`. Stale targets or active local touch conflict, and setup authorization applies separately. A reply includes `inputVersion`. First retain the existing response while checking freshness. Then return a compact acknowledgement to interactive callers once all consumers and tests change together. Retain setup form actions. Do not depend on the picture arriving before the receipt. A 409 cancels or refreshes, never repeats a key.
5. In [the JS owner](../modules/local_admin/room/live.js), update the browser immediately on a press or movement and transform existing SVG/list content on animation frames. Send versioned completed input. Keep receipt order and snapshot order independent. Retain unapplied motion while an earlier request completes. Acknowledge the consumed prefix once and rebase the remainder to the returned position. A substituted target, revoked session or local takeover cancels it. Avoid another simultaneous key. A clock-only repaint can preserve a held contact.
6. Try one read in flight with starts every 80 ms while visible and changing. Refresh promptly after acceptance. Slow down after quiet periods while still meeting the first-update target. Stop fast reads when hidden, cancel outstanding work on loss and re-fetch on resume. A reader too slow to keep up skips obsolete pictures. Keep ordered receipts and required release/cancellation delivery intact.

| Revision or fact | Advance for | Do not change just for |
| --- | --- | --- |
| Boot and authorized scope | Restart, login replacement, grant or revoke, takeover | A background timer |
| Input version | Meaning, geometry, eligibility, target or controls under the pointer | Repainting identical controls, a cosmetic clock update |
| Paint revision | First or changed public pixels, commands, layout or visible feedback | A hidden change with no drawing impact |
| Asset revision | Filter, geometry, approved image or active bank changes | Another pan of the same asset |
| Public metadata | Non-pixel dashboard status or diagnostics | Every touch sample |

Prefer deterministic counters with a scoped reset. Keep private grants and final authorization checks in the native host even if public controls are unchanged. Reject an old POST after assignment A -> B -> A. Ignore an obsolete GET response arriving after a new view. Do not allow a slower full-state poll to roll the interactive version backward. Recheck at send and revoke on local input. A new page or menu using existing primitives changes no Rust/C++ entry points.

**Acceptance trace.** While a 65 px movement is pending, add another 60 px. In free space the final shift must be 125 px. Repeat with a clamp, reversal, changed filter and dropped response. Check a banner over a button, held press through a clock repaint, key while scrolling, setup revoked mid-flight, two unequal clients, old dashboard build, hidden tab, expired session and restart. Count meaningful changes painted, age, request and response bytes, CPU, TLS work, allocation and outstanding views. Measure time to visible pointer feedback separately from accepted firmware state. Compare one stalled viewer against zero viewers on identical local input.

| Modeled continuous motion at 30 ms round trip | Fresh views/s | p95 wait |
| --- | ---: | ---: |
| 250 ms after each reply | 3.54 | 295.0 ms |
| Starts every 80 ms | 12.50 | 102.2 ms |
| Separate 80 ms publisher and 80 ms reader | 12.50 | 162.4 ms |

Wait ends when the first picture with the change or a newer position appears. Also sample the age of the visible source between updates. The model used 3 ms browser work and a visible 60 Hz tab. At 120 ms round trip the 80 ms trial fell to about 7.8 views/s and 193 ms p95. Avoid a second publication timer. Measure actual jitter, TLS, radio load, server stalls and view production.

The desktop Home experiment used 3,292 command bytes and 207.3 us median for the repeated JSON work versus 65.1 us for a single generation. The 128-row stress array reached 18,469 bytes. The 0.34 us Home Rust relay checked and copied an existing panel plan only. At 12.5 views/s Home commands alone cost about 41 kB/s compared with 5.43 MB/s for full RGB565, before framing, encryption or artwork. A 115,200 baud 8N1 link would need about 286 ms for that Home array alone. Keep real transports distinct in the measurements.

### Touch to device timing

Account for three distinct responses. A user can see a local cue, the target can receive a request and the appliance can visibly act at three different times. Optimize the first two without misreporting the third. The current [prototype comparison](full-remotes.md#button-response-time) timed room input to entry into a PC TV adapter. The medians changed from 384 to 90 ms for local emulated touch and from 212 to 49 ms for LAN gestures, with six and four delivered presses per run respectively. They exclude earlier browser delay, native device networking and the TV's visible response. They cannot be used as the new end-to-end measurement.

**A specific scheduling trial.** The original standalone Denon loop had an 80 ms delay between passes. The room loop (`hardware/main/room/app.cpp`) now delays 20 ms and collects each worker independently. Measure actual elapsed time at the tested revision. Separate LVGL input, Webmin polling and display scanout.

| Ideal owner poll period | Median wait | p95 wait | What to compare |
| --- | ---: | ---: | --- |
| 80 ms | 40.0 ms | 76.0 ms | Historical receiver trial |
| 33 ms | 16.5 ms | 31.3 ms | Cost of coupling owner work to the old refresh period |
| 20 ms | 10.0 ms | 19.0 ms | Current sleep alone, excluding work before the delay |
| 16 ms | 8.0 ms | 15.2 ms | One opportunity near each scan |
| 8 ms | 4.0 ms | 7.6 ms | Frequent check control, including idle cost |

These are phase calculations for a single event arriving uniformly across an ideal period. The offline calculation sampled every microsecond, counting zero through one microsecond short of the period, and used the nearest-rank median and p95. Work time, timer granularity, sensor delay, locks, network transit and scanout are excluded. A loop that sleeps after work can take longer. Instrument actual queue wait. First try an event notification plus the nearest deadline, with a timed fallback for a missed wake. Run the prior timer comparison independently.

**Measure the complete command.** During CORE-18 an emulator run showed a gap of about 260 ms between HTTP headers and a small XML body in emulation. It also saw emulated time advance faster than the external network clock. Retain this regression case. Measure the physical board separately. Keep the 1,200 ms confirmation interval. Separate the first socket write from the last command byte at the peer. Compare the current ESP-IDF client (`modules/denon/src/esp_idf.cpp`) with and without its targeted `TCP_NODELAY` setting in a test build. Verify the pacing in [advanceNetwork](../desktop/firmware/emulator/network.mjs). Log request sizes, connection reuse, packet timing, peer delay, emulator clock ratio and time spent in the virtual link. Repeat with split, delayed and missing bodies. Keep a packet trace synthetic and redacted. A fast header cannot satisfy the command latency check.

**Keep the controller free while the client waits.** Reuse the separate receiver worker. Wake on completion and when input is ready. Do not drive an unchanged dial through full JSON or vector generation just to see whether an action appeared. Respect a busy worker before the controller commits a request. Test a turn during a long poll, an expired preflight and a write whose reply is lost. The current job uses a two-second dispatch deadline. Reconcile it explicitly with the volume controller's 1,200 ms pending interval. A queued operation needs a still-valid authorization when the first bytes leave.

| Trace point | Metric and interpretation |
| --- | --- |
| Contact, pointer or detent, capture, owner wake and first cue | Contact to light on hardware, sensor to owner in firmware, pointer to local paint in Webmin. Measure release separately. |
| Action eligibility and dispatch | Record the deliberate gesture hold or volume collection separately. Record queue and lock wait, preflight start and finish, submission and first write. Preserve down-triggered and release-triggered controls. |
| Firmware socket to external peer | Match operation, endpoint and requested action across traces. Verify device bytes at the peer after it decodes the protocol. Count duplicate, stale and missing requests. Measure packet relay cost separately. No instrumentation field should be added to an actual device protocol. |
| Receipt and observation | Trace peer acknowledgement, observer or readback, arrival at the native worker, Rust processing and visible status. Distinguish sent, accepted, unchanged, uncertain, blocked and confirmed. Record visible appliance response only when directly observed. |
| Viewer | Measure phone event to P4 admission and phone feedback separately from the age of the latest device view. Correlate revisions and frame presentation. A viewer can coalesce pictures. Commands and receipts remain ordered. |

Compare current standalone C++ against the Rust planner and the Rust policy on the same device workers separately. Use the same pre-opened connection, eligible key, peer delays and build settings. Compare cold connection setup on a separate run. Use one clock or calibrate offsets and bound error. Do not subtract unrelated PC, browser, emulated and board clocks. Report every attempt, including busy, cancelled, denied, missing and uncertain cases. Track time to first output and final state separately. Keep the absolute local targets and investigate any extra queued scan or repeated dispatch.

### Combined load matrix

Use RUST-29 for virtual runs and PERF-15 for physical repeats. Compare the same display and socket load in both C++ and mixed builds. Measure one combined firmware profile, with per-client deltas from the same revision. Record both startup peaks and settled cost. Reuse the earlier [board tests](backlog.md#physical-puck), provisioned test profiles and the existing conditional hardware experiments.

| Load change | What must keep working | Record |
| --- | --- | --- |
| Boot with no viewer, then normal connected idle | Dial responds before optional readers settle. No polling storm or Webmin serialization in the no-viewer path. | Ready time, first tap, task wakeups, radio activity, memory after settling and sleep current on hardware |
| Add Denon reads, LG subscription and persistent key socket, Shield connection and HA reads one at a time | A stalled diagnostic yields to input. Preserve fast warm keys, active gestures and guard age. | Open sockets, buffers, stack minima, CPU, queued work and p95 per stage |
| Delayed HA plus direct LG Up, knob and list drag | Direct control and local feedback continue. No protected power-off with missing evidence. | Eligible-to-send delay, missed detents, frames, incomplete guards, canceled and refused requests |
| One phone, two viewers, a slow viewer and a reconnect | Local cue and cancellation remain responsive. Sharing expiry and role changes are visible. | Changed view age, viewer drops, encoded bytes, heap peaks, network task delay and panel penalty |
| Pairing, certificate handshakes and cold SVG at low memory | Keep the current display, stop speculative work, retain cancellation space and deny new work safely if necessary. | Peak internal RAM, largest block, PSRAM, TLS handshake cost, asset scratch, cache churn and failure reasons |
| Link loss, independent device restart and repeated recovery | No old sender returns. Release owned slots, handles and subscriptions. No stuck press. | Reconnect time, callback count, per-task progress, leaked slots and resource growth across repeated cycles |
| Settings save, approved update and interrupted recovery | Preserve update idle checks, known-good data and a local way out. Never start equipment writes as a side effect. | Flash activity, UI stalls, signer and asset compatibility, restart state and minimum working memory |

Bound in-flight requests, pending event bytes, active connections and concurrent handshakes using measured peaks. Compare one-at-a-time connection startup with limited overlap. Prefer the smallest arrangement meeting warm input and recovery targets. Include TLS, lwIP, task stacks, two display plans, framebuffer and strip memory, preview jobs and per-viewer output in a single accounting. Watch for fragmentation even when total free memory appears adequate. Size code and flash placement from this combined image separately.

When overloaded, defer diagnostics and prefetch, skip obsolete viewer pictures and limit new handshakes. Continue to service release, expiry, cancellation, local controls and safety observations. Refuse an unserviceable command explicitly. Do not recover throughput by losing a receipt, recycling a pinned buffer, extending stale evidence or accepting a second write.

### Board protocol

1. Respect BOARD-02 and PERF-01 for the panel, BOARD-03f and ADMIN-03 for applicable networking and administration, and BOARD-03 before load-dependent placement trials. Start with fake readings and effects disabled. Record firmware revision, actual scan clock, sensor rate, LVGL and BSP pins, brightness, CPU and memory settings, build mode, power and load.
2. Use a bounded trace with frame, view, contact and operation IDs on one monotonic clock. Record IRQ, sensor read, owner dequeue, step completion, plan, lock wait and hold, first and last band, submit, VSYNC and release. Record dropped edges, high-water marks, queued scans, misses, allocation peaks, cache fills and bytes moved. Dump afterwards. Compare tracing on and off.
3. Film contact and target together at high speed or correlate a physical contact reference, GPIO and photodiode. Sample top, middle and bottom. A 240 fps camera resolves about 4.2 ms. IRQ-to-light excludes sensor delay. Respect existing [DSI callbacks](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/peripherals/lcd/dsi_lcd.html) and [IDF 6.1 event semantics](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/migration-guides/release-6.x/6.1/peripherals.html). `on_vsync` is timing and `on_frame_buf_complete` concerns reuse. Neither measures light. Calibrate browser and puck clocks or film both ends.
4. Repeat wake, tap, hold, lost contact, fast reversal, three detents, interrupted scroll, changed target, 80 px alternating and forward swipes, zoom, horizontal pan, cold and warm handsets. Compare no viewer, one active, one stalled, reconnect, expired grant, slow device, radio traffic and memory pressure. Include Shield, Denon, LG and Panasonic. Check command counts and pixels after each sequence.
5. Start with three paired runs per condition, alternating order, 200 taps and 30 s of continuous motion per run. Report p50, p95, worst gaps, cold and warm results separately. Accumulate at least 1,000 comparable samples before relying on p99. Show absolute goals, deltas and outliers. Keep the simpler version if gains disappear across repeats.
6. Use traces to select the next trial. For lock stalls shorten non-UI work (PERF-03). For misses test artwork (PERF-04/10). For transfer costs compare 50, 96 and 128 rows at 46,600, 89,472 and 119,296 bytes per buffer, repair copies, alignment, DMA2D and PPA separately (PERF-05). For contention trace the LVGL worker and manager separately before changing affinity (PERF-06). Check watchdogs, idle power, largest free blocks, internal allocation threshold, PSRAM and background progress after each change.

## Memory and flash

[Layout 3](../hardware/partitions.csv) already provides **two 6 MiB application slots**, 6,291,456 bytes each, a 10 MiB update volume and a separate 256 KiB remote partition. Each app must fit one slot. The two capacities cannot be pooled. The early four-MiB study and suggestion to move to paired six-MiB slots are superseded. A partition change is outside this pilot.

| 28 December UTC, existing artifact | Executable bytes | App image bytes | Slot minus this file |
| --- | ---: | ---: | ---: |
| Live at 01:04:57, [saved benchmark](benchmarks/before-rust.json) | 2,615,216 | 4,311,968 | 1,979,488 |
| Live at 01:22:39, after the concurrent panel work | 2,614,902 | 4,311,584 | 1,979,872 |
| Release at 00:01:11 | 2,998,830 | 4,784,128 | 1,507,328 |

These are cached native C++ firmware outputs. The live difference is a build-to-build check of the tool, with other changes in flight. No Rust delta is implied. The final column is arithmetic against the raw app artifact. Qualify actual padding, signatures, metadata, staging, rollback and recovery with release tooling. Do not subtract a size from one profile from another to estimate an individual feature. Record both code and image deltas. A small code change can disappear behind alignment or coincide with changed asset bytes.

1. Compare the same feature set, compiler options and dependency pins with a single selected owner. Keep the linked comparison harness separate. Report mapped flash code and data, internal IRAM/DRAM, BSS, PSRAM, peak stack, allocations, largest free block, cold start and per-contact cost. Start with the quick benchmark. Investigate a flagged increase against the map.
2. Treat allocation and UI delay as separate constraints. Five worker stacks requested at 20 KiB each plus the 40 KiB HTTPS stack already request 140 KiB when those tasks exist. Include optional readers, TLS handshakes, session buffers, task overhead and all other tasks in real measurements. A server body limit of 48 KiB and a 16 KiB draft do not reserve that much memory automatically. Measure simultaneous peak lifetimes and stack minima.
3. Check redundant JSON trees, duplicated parsers, copies of entire readings and unneeded templates or fonts first. Prefer flash-mapped constants, packaged static SVG and cold web assets where suitable. Keep frequently touched state and DMA-capable or interrupt-sensitive data in appropriate memory. Test mapped access cost and cache pressure. Do not move a hot buffer to save code bytes.
4. Keep the five current 466 x 128 RGB565 strips as the comparison, 596,480 bytes of pixel data if all are allocated. Compare one extra strip only for measured miss pressure. Reclaim on close. Check direct fallback when an allocation fails. Avoid adding a full-screen duplicate just for Webmin.
5. Only revisit storage layout after measuring a real signed-image or recovery constraint. Preserve independent update, rollback and repair. A deliberate feature that fits and improves responsiveness can justify an explained size increase.

### Earlier isolated link results

Prior additive volume relinks grew by 4,556 C++ and 7,754 Rust bytes with the original remainder check and by 3,880 and 3,004 with equivalent alternate arithmetic. All landed in the same padded release size. Allocated Rust JSON added 47,038 bytes with link-time optimization versus 79,684 without it. The bounded decoder added 25,560 with different accepted representations. C++ paths ranged from 1,724 for extraction to 30,418 for a new parser specialization. Compare [optimization settings](https://doc.rust-lang.org/cargo/reference/profiles.html#lto), input equivalence and duplicated dependencies before drawing a language conclusion. Keep exception behavior and level safety in all proposed builds.

## Caller inventory

RUST-01 starts a per-consumer register and RUST-17 closes it. A current direct-include scan of 405 first-party application sources and headers found **89 unique crossings over 44 headers**. There were 75 incoming uses from 51 files across 36 headers and 14 outgoing uses from 12 files across eight headers. Count each caller/header pair once. Resolve quoted siblings, unambiguous suffixes and known `media.h`, `volume.h` and `settings.h` paths by actual include context. The count includes non-live application callers. Exclude tests, examples, compiled dependencies, conditional resolution and transitive use. These are planning leads. They do not imply 44 bindings.

Use the candidate module families above with `src/ui` and model headers. Leave native artwork review and drawing outside. Track direct callers, actual build profile, intended replacement, temporary mapping if needed, proof, deletion condition and last include. Re-run both an include scan and a clean link. Review generated callers and tests separately. Update the benchmark driver in the same change as any interface it calls, preserving units, input and outcome checks.

The [implementation review](rust-ownership.md#caller-review) accounts for each header below and the new native consumers.

### Header dispositions

#### Application session - RUST-05 through RUST-13

| Header | Disposition |
| --- | --- |
| `modules/live_room/dial.h` | Convert both Windows comparison and P4 transport to the same opaque session. |
| `modules/room_sim/dial_actions.h` | Keep navigation in Rust. Translate PC button events at the input boundary. |
| `modules/room_sim/home/buttons.h` | Resolve the action inside Rust. Native code sees an operation and a capability ID. |
| `src/output_log.h` | Use redacted structured metadata drained by the host. Keep raw device traces host-side. |
| `src/puck.h` | Eliminate shared Face, Settings and history. Take an input batch and return changed revisions, frames and effects. |
| `src/ui/actions.h` | Resolve application keys internally. Share a small normalized input vocabulary. |
| `src/ui/navigation.h` | Rust resolves a route. Existing HID demonstration retains the transport-specific router. |
| `src/ui/touch.h` | Keep raw touch acquisition in C++. Move tap, drag, cancellation and revision checks into Rust. |

#### Observations and policy - RUST-06 through RUST-08

| Header | Disposition |
| --- | --- |
| `modules/sequencer/sequence.h` | Caller supplies clock, readings and receipts. Keep targets, pending state and phase in Rust. |
| `src/media.h` | Translate playback facts into samples. Calculate elapsed time and route inside Rust. |
| `adapters/denon/signal_json.h` | Rust decodes the live JSON. Direct adapters map optional values and signal fields once. |
| `adapters/player/playback_json.h` | Make clock decoding explicit. Preserve unknown duration, observed time and source loss. |

#### Receiver rules - FFI-05

| Header | Disposition |
| --- | --- |
| `modules/denon/include/denon/avr.h` | Use the pure receiver bridge for comparisons and capability checks. Native transport owns XML and device I/O. |
| `modules/denon/include/denon/controls.h` | Canonicalize only supported commands in the pure bridge. Keep command generation and final guards in C++. |

#### Drawing and input - RUST-09 through RUST-12

| Header | Disposition |
| --- | --- |
| `modules/live_room/remote_panel.h` | Move hit, pan, press and zoom state into the session. Cache image surfaces in C++. |
| `modules/room_sim/scenes/scene_tiles.h` | Resolve tile text and targets during planning. The projector sees arcs and text. |
| `src/ui/content.h` | The theme and geometry drive the planner. Only coordinates, font tokens and colors cross. |
| `src/ui/pages.h` | Plan pages in Rust. C++ interprets the same ordered operations for native and web sinks. |
| `src/ui/radial.h` | Keep layout math and hit testing together. The renderer needs only final absolute coordinates. |
| `src/ui/theme.h` | Bake colors and font identities into each frame. Maintenance UI can read a small public theme document. |
| `adapters/denon/signal_text.h` | Move text composition to Rust. LVGL still owns fitting, metrics and glyph substitution. |
| `adapters/display/dial_vectors.h` | Retain a C++ projection from packed frames to Webmin commands. Join previews by job slot. |
| `src/face.h` | Replace FaceView ownership of gestures by input forwarding, revision checks and frame retention. |
| `src/paint.h` | Keep LVGL calls and glyph measurement native. Make the current drawing abstraction the interpreter. |

#### Asset services - RUST-11 and RUST-16

| Header | Disposition |
| --- | --- |
| `modules/image_remote/schema.h` | Share the validated public schema through a bounded map import. Keep XML review and the approved fitted asset in C++. |
| `modules/image_remote/image_remote.h` | Keep profile and polygon interpretation in Rust. Refer to the drawing by role, numeric handle and revision. |

#### Public documents - RUST-14 through RUST-16

| Header | Disposition |
| --- | --- |
| `modules/page_config/home_actions.h` | Project the available Home choices from the validated model. Return data for an editor. |
| `modules/page_config/page_config.h` | Decode and check the page in Rust. CLI and Webmin consume diagnostics and projections. |
| `modules/page_config/private_ir.h` | Resolve public bindings to private handles in the host. Keep personal IR names out of logs and UI metadata. |
| `modules/page_config/shortcut_json.h` | Use a public shortcut section for load and save. One Rust codec owns its shape. |
| `modules/room_config/scene_config.h` | Load and validate the public room. Export only role requirements and diagnostics to account setup. |
| `modules/room_config/scene_properties.h` | Expand scene properties in Rust. Export editor fields through the document service. |
| `modules/room_sim/dial_defaults.h` | Replace the inherited C++ defaults object with a factory document and validated Rust state. |
| `modules/room_sim/scenes/scene_preview.h` | Run preview against a draft. Keep the preview side-effect free. |
| `modules/setup_layout/setup_layout.h` | Export a validated setup projection for the maintenance UI. Native storage and approvals stay local. |
| `modules/switch_plan/switch_config.h` | Publish a role manifest from Rust. HA maps roles to accounts without exposing tokens. |
| `modules/switch_plan/switch_plan.h` | Host owns private links keyed by public ID and revision. Rust owns ordering, dependencies and guards. |
| `modules/wheel_files/button_editor.h` | Return a structured editor description and optional preview jobs. Keep the display lock in the host. |
| `modules/wheel_files/wheel_files.h` | Rust composes, splits and validates public files. Native code writes, commits and recovers the bank. |
| `src/display_store.h` | Host loads and saves the public display section and returns a receipt. |

#### Other callers - RUST-17

| Header | Disposition |
| --- | --- |
| `modules/room_sim/demo_dial.h` | Migrate the demo as a caller of the session or retain a single C++ demo target until conversion. |
| `modules/room_sim/mock_equipment.h` | Keep independent synthetic peers and inject observations and consume effects through the current session. |
| `modules/room_sim/room_console.h` | Use a CLI or structured test transcript for the board demo, with the same policy crate. |
| `modules/ui_volume/volume.h` | Use the Rust policy inside the app. Use a direct Rust consumer for an independent algorithm test. Keep a generated C++ test adapter only while required. |

### Build and retirement checks

| Consumer or profile | How to close its inventory entries |
| --- | --- |
| Windows host and narrow builds | Build MSVC x64, `PUCK_CORE_ONLY`, `PUCK_PLAN_ONLY`, configuration generation and normal tools. Exercise clean, incremental, concurrent and no-op builds. Keep host code generation independent of the target toolchain. |
| ESP-IDF firmware | Test demos, shared live, board release and the signed update rehearsal separately. Repeat with the clients and Webmin in the combined release. Compare target-specific linker maps, calling convention, allocator and startup. Use one private Rust static library per participating image. Preserve native final link and packaging. |
| Live controller and simulation | Verify current firmware, workers, clients, protected installation and local panel in ESP-EMU, with the PC limited to peripheral and network transport. Compare with the release link. |
| `puck_usb`, `puck_remote_check`, `puck_config`, `puck_plan` | Move public semantics to document operations or a direct Rust client. Compare stdin/stdout, exit status, diagnostics, plan traces, defaults and invalid input. Keep private storage and recovery independent. |
| `puck_receiver`, simulated equipment, console, board and HID demos | Use isolated policy clients, a complete session or a retained native library as appropriate. Test headless invocation, held-key handoff, uncertainty, reconnect and read-only rehearsal. Remove transient test bridges after the last consumer. |
| Account enrollment, maintenance, LAN, updates | Project public roles and form data. Verify protected local operations, installed bank, approval, failure injection, recovery and permission loss independently of the live session. |
| Existing and new libraries | Run the [extraction test](#extraction-test) with the product unavailable. Rebuild or import a non-puck consumer. Check package files and attribution. |

Use MSVC C11, C++17 and Rust host checks and the project's RV32 ILP32F C/C++ flags alongside `riscv32imafc-unknown-none-elf`. Check available instructions, stack alignment, startup, symbol resolution, exception support and one panic strategy. Check [type layout](https://doc.rust-lang.org/reference/type-layout.html), [foreign byte ranges](https://doc.rust-lang.org/core/slice/fn.from_raw_parts.html) and [unwinding rules](https://doc.rust-lang.org/nomicon/ffi.html). Keep the generic target until a measured mismatch justifies a different target description.

The isolated study compiled 190 layout checks per target and language for the current-path draft, 201 for the serialized DEVICE draft, 205 for the queued DEVICE draft and 166 for the five-call alternative. A synthetic session passed 34 host checks. These demonstrate feasibility with the captured tools. The first production integration requires target execution, a linked Rust-to-C++ call, actual build dependencies and the selected production mode. Keep SDK, source-watcher, version pins and examples in sync.

## Maintenance review

See the [measured interface cost and change log](rust-ownership.md#maintenance-review) for the integrated controller. The original estimates below describe the pilot. Continue the RUST-20 record on hardware. Record one row per representative feature through at least ten features. Count every changed meaning even if it fits an existing byte range. Distinguish a host-only change from a change shared by both languages.

| Record for every change | Question |
| --- | --- |
| Feature, affected profile and behavior | Did it require a new decision owner, device permission or public payload? |
| Library, product, schema, template, manual hook and generated files | Could an ordinary change be made once? How many human-authored definitions had to move together? |
| Symbols, callbacks, enum values, fields, sizes, units, tags, errors and lifetimes | Did a semantic change hide behind an unchanged layout? Were all consumers and fixtures identified? |
| Input work, drawing work, latency, allocations and footprint | Was another crossing introduced per row or glyph? Did it affect unrelated pages or slow observers? |
| Tests, rejected inputs and retirement | Can the old path be removed now? If retained temporarily, which specific consumer still uses it? |

The original 30-change study was a retrospective judgment. It suggested four shared edits on the PC prototype and eight on the typed device path. Three of the four concerned storage and the fourth was map access without drawing. The typed additions involved TV input reading and selection, playback and guarded IR. With no separate interaction, source or asset identity, three structural changes would have been likely.

Treat the earlier eight in 30 as an initial comparison for similar changes only. The sample predates the move of room control into the current firmware. The [queued trial](#generated-layout-evidence) already demonstrates one structural revision, four fields and a new tag without changing any call signatures. Commissioning, session replacement, spontaneous subscriptions and richer player state can require new contracts. Record this one-time migration work separately from recurring maintenance. Recount after the first ten ordinary changes and after each new protocol integration.

| Example change | Expected work to track |
| --- | --- |
| Theme, page, long press or volume rule | Rust and tests within existing operations. Repeated new presenter entry points signal a poor split. |
| New Boolean capability | Define one property, units, mapping, eligibility, guards and tests. A spare numeric field does not define a contract. |
| Add receiver sample rate | One `PkStr` can grow the receiver from 52 to 60 bytes on RV32 and 96 to 112 on x64. |
| Two-color gradient | Add a tag and both render hooks if it fits the 28-byte payload. Keep the op at 32 bytes. |
| Shadow with 32-byte payload | Inlining grows every op to 36 bytes and the 84-op Home by 336 bytes. Consider indexed rare data. |
| Pressure or composed text | A trailing `u16` can grow a 32-byte touch to 40. Text needs focus, encoding, privacy and cancellation. |
| Add one key on an existing TV connection | Add an approved mapping and negative tests. No raw webOS text or per-key function at the application boundary. |
| New protocol or subscription | Qualify the client, generated mappings, identity, disconnect and loss handling. Reuse typed observations where semantics match. Count new tags and lifetimes even if record lengths stay fixed. |
| Pair a second device of the same kind | Check that roles and connection generations distinguish them. Keep protected storage and native approval outside public records. |
| Asynchronous access across steps | Requires explicit acquisition, release and shutdown rules. Prefer caller-owned display storage. |

Old integration estimates covered 940-1,800 nonblank lines across the larger hosts before extensive generation. They were a planning allowance, with 250-450 for the Rust edge, 160-300 for native ownership, 140-260 for rendering, 140-240 for the receiver and 250-550 for documents and assets. The previously estimated 300-650 lines for a first standalone host overlap work the current firmware now does. Do not add them as a new obligation. Count actual authored schema, mappings, reusable generator, manual hooks, generated output, tests and removed glue separately at RUST-18, RUST-19 and RUST-29.

**Use recent changes as a maintenance check.** A revised footer rule should alter one native fitter and its tests. A filter chosen from existing tags should require public configuration and fixture changes only. A new meaning for a tag affects parser, editor and projection together. A local wheel policy edit should stay in the panel and its tests. Swiping through an unchanged shortcut should be a gesture test and decision fix. A saved display timeout should require no new parser or native method. A different Webmin polling interval should change no device contract. A new credential protocol belongs to its driver and protected setup, with only public progress and an explicit grant reaching the decision layer.

If two routine UI features in ten need new presenter functions, review the design before porting more pages. Also review any case where one ordinary field requires edits in both wrappers, an extracted module needs a product import, a renderer needs to know page names, or a planner starts referencing drivers. Improve the generator or adjust ownership. A tested policy-only result remains usable if a later stage fails.

Return to [the delivery order](backlog.md#delivery-order), [the standalone integration tasks](done.md#existing-standalone-firmware), [the performance trials](backlog.md#display-and-viewer-trials) or [the quick benchmark](benchmarks.md).
