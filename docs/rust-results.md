# Rust migration record

> Historical checkpoint. For current source paths, diagrams and verification,
> see [the application port](rust-cutover.md). Paths shown as code refer to this checkpoint.

Start with [combined firmware qualification](#combined-firmware-qualification), [quick comparisons](benchmarks.md) and [runtime ownership and diagrams](rust-ownership.md). Each section below describes a checkpoint. Later switches supersede the interim owners and image sizes.

## Reference and first switch

The first switch replaces the live volume and mute controller. The shared
P4 image has one owner, one in-flight receiver ticket and the existing
per-device worker. At this checkpoint the C++ dial library still served the standalone
example, simulations and demos. No alternate controller runs alongside Rust.

**Reference on 2026-12-28.** Revision `30ef02954ce2a73c394c9429c270eefe0fb8eb9e`
with local changes in `docs/design.md` and `docs/keyboard-shortcuts.md` only.
[Public input, map, configuration and image fingerprints](../tests/migration/reference.json)
cover 1,063 files. For the source digest, hash sorted lines of file SHA-256,
two spaces, relative path with forward slashes and LF. The factory subset
uses `src/defaults/`. Use the original revision's dependency catalog.
Omit hidden top-level paths except `.clang-format`, `.gitattributes` and
`.gitignore`, ignored files, private local data and build output.
Image and map hashes identify the actual builds. Build times and absolute
paths can change them across machines.

The two fresh link maps pulled 118 and 134 first-party translation units.
The historical candidate list now has 8,651 nonblank lines out of 16,684 live
and 18,215 release. The last picker visibility fix accounts for seven more
lines since the study. The same 89 direct include relationships cross the
proposed boundary, 75 incoming and 14 outgoing across 44 distinct headers.
Count archive members selected before discarded sections. Resolve the
duplicate `settings.cpp` basename by its referencing symbol. Retain the
[caller dispositions](rust-migration.md#caller-inventory).

### Replay index

Run [the Windows and Rust checks](../rust/README.md) using the
[same 42-event fixture](../tests/migration/level.txt). The original C++
wrapper was tested before the switch. To reproduce it separately, compile
the replay (`tests/migration/level.cpp`) against a copy of the original
`live_room` target. Run the executable with the fixture path. Both tests
use clock origins 0 and 5,000,000,000 ms. Relative times, effects, displayed
evidence, retry order and terminal reasons are deterministic. Host duration,
serial timestamps, HTTPS session IDs, pixel sampling jitter and background
poll order are not golden values.

| Relative ms | Confirmed case | Lost case |
| ---: | --- | --- |
| 0 / 20 | Active BD, Stereo, -40 dB, unmuted, ceiling -30 dB | Same |
| 100 | One completed downward detent. Request -40.5 once. Keep -40 on screen. Deadline 1300. | Same |
| 110 / 120 | Guard and compare the displayed level, mute, source and permission. One write. | Same |
| 150 | Accepted. Wait for evidence. | Lost. Stop deferred turns. Never retry a write. |
| 160 / 190 | Read -40.5. Confirm it and update the display. | The same observation can update the display. Public status is uncertain. |
| 2500 | Duplicate ignored, zero effects | Duplicate ignored, zero effects |

The original wrapper consumes completion and observation together at 190.
The C11/C++ session test (`tests/migration/session.cpp`) supplies separate
timestamps, a stale operation, overwritten dashboard reading, zero output
capacity, a retry, expiry, reset, duplicate completion and destruction.
[Rust policy cases](../rust/app/policy/tests/level.rs) reject old evidence and
a changed ceiling. [Independent volume tests](../rust/libs/confirmed-volume/tests/dial.rs)
cover wake, reversals, limits and raw turns. The [receiver peer](../tests/standalone/check_receiver.mjs)
checks deferral, lost replies, stale preflight and recovery. The [timing peer](../tests/standalone/check_level.mjs)
checks a limit change during preflight, followed by receiver artwork taps for volume down and mute. Other replay owners are
[scenes](../tests/standalone/check_scenes.mjs) for replacement and restart,
[editor](../tests/standalone/check_editor.mjs) for dry edits,
[host](../tests/standalone/check_host.mjs) for storage and recovery, and
live display (`tests/desktop/live_display.cpp`) for no-op frames, picker,
direct opening and Back.

### Cost

Windows x64, Visual Studio 2022 Release `/O2 /Ob2 /DNDEBUG`, LVGL 9.5.0,
ESP-IDF 6.1, ESP GCC 15.2.0, rustc 1.99.1 and the repository's pinned
ESP-EMU. Both clean SDK profiles use size optimization, a 40 KiB main task
stack and the same public factory data. Release version 0.1.0, unsigned.
Discard the old incremental comparison with speed optimization and a 32 KiB
main stack. It changed compiler settings and the apparent image difference.

| Metric | [C++](../tests/migration/before.json) | [Rust level](../tests/migration/pilot.json) |
| --- | ---: | ---: |
| Level request and confirmation, host us | 1.88 | 1.98 |
| Unchanged Home exchange, host us | 75.62 | 75.20 |
| Home exchange / rendering, host us | 97.26 / 2690.78 | 102.54 / 2763.28 |
| Settings exchange / rendering, host us | 62.24 / 260.65 | 63.55 / 264.26 |
| Live code / image, bytes | 2192746 / 3880928 | 2211624 / 3900624 |
| Release code / padded image, bytes | 2524962 / 4325376 | 2543898 / 4325376 |
| Turn to complete HTTP request, guest median / p95 ms | 65.75 / 75.50 | 65.46 / 71.00 |
| Turn to serial result, guest median / p95 ms | 100.94 / 110.69 | 100.94 / 106.17 |
| Turn to sampled changed pixels, guest median / p95 ms | 304.25 / 333.50 | 314.50 / 323.92 |

Run `python tools/bench.py --compare tests/migration/before.json --save build/current.json`
on the same host with fresh firmware. Two host repetitions stayed below the
existing 15% time / 2% size investigation marks. The first level repetition
was 2.08 us. The peer records eight confirmed turns and one lost response
separately per build. Small-sample p95 is the maximum. Peer wall time for
header-to-body delivery is a separate clock. The firmware sends a GET with
no body for the level change. A changed emulator framebuffer is a sampled
software event. Measure touch-to-photon latency on a board separately.

### Private interface and decision

The first contract (`rust/bindings/contract.py`) produces four calls,
four layouts and 23 named fields. PkLimits is 16 bytes, PkTicket 16,
PkBatch 72 and PkReply 32 on both targets. One level submission and reply
address 104 bytes including the inline ticket. No arrays or pointer-bearing
spans are needed. The actual session occupies 168 bytes in a 192-byte
reservation plus seven bytes of alignment allowance. The first emulated boot
caught a parent allocated four bytes off an eight-byte boundary. Align the
address inside the buffer. Exercise all eight offsets on every build.
The session stores only values, has no heap use, and never waits on a worker.
The original preflight lacked a cancellation check after blocking reads.
Revocation is now checked at the last safe point inside the receiver.
Keep native hooks for device identity, source equality, display ownership,
worker lifetime, cancellation after dispatch and log formatting.

**Proceed with independent policy work.** All 13 standalone checks passed
on the mixed live image, including the protected-flash restart. Full native
Release passed 62 tests, core-only seven, plan-only 22 and the separate
[exported consumer](../tests/module_reuse/export.py) nine. The plan-only
test target now links geometry without requiring the XML artwork dependency.
The [link check](../tests/migration/firmware.py) verified the same ABI in
live and board ELFs, ILP32F, 16-byte stack alignment, one controller archive,
all four symbols, selected native clients and the separate peripheral sets.
The unsigned board image leaves 1,961,984 bytes per 6 MiB slot after reserving
a 4 KiB signing sector. Keep physical commissioning, optical timing and
signed installation open until tested on actual hardware.

### Firmware capabilities

All operations below run in the firmware. Persist account and pairing
material only in the native protected store. Webmin never owns a device
socket. ESP-EMU relays bytes to synthetic peers and emulates peripherals.
Its helper processes manage building, local flash protection, Wi-Fi status
and sharing. There is no companion controller. See the [responsibility map](rust-migration.md#responsibility-map)
and [standalone test list](../desktop/firmware/tests/standalone.py).

| Capability | Firmware owner and guard | Standalone proof | Still physical |
| --- | --- | --- | --- |
| Level, mute, input and compression | Room, receiver worker, Denon. Exact readings, preflight, ceiling and source. | level, receiver, room | Receiver modes and response time |
| Scenes and switch assignments | Scene control, HA, native assignment store. Observe first, then guard and reconcile. | scenes, assistant | Required outlets and shutdown order |
| TV and player | LG and Android TV workers. Pair locally, distinguish direct handset and followed route. | room, shield, discovery | Actual approvals, reconnect and standby |
| IR, HA and lighting | HA client and protected local endpoint. No invented alternate route on failure. | assistant, room | Configured hub, codes and permissions |
| HEOS, Cast and recording | Read-only observers and bounded capture. Never promote diagnostics into authority. | receiver, room | Real source changes |
| Sign-in, setup and display | Native HTTPS, session owner, volatile grants, private on-screen card, LVGL. | access, panel, editor | Wi-Fi, optical results and touch |
| Documents, handsets and storage | Wheel store, USB, artwork bank, validation before activation. | usb, remotes, host | Physical media, power cuts and rollback |

The virtual network and entropy objects are live-only. The board owns the
physical station, USB device, installation and update paths. Tests exercise
the supported operations. No extra device entitlement follows from linkage.

## Scene and equipment checkpoint

On 2026-12-28 the live owner also took over scene sequencing, replacement,
guard timing and per-setting retry budgets. Run the commands in
[the workspace guide](../rust/README.md). The full Windows suite at this
checkpoint passed 66 cases. Sequence comparison (`tests/migration/sequence_compare.h`)
uses the existing native corpus and compares every decision. In addition,
1,500 seeded variations (`tests/migration/sequence_variations.cpp`)
matched across 12,989 decisions, including interrupted waits and changing
observations. The room comparison (`tests/migration/room_compare.h`)
uses the existing headless workers. The reference planner is confined to
the test, demo and simulation targets.

One mismatch dropped the input name on a retry. The result now says
explicitly when to take the pinned input from the current goal. An emulator
run also found a misaligned vector on the third source change. The native
adapter now aligns the borrowed snapshot inside a byte buffer and rejects
misaligned foreign input. Back-to-back Shield and scene tests exercise
the transition, expiry, recovery and guard behavior. See
[the sequence package](../rust/libs/guarded-sequence/README.md) for the
independent example. Outlet wiring, audio branches, TV policy and
on/off ordering remain in [the private app](../rust/app/policy/src/scene.rs).

### Cost of the expanded interface

At this checkpoint the generated contract has 20 fixed-layout records.
The four calls into Rust are unchanged. The single reverse call
`pk_avr_eval` consults the same native Denon controls used by configuration
and simulation. It performs no network or permission work. The adapter
test ran against the actual library on x64 and in a separate instrumented
RV32 boot. Across eleven rounds of 1,024 menus, five individual queries
cost a median 2.516 us per menu versus 0.903 us batched. Fifteen cost
7.435 versus 1.873 us. These are host measurements.

| Boundary | RV32 | Windows x64 |
| --- | ---: | ---: |
| Batch / reply, including one inline ticket | 88 / 40 B | 104 / 40 B |
| One asynchronous ticket | 24 B | 24 B |
| Per-role HA observation / returned quality | 32 / 4 B | 32 / 4 B |
| Pinned scene view / decision | 360 / 56 B | 488 / 56 B |
| Fixed session reservation plus alignment space | 4864 + 7 B | 4864 + 7 B |

The x64 session uses 4,712 bytes. The large reservation covers 256
independent slot histories. The 8 KiB public switch document cannot name
more roles. Arrays and strings are borrowed for one call. Output is
reserved before mutation. The generated manifest in the build directory
counts 427 lines in the C header, 475 Rust, 253 C++ session helpers,
156 Denon conversion and dispatch, and 23 scene assertions. The schema
is 172 lines and the emitter 318, with 122 lines in the reverse template
and 238 in the session template. The native receiver binding is a two-line
translation unit. The Rust query checks and conversions take 71 lines.
The 210-line scene adapter maps resolved goals and human-readable labels.
Ordinary scene edits or new layouts using existing operations do not
require a binding edit.

| Retained hook | Why it belongs there | Evidence |
| --- | --- | --- |
| Receiver task, `sameSignalSource` and `sendIfUnchanged` | Keep a connection identity, check the last live precondition and revoke a pending write | [Level](../tests/standalone/check_level.mjs), [receiver](../tests/standalone/check_receiver.mjs) |
| `Room::collect` and `Worker::run` | Copy exact receipts before coalescing polls. Compare all source generations after all devices report | Session (`tests/migration/session.cpp`), [Shield](../tests/standalone/check_shield.mjs) |
| `SwitchFeedback` | Bind by public role, including fresh identical readings, independently of a suppressed dashboard update | Display (`tests/desktop/live_display.cpp`), [assistant](../tests/standalone/check_assistant.mjs) |
| Native receiver rule library | Own aliases, option matching, static literals and exception containment | All ten families (`tests/migration/receiver.cpp`) |
| Display lock and task lifetime | Keep LVGL, driver callbacks and sockets under their native owners | [Room](../tests/standalone/check_room.mjs), [scenes](../tests/standalone/check_scenes.mjs) |

No mutable client handle, socket, private account, SDK callback or device
approval is part of the generated interface. The generator rejects unknown
units, missing variants, ambiguous ownership, padding and unreviewed
overloads. [Negative compiler cases](../tests/migration/drift.py) passed
on x64 and RV32. The incremental build test (`tests/migration/incremental.py`)
checks a real consumer through a lockfile edit, a schema-only field,
changed file inventory, wrong target, corrupt header, failed compilation
and recovery. It also verifies a second unchanged build leaves published
files untouched. [The isolated watcher](../tests/migration/watch.mjs)
uses a synthetic builder and throwaway flash. Eight builds led to six
loads. A failure and a byte-identical image kept the running state.

### Evidence and memory

The receiver retains a diagnostic's own start through a matching zone-only
read. At 5,000 ms it loses control authority, even when a newer zone is
still displayable. Watch for a targeted follow-up after 250 ms. An
observation can expire while ownership is delayed. Receipt, observation,
link, app and route identity checks are independent. The original command
deadline still applies after route preflight. A named handset request
does not need a different player's route. The scenario history includes
the reason for a refused signal guard. An unchanged switch read renews
only its own actual sample, and a redraw cannot extend it.

Temporary instrumentation sampled the same nine-turn ESP-EMU run at
Webmin, receiver and periodic owner checkpoints. Values are bytes except
the live block count. Stack values are minimum free margins. Heap values
are extrema observed across 24 samples per image. Live blocks are
simultaneously allocated blocks, not allocation call counts. These probes
are excluded from the measured firmware images.

| Metric | C++ | Rust level | Rust level and scenes |
| --- | ---: | ---: | ---: |
| Main / Webmin / receiver stack | 27524 / 26824 / 16316 | 27600 / 26808 / 16044 | 27600 / 26792 / 16188 |
| Minimum free internal | 234160 | 233856 | 233760 |
| Maximum allocated internal / live blocks | 352344 / 405 | 352344 / 405 | 352344 / 405 |
| Minimum free external | 31315784 | 31315784 | 31315784 |
| Maximum allocated external / live blocks | 1833052 / 4404 | 1833888 / 4404 | 1839652 / 4410 |

Use the slot probe (`tests/migration/footprint.py`) inside the SDK
environment with a fresh live build. The original RV32 job, response,
completion, observation and worker were 96, 96, 192, 56 and 400 bytes.
The first migrated version used 144, 224, 368, 96 and 680. Keeping a
second native zone meant copying strings and reserving their storage
even for an unrelated worker. Extract the exact half-dB and mute reading
on the receiver task and preserve the operation, identity and times.
The resulting sizes are 144, 144, 288, 96 and 600 bytes. These counts
include the native status and cancellation fields. Dynamic contents of
the existing JSON snapshots, strings and vectors are separate. One HA
read copies a 32-byte aligned record per linked slot into the borrowed
transfer buffer. The receiver no longer allocates strings for evidence.

The worker test (`tests/migration/worker.cpp`) compiled the firmware's
own equipment.cpp with only a clock and task notification substitute.
Thirty runs on two independent host threads passed delayed receipt,
busy slot, expiry, revocation, disconnection and source A to B to A.

The live image shrank from 3,938,672 to 3,937,152 bytes with the compact
readback. It has 2,177,764 bytes of flash text and 1,464,120 of flash constants. The
release build measured 4,390,912 bytes padded, with 1,896,448 remaining
per slot after signing allowance. Physical memory pressure and display timing remain board checks.

The [isolated release rehearsal](../hardware/release/tests/check_release.py)
built the real release profile with disposable keys. It rejected mismatched
and damaged packages, recovered two failed slots using the serial bundle,
and exercised both pending-image confirmation and rollback in ESP-EMU.
The fixture removed the keys and signed packages. No board was written.

## Handset and display checkpoint

Use the [Rust build instructions](../rust/README.md) and
[optional host trace](benchmarks.md#optional-frame-trace) to reproduce
the checks. The reference [inventory](../tests/migration/reference.json)
includes the SHA-256 of both original files for all six stock handsets.

### Geometry and authority

The standalone [touch-regions](../rust/libs/touch-regions/README.md)
package has no allocator, document parser, widget dependency or device
identifiers. Its two example consumers include an unrelated panel.
I also tried geo 0.31.0 and 0.34.0 without default features. Both handled
the host examples. Their dependency graphs required std on the P4
target (robust and sif-itree). Neither is in the build.

Keep one fit calculation in artwork.cpp.
Profile preparation already needs the XML, hidden groups, footer rows
and the final SVG viewBox together. Preparing it again in the controller
would duplicate that work. The installed revision binds the prepared
shape to the artwork until reboot. The Rust adapter borrows only points
and slot ends. It checks the complete shape on installation. For each
selected key it returns the same projected outline used for both local
and viewer feedback. Native profile validation still protects independent
authoring tools. The editor, Webmin handset and local control share the
prepared profile. USB changes become active through the existing reload
path. A browser highlight confers no delivery permission.

The native profile corpus and differential checks (`tests/migration/regions.h`)
covered 97 layouts, 74,038 hits, 9,036 projected outlines across 1x, 1.5x
and 2x, and 12 malformed integer profiles. Visible order, reapplying the
same filter, fitted bounds, viewport and the existing footer and scrolling
tests passed. Inputs included original profiles, empty filters, each of 11
tags, combinations and all tags. No API or IR permission was added.
A 16-contact queue rejects the entire gesture on overflow. Tests covered
release between owner calls, threshold reversal, takeover, old roles,
turning while held and close/reopen. The session rejects concurrent and
recursive use before accessing controller state.

All 70 native tests, exported library builds, locked Rust tests, Clippy,
RV32 release and the two compilers' deliberate ABI mismatch probes passed.
ESP-EMU passed the panel, room, level, remotes, editor and USB scenarios
with temporary flash and fixture peers. Separate OTA and USB rehearsals
exercised interruption, wrong signers, local review, stale writes and
recovery. The live image was 3,947,632 bytes. Release stayed at 4,390,912
bytes including padding. The two profiles used ABI f8397e3a74ed149d.

### Before changing the presenter

The [saved replay](../tests/migration/pre-frame.json) measured 1,011
ordinary C++ allocation requests on an unchanged Home exchange with
viewer commands included. A half-dB step changed 1,289 RGB565 pixels
while submitting all 217,156 pixels in 15 bands. A first handset key
changed 928 pixels and submitted 4,489. This is the comparison point
for rendering work. Device display latency needs a separate measurement.

## Recorded presenter

[Generated bindings](rust-modules.md#from-an-https-request-to-a-reply) now expose
five forward calls, including `pk_frame`, and the same single reverse
receiver query. At this point the recorder still walked native page layouts.
[RUST-12](#all-display-consumers) replaced that recorder. [Rust](../rust/app/panel/src/picture.rs) rejects
ambiguous plans, removes hidden rows from the panel and packs the two
projections. The presenter (`src/ui/presenter.cpp`) measures
labels, retains the matching raster callback and skips draw calls outside
a band. It invalidates old and new extents. A list restores the outer clip
and retains all rows in Webmin for immediate movement. A changing source
must still synchronize targets even when it paints identical pixels.

The resulting panel / web payloads in bytes on RV32 exactly reproduced
the study sizes. These include the 48-byte descriptor.

| Case | Panel | Web |
| --- | ---: | ---: |
| Home | 2,831 | 2,831 |
| Settings | 880 | 1,926 |
| Pressed key | 447 | 447 |
| Pairing stress with 128 rows | 966 | 15,965 |

A normal panel slot reserves 96 operations, 512 text bytes, 64 points,
one image, or 4,176 bytes on RV32 with the descriptor. Keep two slots
plus per-operation bounds and fitted bytes. Home used 1,344 bytes of
bounds and 109 of fitted strings. The comparison implementation also
needs the immutable source and the next recording. Web scratch grows on
demand. The 64-bit host's allocation capacities plus presenter state
after several ordinary pages totaled roughly 24 KB, rising to 72 KB
after both recording slots had exercised the stress list. These counts
exclude LVGL, the callback's assets, allocator overhead and JSON. Peak
total target memory needs measurement on-device. A preview holds its
own storage for the duration of that job. Neither buffer growth nor a
slow client creates a queue of pictures.

### Checks and timing

All 72 native tests passed. Picture comparison (`tests/migration/pictures.cpp`)
matched every RGB565 pixel for 316 frames each with 50, 96, 128 and
466-line buffers. It covered the 23 study fixtures and extra states,
including every half-dB level, reverse steps, stale art, clipping, a
changed theme, removed notices, hidden controls and skipped frames.
The page matrix checks the exact public command stream, both rasterized
projections, every restored clip, full and culled renderers and a native
control using the known bounding rectangle. More than 500 malformed
inputs, a 64-point transfer, nested lists, row-local dependencies,
recursive access, one short buffer at a time, retry and stale session
checks passed. MSVC and the RV32 compiler rejected the deliberate font
mapping and API mismatches.

Example 50-line diagnostic samples follow. Times are microseconds for
a single host refresh. The native full control has one 466-row buffer.
The known rectangle, replay and damage runs use 50 rows. Fitting and
planning occur before measuring refresh. Submitted means RGB565 pixels
passed to the flush callback.

| Change | Native full | Known rectangle | Replay full | Cull only | Damage + cull | Submitted |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Half dB | 2966 | 700 | 3218 | 1460 | 79 | 12,600 |
| Three dB | 2858 | 719 | 3326 | 1548 | 86 | 13,332 |
| Clock second | 2954 | 59 | 3227 | 1440 | 29 | 2,016 |
| List 23 px | 303 | 185 | 533 | 517 | 247 | 124,422 |
| First key | 155 | 17 | 225 | 213 | 14 | 5,159 |

The 23 px scroll still spends more time than the known native rectangle.
For the half-dB change only one label needed fitting and 11 of 168
visited operations reached the sink. The repeated [19-event trace](benchmarks.md#optional-frame-trace)
uses a different Home configuration and 32 rows. It retained the exact
replies and pixels. The step dropped from 217,156 submitted pixels to
12,426. The unchanged exchange dropped from 1,011 ordinary C++ allocation
requests to 353 with Webmin and 102 without it. The firmware uses the
latter path, with zero viewer projections until requested. A draft still
uses its own web projection. First-key work retained the previous
4,489-pixel rectangle.

[Quick benchmark](../tests/migration/presenter.json) against the
[matched original](../tests/migration/before.json), three runs on
Windows x64 Release, with a full-screen refresh as before.

| Metric in us | Original | Range of new medians |
| --- | ---: | ---: |
| Level round trip | 1.88 | 1.90-1.91 |
| Idle exchange | 75.62 | 21.11-21.52 |
| Home exchange | 97.26 | 45.31-49.15 |
| Home render | 2690.78 | 2644.43-2679.86 |
| Settings exchange | 62.24 | 33.88-35.49 |
| Settings render | 260.65 | 247.20-253.39 |

The size checks flagged +79,034 executable bytes live and +79,292 in
release versus the full C++ reference. This includes the Rust controller,
the native page producer and the new presenter. The live image grew by
88,224 to 3,969,152 bytes and padded release by 65,536 to 4,390,912.
The signed allowance leaves 1,896,448 bytes per release slot. Both maps
used aac05edb7bc2659e. Keep the existing thresholds.

ESP-EMU passed live room, level, remotes, panel and editor with the desktop
equipment service absent. An additional [SVG test](../tests/standalone/check_view.mjs)
ran the real dial handlers in a deterministic DOM fixture against firmware
HTTPS. Delayed 65 + 60 px motion, crossed targets, reversal, the TV
handset, turn direction and zero emulated encoder pulses passed separately
from the physical panel model. In the nine-turn level run the first eight
successful turns had median / p95 of 65.25 / 90.50 ms to request body
and 150.5 / 195.5 ms to sampled changed pixels. A ninth turn lost its
reply without a second write. These are guest times on synthetic peers.
Glass latency and browser compositing require their own trials.

## Webmin and panel

The firmware now publishes a public dial independently of full reports.
`GET /api/dial` uses the live HTTPS session, host, origin, build and
`X-Puck` checks. Only a tag matching this login's random scope and the
public serial can return 304. `/api/state` sends `X-Puck-Dial-Tag` so
that the first check can already skip a duplicate. The tag never validates
the rest of the dashboard. Setup grant, loss or timeout changes the
serial. The fitted commands contain no private card, connection reports,
draft or equipment history. A full dashboard is still fetched for those
authorized fields. Responses use `no-store`.

A version pins the input's target. A separate paint number lets an
elapsed-time repaint preserve a press. The owner makes a detached copy
before the HTTPS server writes. A POST returns the accepted control state
and message, without waiting for another SVG projection. A captured or
queued local gesture takes priority, including a turn awaiting pickup.
At this milestone the browser kept one conditional GET, started 80 ms
apart for 1.2 s after change, backed off to 600 ms idle or 1.5 s on
failure, and stopped on hide. The [later idle trial](rust-review.md#first-change-after-an-idle-webmin-view)
reduced visible idle spacing to 240 ms.
The next visible state starts with a full read. A 409 drops the gesture.
Only motion against the acknowledged version can continue.

Nine alternating warm requests on the same initial page in ESP-EMU
gave the following results. Each number includes the synthetic network
and TLS. Wall times include the WASM bridge and host scheduling.

| Response | Body bytes | Initial median guest ms | TCP_NODELAY median guest ms | Final host median ms |
| --- | ---: | ---: | ---: | ---: |
| Full dashboard | 1,431 | 20.4 | 20.3 | 54.0 |
| Current dial | 1,111 | 20.5 | 25.2 | 57.4 |
| Unchanged | 0 | 270.0 | 20.4 | 42.8 |
| Readiness | varies | 330.1 | 20.0 | 38.6 |

A current dial can still cost as much as the dashboard on a nearly empty
room. The reduction comes from skipping unchanged images, separating
the slow reports, reducing receipt work and keeping both off local paint.
The full body also grows with equipment. Re-run
[check_view](../tests/standalone/check_view.mjs) for a particular build.
The [packed-script test](../tests/standalone/dashboard.mjs) loads the
installed JS over HTTPS with a simulated DOM. One run took 0.6 ms on
the host to update the SVG transform, 305.5 ms to show a deliberately
held page and 1,275 ms for both swipes including an intentionally held
receipt and extra connection. It tests ordering. Measure sustained frames separately. The first 65 px and remaining 60 px reached exactly 125 px.

The login, expiry, local password overlay, two browser scopes, takeover,
delayed reads, 409, hidden abort and resume checks are separate from the
[framebuffer panel](../tests/standalone/check_panel.mjs). On the panel
Home still gets a touch drag. Webmin Home turns the ring. Settings and
a handset scroll under the pointer, keep the ring still at their ends
and do not send an encoder pulse. The bezel turns it. A crossed and
re-entered shortcut did not activate in either test.

## Input and ownership

The [guest timing fixture](../tests/migration/timing.mjs) bypasses only
the panel's minimum contact interval. It uses the same GPIO, I2C and DSI
model, boot image, firmware and HTTPS path. The screen starts on Home.
Each successful shortcut opens the handset list. In the table p50 and
p95 include deliberate contact duration and time until changed pixels
leave the emulated display. With nine trials p95 equals the maximum.
A missed press is counted as a miss, never as zero latency.

| Owner and touch / display ms | 20 ms taps | 20 ms visible p50 / p95 ms | 96 ms taps | 96 ms visible p50 / p95 ms | 96 ms up to decision p50 us | Idle passes in 0.9 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 20 ms post-work delay, 33 / 33 | 3/9 | 112.6 / 113.1 | 9/9 | 174.3 / 199.4 | 13,801 | 46 |
| Signal, 33 / 33 | 3/9 | 111.1 / 112.3 | 9/9 | 172.8 / 181.8 | 85 | 4 |
| Signal, 8 / 33 | 9/9 | 81.8 / 95.3 | 9/9 | 164.1 / 165.8 | 85 | 3 |
| Signal, 8 / 16 | 9/9 | 87.8 / 93.6 | 9/9 | 155.6 / 166.5 | 86 | 4 |
| Signal, 8 / 16 with detached preview | 9/9 | 81.5 / 88.0 | 9/9 | 163.4 / 169.3 | 86 | 4 |
| Signal, 4 / 16 with detached preview | 9/9 | 82.7 / 85.9 | 9/9 | 156.1 / 166.1 | 86 | 4 |

Keep 8 / 16. A 4 ms read doubled the requested timer frequency with
no recovery of additional short contacts. IRQ gating yielded zero
idle touch register reads. Pass counts do not measure processor power.
For the 96 ms case the median from captured release to last flush call
fell from 48.4 to 34.6 ms. A lost down report can never be recovered
from a later release. The interactive panel keeps its deliberate latch.

The owner waits on a binary semaphore. Its producers retain the actual
data. A worker posts after publishing its observation or completion.
The GPIO ISR counts direction edges before signaling, and the LVGL
callback ignores only identical stationary PRESSING reports. A sampled
reversal and a terminal edge remain distinct. A changed press or release
readies the refresh timer. No synchronous full-screen refresh occurs.
Deadlines include level evidence, stale observations, scenes, retries,
notices, capture, setup, password hiding, pairing, pending saves and
network checks. A 250 ms maximum wait is a fallback for liveness and
maintenance transitions. The physical maintenance UI keeps its own
20 ms progress check. No browser is needed for any of these timers.

With zero, one and two concurrent readers, the original 640 ms reversal
produced 15 / 15 / 12 changed panel frames. Its maximum gaps were 67 /
50 / 100 ms. The first 8 / 16 run produced 15 / 15 / 15 with gaps of
50 / 50 / 84 ms. A repeat after the editor change gave 15 / 15 / 14
with one missed intermediate motion report under two readers. The 4 ms
trial missed two under the same load. The final 17 px displacement was
preserved, with exactly one down and one up. There were zero on-demand
encodes with no viewer. The two active readers shared four projections
across ten reads in the detached-preview run. Neither the intended
interval nor this short burst establishes a sustained frame rate.

A maximum-length preview initially held the display for 74.9 ms. The
owner waited up to 75.0 ms at 8 / 16. A draft now captures a detached
face, bindings, public reading, approved lighting names, switch evidence
and configuration. Its private Rust session cannot send equipment work.
Parsing, semantic checks and JSON encoding run outside the owner. The
display lock is acquired per fitted page. Publication checks the base
document, installed revision, equipment generation and maintenance
screen. HTTPS runs one handler per server so another remote operation
cannot concurrently change the session during this synchronous request.
The native preview is unchanged against the original reply and pixel
checksums. The 16 KiB draft took 75.3 / 75.4 ms during 20 / 96 ms taps,
with maximum display holds of 0.983 / 0.984 ms, maximum owner waits
of 2.657 / 2.662 ms and a 0.244 ms final preview check. A stale save
was rejected. Approved flash writes remain synchronous and separately
reviewed. This run does not characterize physical flash or USB delays.

The same eight approved receiver turns reached the loopback request
body at 50.5 / 50.5 ms median / p95 and visible changed pixels at 116 /
131 ms. One dropped reply did not duplicate a write. Native host checks,
guest times, external peer wall time and glass remain separate.

### Ordinary image cross-check

With tracing off the 8 / 16 live image measured 3,978,528 bytes. It
passed the same 18 contacts and both maximum-draft cases. Medians were
88.6 ms for short contacts and 166.0 ms for long ones. Both instrumented
and normal images gave 14 changed frames under two viewers in this repeat.
Small differences include sampling phase and the loopback bridge.
On the same native 19-event replay the ordinary sequence took 8,107 us
and the trace took 8,189 us. Guard the output and pixel comparisons
independently of these timings.

## Manual equipment and scene ownership

The live planner and [direct controls](../rust/app/policy/src/direct.rs)
share the same session on both P4 profiles. The additional generated
event borrows one 64-byte request and writes a 64-byte answer. Neither
contains a pointer. The port is an index in the validated plan. C++
retains the public binding, original receiver sample, display strings
and driver handles. The ABI exports and session reservation did not grow.
The unrelated native worker and demo still exercise their own simulated
equipment. A page preview consumes feedback without creating a worker.

* One absolute goal can be active. Replacing it or choosing a scene
  invalidates its operation. Different requests, checks and retries get
  distinct IDs. An identical press cannot extend a deadline or add attempts.
  Stale completions cannot satisfy a successor.
* The switch path checks first, including after a lost reply. A completed
  read that began before the check cannot authorize a write. A compression
  retry requires a current signal and a reading from at least the previous
  write's start time. The final receiver preflight also compares the codec,
  independent of whether both formats permit the requested setting.
* A lighting request has a separate receipt. Uncertainty produces a
  notice and no retry. A worker that disappears without a completion
  loses its binding at the five-second observation limit. The two-second
  dispatch deadline still applies. Revocation can stop a queued or
  preflight operation. It cannot undo a request already sent.

Native comparison (`tests/migration/direct.cpp`) checks the same
setting, lost reply, retry, confirmation, notice and output text as the
headless implementation. It also changes listening mode, codec, source
generation, input and capability. The worker test (`tests/migration/worker.cpp`)
pauses preflight before cancelling a direct operation and a scene.
The [compression peer](../tests/standalone/check_compression.mjs) saw
exactly one Low command after dropping the reply. Asking for Low again
sent nothing. Changing DTS to DTS-HD MA during preflight prevented a
High command even though both formats supported it. Assistant, scene,
room, receiver, Shield and level scenarios passed with synthetic equipment.
After separating the simulator, the three affected scenarios passed again,
as did all 73 host tests, the nine independent consumer tests and the
recorded command and pixel comparisons. The staged live image went from
3,984,896 to 3,980,784 bytes with the same build flags. Both measurements use the same staged emulator profile.

## Control selection and dispatch

The live [router](../rust/app/policy/src/routing.rs) selects shared player
controls, exact shortcut modifiers, scene bindings and the permitted
transport for a handset button. The adapter (`modules/live_room/routing.cpp`)
interns public input and TV port names when the scene table changes. A row
is 12 bytes. On RV32 the route and lookup requests are each 32 bytes and
the navigation reply is 24. A press (40 bytes) and permit (24) use the
same generated session. Its reservation grew from 4,864 to 5,056 bytes.
Changing a binding or adding another scene using existing players changes
data only.

A request reserves one of three lanes (shared player, direct handset,
other remote). It takes an operation to dispatch a job once, within two
seconds. The owner pins the relevant configuration, local or browser
ownership, receiver, TV, Shield and assistant generations. Shared playback
also needs a matching receiver preflight and any required TV or app check.
A direct handset needs its own endpoint. Returning to the same input or
app after a change does not revive the old job. The native worker checks
again at the write boundary, including after a poll inside the Android
client. No credential or socket crosses the interface.

A sent key is not evidence of a changed player state. The original target,
transport and label stay with the reply. Uncertain delivery cannot select
a second client. The network paths send discrete actions, while the
independent HID router keeps its original output until key-up. IR and
lighting remain one-shot. A stale browser write, logout or local takeover
can stop queued work but cannot retract a key already on the wire.

* Native comparison (`tests/migration/routing.cpp`) matched 18,432
  shared routes and 672 transport choices. Duplicate admission, expired
  work and late replies also run through the generated ABI. All 74 host
  tests, the standalone kiosk consumer and the command and pixel trace
  passed.
* ESP-EMU exercised app replacement, reconnect, receiver change, duplicate
  requests, a local takeover and logout with synthetic peers. Room, Shield,
  assistant, access, Webmin and panel checks passed. A delayed response
  exposed a dropped second list drag. The browser now keeps that displacement
  while its viewport and owner still match. Relative wheel commands still
  expire. A forced delay delivered the first matching frame after 2,259 ms
  of host time and both 65 and 60 pixel drags were accounted for.
* The same staged profiles measured 3,991,632 bytes live and 4,456,448
  bytes for release before signing. Both linked the routing owner and the
  same private ABI. The latter size includes release alignment.

## Touch, menus and the first page plans

The display owner collects edges in a bounded queue. Overflow loses the
capture. It never interprets a truncated gesture as a tap. Rust tracks
press, wake, release, drag, menu history, viewport, zoom and highlight
against the displayed controls, source generations, configuration and
image serial. LVGL still owns input and all display resources. The SVG
view and emulator retain their different wheel rules.

[Home, Settings and the two handset views](../rust/app/panel/src/pages.rs)
use generated fields and the existing drawing operations. The first pass
checks capacities and the second fills borrowed command and text buffers.
The host comparison found two differences before switching. The picker
needed the panel's installed roles and the empty editor preview needed the
thumb at its initial position. Both have explicit coverage.

* The input comparison (`tests/migration/page_inputs.cpp`) checked 673
  raw plans and 639,517 targets. The geometry suite checked 2,190,240
  individual positions. All 76 native tests passed including 317 pictures
  through four paths. Native and RV32 builds rejected deliberate key,
  settings, page field and layout mismatches.
* The same 19-step trace retained its command and pixel checksums. The
  original native path took about 34 ms, the recorded C++ planner 10.51 ms
  and the switched pages 10.65 ms on this host. The recorded cases both
  used the same renderer. Treat the small difference as noise.
* In ESP-EMU the preceding recorded planner measured 81.5 and 163.4 ms
  median from injection to pixels for 20 and 96 ms taps. The first Rust
  run measured 83.6 and 164.4 ms. A repeat measured 88.1 and 161.8 ms.
  Each caught 9/9 at each duration. For 20 ms taps on the repeat the
  median from captured release to decision start was 91 us, to decision
  end 721 us and to last flush 34.54 ms. The remainder includes contact
  duration, sensing, scheduling and the emulated scan.
* With zero or one SVG viewer both runs showed 15 changes per swipe and
  no unread samples overwritten. At two viewers they showed 15 and 13
  changes with 0 and 2 overwritten moves, respectively. The preceding
  planner showed 14 changes and 1 overwritten move. Maximum gaps were
  83 and 100 ms versus 100 ms previously. The final scroll position
  matched. This remains a contention case to track on hardware.
  These are guest measurements, not physical display latency.

The live and release builds linked the same contract at 4,041,488 and
4,456,448 bytes respectively. Panel, Webmin, room and handset scenarios
passed with synthetic peers and temporary flash.

## Installed maps and artwork

The storage owner still approves and activates RMT2 banks. The public
reader binds and filters the original layout, fits the SVG with TinyXML-2
and records its new digest. The generated command catalog (`rust/bindings/handsets.py`)
originally fed the standalone C++ reader and Rust. After the library
port both paths use Rust. Edit the shared vocabulary there and rebuild.
There is no longer a separate C++ catalog to regenerate.

The dial now prepares one immutable profile and region index per selected
role. Rust checks role, family, identifier, revision, slot order, unique
button IDs, resolved actions, captions and geometry. A Webmin press, a
named key and a local touch use the same index. Opening a picture
re-inflates the pair from flash but only parses the SVG. This keeps the
uncompressed originals out of the resident catalog. The owner compares
the active bank generation and the SHA-256 of the entire compressed
record. A change away and back still revokes old opens. The display
holds a separate serial for each drawing and pins the previous one
through publication. Neither native handle crosses the ABI.

* Contact tests (`tests/migration/contacts.cpp`) counted one map load
  for repeated opens, no SVG for a key lookup and no dispatch after
  revocation. They cancel inside an opener, test missing art and reject
  duplicate, unknown or stale bindings. Renderer tests (`tests/migration/pictures.cpp`)
  tracked the last reference across replacement and close.
* [The standalone remote test](../tests/standalone/check_remotes.mjs)
  repaired a pair, changed TV and disc filters and verified every vertex
  of a held 20-point button after it moved up 328 pixels. On release
  there was one denied action. Reopening and booting retained the
  approved choices. The room test separately sent a real simulated LG key
  once. All 76 host tests and the unchanged command and pixel trace passed.
* On the LG MR26GA test input the 596,480-byte strip cache and two
  forced fallback cases all reopened and closed. With no large block or
  a failed third canvas, every partial canvas was discarded before its
  pixels. The direct path completed in 478 and 479 ms from the first
  decision to last flush versus 286 ms cached. These are ESP-EMU samples.
  The regular live and board profiles linked at 4,047,696 and 4,456,448
  bytes before signing. See also [graphics qualification](p4-graphics.md).

## All display consumers

RUST-12, 28 December 2026. The [planner](../rust/app/panel/src/pages.rs)
now publishes the drawing and valid targets for all 15 page kinds.
Receiver, observer, playback and the limited step trial share readout
helpers. Scenes, Favorites, the keypad, direct remote, Settings, pairing,
shortcuts, browser lists, Network, the Home ring and both handset views
use the same controller in the room, previews and demos. The public
Network plan contains the login instructions. The physical
password card (`hardware/main/room/password_card.h`) retains its own
LVGL target and lifetime above the shared display.

* Generated inputs (`rust/bindings/pages.py`) carry the active view's
  typed columns and optional row spans. Check every span before the
  sizing pass. A short destination reports requirements without
  overwriting the previous frame. A controls-only pass does no fitting.
  A page or binding change cancels a held target even when its caption
  does not change. Disabled circles and navigation bars can mask lower
  targets. A demo that scrolls by row changes the event mode without
  mutating the published hit map.
* Presenter (`src/ui/presenter.cpp`) runs both replays and owns the
  pinned artwork. The room supplies its session. A standalone FaceView (`src/face.cpp`)
  creates a private owner on first use. A preview uses its own owner
  and clock. Browser JSON lives in dial_vectors.cpp.
  The old recorder, 13 native page sources, overlay painter and duplicate
  touch handler were removed. The independent floating-point hit oracle
  is confined to tests (`src/tests/tap_reference.h`).
* The display-only archive takes the same PLAN, MENU, TOUCH, SNAPSHOT and
  frame events without any equipment imports. Run
  `python -B tests/module_reuse/export.py --face` after a native Release
  build to compile a fresh consumer with only the display sources, Rust
  workspace and LVGL. The seven core and 22 planning tests also passed.
  Deliberately broken contract probes failed on MSVC and RV32. Clean
  probes and the isolated display example passed on their intended targets.
* Before deleting the original renderer we compared **771 raw plans and
  4,395,179 sampled targets**. The layout suite (`tests/migration/page_inputs.cpp`)
  retains the resulting checksums. The pixel suite (`tests/migration/pictures.cpp`)
  matched 317 frames at each of 50, 96, 128 and 466 rows per band,
  including the public projection, clipping, partial repaints and
  unchanged frames. It checks the original pixel and command checksums
  excluding Network's variable build stamp. Network still gets the
  live panel and viewer comparisons. All 76 native tests passed after
  removing the old renderer. The host replay matched the original
  inputs, command responses and RGB565 frames.
* ESP-EMU panel, viewer, remote, editor and access peers passed. These
  cover lost contacts, reversal, stale owners, remapped buttons,
  unchanged labels, drafts during use, an approved change after reboot
  and the local-only password. The live and physical release maps agree
  on ABI `81e012956444b8e4`. The live image was 4,030,288 bytes and the
  unsigned, padded release was 4,456,448 bytes. The latter leaves
  1,830,912 bytes after allowing a signing sector. No board was flashed.
  The IDF link resolves pending C/C++ runtime references before scanning
  the Rust archive. This keeps both `__popcountsi2` and `__bswapsi2`
  in the SDK's ILP32F multilib.
* The separately signed OTA rehearsal linked all five controller
  exports without `pk_avr_eval`. It passed HTTPS interruption, USB
  cancellation, rollback, a full 6 MiB drive copy, a distinct same-version
  rebuild and serial recovery after both slots failed. The actual USB
  client also passed approval, cancellation, expiry and reply loss in
  ESP-EMU. Keys, credentials and flash were disposable. The live
  firmware still has its own qualification and upload work.
* In four paired Release samples per build we alternated the saved
  original executable and current build (ABBA twice). The medians of
  the [benchmark](../tools/bench.py) samples in microseconds were
  111.62 to 63.89 for Home exchange, 82.53 to 24.84 idle, 70.70 to
  42.74 for Settings exchange, 3046.38 to 3192.07 for Home render,
  293.54 to 297.58 for Settings render and 2.075 to 2.268 for level
  round trip. Both render ranges overlap. These are host costs at this
  checkpoint. Keep the original baseline for subsequent comparisons.

## Artwork cache trials

PERF-10, 28 December 2026. Reproduce with the instrumented live profile
and `node tests/migration/artwork.mjs EMULATOR MERGED_BIN`. The
[runner](../tests/migration/artwork.mjs) reopens all six stock profiles
with their default and custom filters. It tests 1x, 1.5x and 2x, forward
motion, reversals, sideways and diagonal pans, a physical pointer event
in the emulator, release and close. Pressure and failure of the third
canvas use a shorter path of four positions before the button check.
The [trial modes](../rust/app/product/src/device/timing.rs) run only
in a timing build. The production path
retains its five 466 x 128 strips and direct fallback.

Each row aggregates 12 runs of one mode. Work includes demand and
speculative paint time in emulated seconds. The two worst times are
from decision to last flush in emulated ms across all positions in
that direction. Hold is median touch-down to last flush in emulated ms.
No physical throughput or touch-to-light estimate follows from these
timings.

| Mode | Cache bytes | Demand fills | Ahead used / made | Work (s) | Worst vertical | Worst sideways or diagonal | Hold |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Five strips | 596,480 | 1,668 | 0 / 0 | 65.07 | 121 | 277 | 9.1 |
| Safe spare | 596,480 | 1,655 | 78 / 167 | 70.49 | 132 | 277 | 9.4 |
| Six strips | 715,776 | 1,572 | 96 / 366 | 74.57 | 170 | 277 | 9.1 |
| Width 560 | 716,800 | 1,005 | 0 / 0 | 41.58 | 127 | 292 | 9.4 |
| No large block | 0 | direct | 0 / 0 | short | 416 | skipped | 31.7 |
| Partial allocation | 0 | direct | 0 / 0 | short | 416 | skipped | 31.9 |

* Both ahead trials retained identical RGB565 positions. They discarded
  54 and 178 prepared strips during reversals alone. Preparing in the
  same display turn increased total work and the largest vertical delay.
  No additional slot or speculative work ships.
* Wider strips cut sideways and diagonal fills from 1,276 to 613 but
  changed up to 1,055 pixels in one frame, up to seven per row.
  The worst delay also rose. Treat width 560 as a board experiment for
  PERF-04 and PERF-13. Require edge and label inspection and stable
  clipping before enabling it. The ARGB8888 scratch allowance alone
  grows from 238,592 to 286,720 bytes. An outstanding display reference
  must release the old drawing before its buffer can be reused.
* Both allocation failures fell back cleanly. Direct rasterization
  differed by up to 190 pixels and 33 per row on the sampled positions.
  Median opening feedback was about 330 ms versus 214 ms with the
  regular cache. All 72 opens and closes accounted for their drawing,
  matched projected geometry and the pressed polygon, and did no
  key-map reparse. The trial tracks disposal of canvases and unused
  fills. Free-heap recovery, DMA contention and actual light remain
  physical checks.

### Inspecting cache pixels

PERF-04. Keep five 466 x 128 strips and the direct fallback. Width 560
preserved the sampled lettering and saved fills, but used 120,320 more
cache bytes and increased the worst delays in the longer trial above.

Run the timing image in ESP-EMU with
`node tests/migration/artwork.mjs EMULATOR MERGED_BIN --inspect=folder`.
Add a profile ID after the image to narrow the run. Add `--short` for
only the default filter. The [pixel comparison](../tests/migration/artwork_pixels.mjs)
writes JSON for every position and PNG sheets for selected extremes.
Read each sheet left to right as stock, wide, direct, wide differences
and direct differences. Red marks changes of any size. Yellow marks
changes where omitting handset text from the stock render changed the
pixel, including antialiased edges. This mask excludes the app header.

Six profiles with both filters gave 150 matched views. Each included
center, vertical, lateral and diagonal positions at 1x, 1.5x and 2x.
The LG and Shield runs added the footer at 1x to cover lettering on
icon-heavy layouts. All 48 opens matched the projected button polygon
on press, then released and closed without a key-map reparse.

| Compared with stock | Views with visible changes | Most changed pixels in one round view | Changed label pixels out of 121,379 | Largest channel change | Longest run at a strip edge |
| --- | ---: | ---: | ---: | ---: | ---: |
| Width 560 | 40/150 | 893 | 0 | 74 | 2 |
| Direct under forced pressure | 129/150 | 243 | 1 | 17 | 48 |

Count pixel centers within radius 233, expand RGB565 channels to 0-255
and check both rows bordering each moving 128-row strip boundary for
contiguous horizontal differences. Counts include repeated views of
the same labels. They measure disagreement with stock, not correctness.

* LG AI MR26GA custom, 2x forward (frame 9) had 1,017 wide differences
  in the square buffer. The 893 inside the circle followed vertical
  shading edges and changed by at most 8 per channel. This shorter path
  samples different positions from the earlier 1,055-pixel result.
* LG MR23GN custom, 2x forward had the only wide change above 9, at
  the left rim (0, 246). Inspect clipping there on hardware. With the
  default filter at 1x forward, direct and stock differed along 48
  adjacent pixels at row 384 on the center button, by at most 9.
* The one direct label difference was on Panasonic N2QAYB001206
  default, 1x forward, by 9. Check the button and label on the panel
  before judging whether either difference is noticeable.

The runner logs free memory and largest blocks in bytes in each
`art` record. Sample before opening from the chooser, take the lowest
sample per counter through release, then sample again on Home.
Default-filter replays on Denon RC1262 and both Panasonics showed
207,543 free internal bytes and a largest internal block of 155,648
throughout the open samples. Free internal bytes matched before and
after. The table gives sampled free PSRAM in bytes.

| Profile | Stock low | Wide low | Direct low | Stock before | Stock closed |
| --- | ---: | ---: | ---: | ---: | ---: |
| Denon RC1262 | 30,879,040 | 30,764,280 | 31,485,892 | 31,563,580 | 31,551,540 |
| Panasonic N2QAYA000217 | 30,883,824 | 30,768,968 | 31,490,596 | 31,552,608 | 31,540,236 |
| Panasonic N2QAYB001206 | 30,857,028 | 30,742,164 | 31,463,764 | 31,550,188 | 31,538,124 |

Most PSRAM returned on close. The chooser and Home are different
screens, so the remaining gap alone cannot establish a leak. Samples
can miss transient raster allocations. Repeat on hardware with Wi-Fi
and touch active, compare successive closes on the same screen and
measure time to visible feedback before changing the cache.

## Setup and credentials

The [Rust gate](../rust/app/policy/src/approval.rs) issues a single-use
approval bound to an open setup window (or the dial), the settings
generation and the request. A newly opened window retires the previous one.
The pairing owner (`hardware/main/room/remotes.cpp`) checks the actual
browser, candidate, selected device and generation again before saving.
Only the native side sees addresses used for replacement, the code,
password, token, certificate, session cookies and device keys.

- The [access run](../tests/standalone/check_access.mjs) exercised a new
  identity, reveal at 28 seconds and removal at 30, early hide, browser
  isolation, public files, retry limiting and a reboot. Its optional
  `--expiry` run left the guest clock running with no polling through the
  five-minute setup and fifteen-minute login intervals. Both expired.
  [Shield](../tests/standalone/check_shield.mjs) also passed with
  `--expiry` after the code window elapsed.
- [Discovery](../tests/standalone/check_discovery.mjs) searched and approved
  from the local screen. [Room](../tests/standalone/check_room.mjs) exercised
  failure, cancel, logout, ownership transfer and a settings change while a
  TV prompt was pending. Reboot retained a saved link. A failed replacement
  left the receiver intact and a confirmed replacement cleared its limit.
- Worker order (`tests/migration/worker.cpp`) held a request inside the
  preflight read while applying the cancellation and epoch changes from
  the station hook (`hardware/main/physical/board.cpp`). It rejected the
  displaced approval before and after reopening, allowed a fresh ticket and
  delivered only the new receiver job. Actual AP loss and recovery remain
  part of the installed test.

## Assistant and feedback

[Assistant policy](../rust/app/policy/src/assistant.rs) resolves the public
assignment class, active operation, origin, slot, requested value and
observation. The native worker rechecks the current assignment and source.
It performs a targeted read before a power write, skips an unchanged goal
and reads the result separately. A transport acknowledgement alone cannot
confirm hardware state. Activation of a lighting scene has no invented
power readback.

The [independent HA peer](../tests/standalone/check_assistant.mjs) logged
read-only discovery, lamp and scene actions, a discarded brightness request,
IR listing without transmission, an ambiguous lost response, account
removal during a request, fresh assignments and USB token replacement.
The drive entry was cleared. Rebooting and inspecting the assignment map
issued no service calls. The [scene peer](../tests/standalone/check_scenes.mjs)
held a switch request while LG, recording, Webmin and scrolling progressed.
Cancel prevented follow-on work. Shared outlets stayed powered across a
Disc to Shield transition. The Rust sequence tests additionally cover
required and optional outcomes.

## Observers and routing

[Monitor state](../rust/app/policy/src/monitor.rs) scopes Cast observation
to a route and receiver recording to a bounded interval. The host stores
the actual samples and enforces the export owner. A missed optional HEOS
read cannot change a playback destination. The Shield peer changed apps
and receiver input while HA was held and HEOS was absent. The
[receiver peer](../tests/standalone/check_receiver.mjs) checked reconnect,
lost responses, stale levels and redacted export with another browser.

| Capability | Authority in the live build |
| --- | --- |
| Named handset | Its configured device and supported key only |
| Shared player | Active input and app or session, subject to fresh routing facts |
| LG and Shield | Separate paired webOS and Android TV clients |
| Cast and HEOS | Optional read-only observations |
| Panasonic UB420 and UB450 | No direct IP key transport. Use a reviewed supported IR assignment where available |
| IR | Selected HA emitter, group and allowed key. Disabled or unassigned paths refuse |
| HID | Host exercises and separate demo. No armed production keyboard output |

See [player selection](player-navigation.md) and [handsets](full-remotes.md).
Physical IR delivery, device-specific buttons, radio behavior and installed
device feedback still need room tests.

## Integrated device owner

The first complete switch used binding `afb387c3bf89d12b`. Live ESP-EMU was
4,043,104 bytes. The linked release was 4,456,448 bytes with 1,830,912 bytes
free in its app slot. Both used the same controller and real device clients.
The [15 standalone scenarios](../desktop/firmware/tests/standalone.py)
passed on that live image with disposable state and independent peers.
They covered USB, access, panel, view, editor, remotes, receiver, compression,
level, discovery, room, scenes, assistant, Shield and host isolation. The
long expiry cases above were separate runs. This milestone precedes the
document service switch. Final link and recovery measurements must use
the later integrated image.


## Public document comparison

The internal document protocol is version 1. The public wheel is version 4.
The file table (`rust/bindings/documents.json`) supplies the exact 23
names, live and template paths, help, menu order and 98 keyboard usages.
One isolated session borrows text and scratch for one request at a time.
It has no receiver, queue, private account, bank writer or clock connected
to a real room. The C++ side retains the original strings while Rust
borrows them. A rejection cannot publish part of a decoded tree.

| Input | Decision and owner | Checks |
| --- | --- | --- |
| Display | [Settings](../rust/app/policy/src/documents/settings.rs) applies the public field list, theme, seconds and minutes. Separate options permit partial settings. | Whole-number timers, optional color roles, allowed font sizes, remote minimum up to 466 pixels |
| Room | The same module checks worker limits, version and level calibration. The native host keeps account links separate. | 125 through 60,000 ms per attempt, 1 through 20 attempts. Level steps are half dB. The minimum must be below the maximum. The live ceiling must be above -80 dB. |
| Scenes and named switch groups | [Properties](../rust/app/policy/src/documents/properties.rs), [switches](../rust/app/policy/src/documents/switches.rs) and [targets](../rust/app/policy/src/documents/targets.rs) keep the public references for export and produce resolved goals in dial order. The Denon library converts its own option tokens. | Unique scene IDs, All off at zero, references, ordered phases, strongest requirement and longest delay, guard conflicts, codec branches and input eligibility |
| 13 named pages and shortcuts | [Action reader](../rust/app/policy/src/documents/actions.rs), [allowed controls](../rust/app/policy/src/documents/controls.rs), [content](../rust/app/policy/src/documents/content.rs) and [geometry](../rust/app/policy/src/documents/geometry.rs) operate on defaults plus the specified fields. | Required controls, scene overrides, hidden slots, half-open angles, protected switches, unavailable sources, keyboard modifiers, distinct shortcuts and title clearance. The tile check uses the planner's label point. |
| Six menu files | Resolve each source once. Use its slot for storage and the submitted row number for diagnostics. | Duplicate or unknown menu, visible exit, four-row window, even dimensions and clearance |
| Selected handset | [Profile](../rust/app/policy/src/documents/profile.rs) validates role, revision, permitted actions, overrides and tag policy against source order. [Assets](../rust/app/policy/src/documents/assets.rs) checks the four RMT2 slots before activation. | An omitted filter hides app shortcuts. An empty list hides nothing. Any matching tag hides a key. Require one visible key. Check the original map before applying an override, including on hidden keys. The native XML owner fits the footer and updates the digest. |
| Maintenance pages | [Setup](../rust/app/policy/src/documents/setup.rs) can reposition compiled controls. The host retains the action, caption, confirmation and persistence. | All 12 pages, bounds, minimum tap size, duplicate IDs, overlap and the cross-page Back versus installation check |

The normalized layout check borrows 280 signed words once per load.
Each action returns two 32-bit words. A shortcut trigger uses three.
Per-key visibility and override decisions take one byte each. The native
emitter owner validates learned destinations and commands and substitutes
a presence bit for the profile operation. The source drawing stays native.
Change the control table (`rust/bindings/controls.py`) to add an action
and run `python -B rust/bindings/controls.py --write`. The binding test
compares that standalone header and the corresponding handset header to
fresh generation. A new caption or readout normally follows the existing
page planner's field table.

### Results before switching the file reader

* Decoder (`tests/config/decoder.cpp`) ran 38 cases against the
  existing stream reader and Rust. The bounded reader accepts comments
  only when requested. It preserves a leading BOM, checks UTF-8 across
  the whole input, rejects duplicate decoded keys and applies the same
  depth limit. A raw zero can no longer hide bytes after a valid value.
  Escaped Unicode zero remains a JSON string value. Numbers preserve
  signed, unsigned and real categories. A scalar or positional array
  accepted as JSON still has to satisfy its section schema.
* Wheel fixtures (`tests/config/wheel_files.cpp`) compared all 46
  factory strings byte for byte and checked the normalized result,
  including large compact pages. The file maximum is 8,192 bytes.
  The combined record and a complete Pages draft can use 16,384 bytes.
  Test expansion after defaults as well as raw input. The 25 display
  and room comparisons checked exact diagnostics and accepted bounds.
* A frozen pre-switch `puck_config` produced the same output, status
  and errors in 141 switch cases and 895 `compile-dial` cases. The
  latter used the linked factory wheel, every offered action by slot,
  malformed alternatives, each menu source, reversed menus and edits to
  radii, coordinates, sizes and angles. Both accepted 244 and rejected
  651. The SHA-256 of the ordered status bytes, standard output and
  standard error was
  `a267ea5652f6a686f91bd5eac52af765918444c56dc1dfcc7748e51f4c0c1afb`.
  This is a one-time migration comparison. Ongoing tests use checked
  expectations without carrying a second product implementation.
* [Rust document tests](../rust/app/policy/tests/documents.rs) include
  tiny output buffers, stale values, aliases and branch eligibility,
  controller-only destinations and every physical tag. The native bank
  cases exercise length overrun, trailing data, wrong physical slot,
  dimension and revision mismatches, changed digest and generation.
  These tests use synthetic bytes. The subsequent firmware tests use real
  compressed pairs with temporary flash.


## Isolated editing and rehearsal

All nine [document operations](rust-migration.md#document-service) use
one generated request and report. The generated facade source (`rust/bindings/documents.hpp.in`)
decodes typed results and keeps native storage alive until the end of a
call. The private environment accepts document requests and isolated page
preparation. Device events and document events reject the wrong owner.
The smaller build needs no AVR callback.

| Operation | Input and output | Check |
| --- | --- | --- |
| load | Bounded JSON or JSONC to a typed tree or a section projection | 38 decoder cases, comments, duplicate keys, embedded NUL and UTF-8 |
| render | File index and validated subtree to a current file or factory template | 23 pairs, including compact fallback on oversized page formatting |
| replace | Reviewed base, expected generation, edited section and new text to a merged public tree | Each section at its limit and one byte over, stale before malformed input, private fields rejected |
| editor | Public capabilities and slots to a property or control menu | Checked menu order, alias, missing source, unsupported assignment |
| preview | Home variants, available Settings rows and handset capability to 6 through 21 jobs | Four named Homes, scrolling Settings, Network, Handsets, Viewer and insufficient output |
| profile | Public selection, button IDs and tags to an ordered override mask | Unknown ID, hidden command, incompatible profile |
| assets | Native header and checked metadata to a bank plan | Bounds before inflation, matching public profile, dimensions, content digest, generation |
| setup | Public layout to a bounded list of form rows and choices | Independent maintenance layout tests |
| plan | Resolved target, synthetic samples, in-flight action and time to a hypothetical decision | Reject a device owner, a backward clock, invalid operation, short or aliased buffers and a cancelled run |

The [replacement rule](../rust/app/policy/src/documents/replacement.rs)
allowlists four review units. It checks the room before combining it
with pages, display and scenes. A room edit replaces the previous room
members, so omissions do not silently keep stale values. The native host
runs linked projections and verifies the next export. A final whole-wheel
comparison uses the normalized public values. Object order and equivalent
numbers do not change the list. Array order, removed fields and added
members do. Changes are reported in display, pages, scenes, room order.
Both parser workspaces are caller-owned and reused to return the complete
proposal. The host rechecks the captured revision under the room lock.

[Preview jobs](../rust/app/policy/src/documents/preview.rs) are 24 bytes
each. At most 504 bytes of schedule are returned. Each preview has its
own session and a fixed time sample. The host borrows the display only to
use the same text measurements as the live panel. A job resolves a draft
slot, never a live object address. The editor materializes each command
group before advancing. A 503-byte result buffer cannot publish a partial
maximum schedule. [The editor test](../tests/standalone/check_editor.mjs)
accepted a 16,384-byte draft, rejected 16,385, previewed all four named
Homes, refused a missing scene and left both the dial and files unchanged.
It saved the first shortcut, changed its binding and verified the new
value after a cold restart. [The stalled switch test](../tests/standalone/check_scenes.mjs)
previewed a different button layout while the first HA write was pending.
The original cancel was still valid. No subsequent action was issued.
These are disposable emulator runs with synthetic peers.

The scene adapter (`modules/room_sim/scenes/scene_planner.cpp`) now
uses the same [sequence](../rust/app/policy/src/scene.rs) for the device,
headless simulation and the board demo. A dry run has a separate monotonic
clock and no delivery capability. Native Denon comparisons happen against
the existing typed reading. Each sound choice passes four 32-bit fields
for property, branch, setting slot and match status. This removes a
reverse call and a second conversion of the receiver reading from each
scene poll. Live clients still use the separate generated AVR hook for
other operations.

Before removing the previous planner, a copy of its console executable
was retained outside the checkout. The two programs agreed on every
byte of standard output and standard error and the exit status for 356
synthetic invocations. There were 243 successes, 107 expected stops and
six usage or validation failures. Inputs included [the console suite](../tests/config/plan.py),
50 pairwise goal reports and 198 combinations of six switch states,
three replacements and eleven interruption times. The comparison
included both sides of the 125 ms polling boundary. The core-only tests
passed 7 of 7 and plan-only passed 24 of 24, with no downloaded Cargo
dependencies. The optional 19-step rendering trace now verifies a single
Network build stamp, then normalizes only that string to the reference
date outside the timed interval. This keeps comparisons stable when a
build spans midnight or comes from a different checkout.

## Activated files and recovery

The same Rust [document service](../rust/app/policy/src/documents)
now reads the factory sources, public USB files, maintenance sections,
Webmin edits and the public part of the desktop configuration. Its
generated list (`rust/bindings/documents.py`) also supplies the
projection used by the switch planner. The CLI checks 8,192 bytes per
source before parsing. The factory export matched the 19,702-byte
pre-switch output. Tests cover exactly 8,192 and 8,193, duplicate keys,
deep input, a large private overlay and credentials omitted on export.
Private account parsing still belongs to the native host. The public
projection passes through the same bounded checks as a standalone file.

Only integer wheel version 4 is supported. The old scene converter is
gone. An existing version 1, 2 or 3 file, floating version 4.0, string,
null or unknown version is rejected before editing, restoring a backup or
changing individual connections. [Config tests](../tests/config/settings.py)
check the original bytes. Keep an existing local file and use a fresh
path with `--config`. The connection-only shape has no wheel version.
The desktop emulator uses a fresh protected `controller.dpapi` in
`%LOCALAPPDATA%\MediaPuck\ESP-EMU`. It leaves `flash.dpapi` in place.
Read the new Webmin password locally, sign in and pair equipment again.
No PC application transfers credentials or imports an earlier profile.

### One approval and one activation point

1. The host separates protected setup and credentials from the wheel.
   Rust validates the public document and matches the public selection
   to the proposed asset directory. The host verifies the actual
   decompressed assets. Each approval binds the generation, active bank,
   old record, installed pack, proposed record and proposed pack.
2. WheelStore (`hardware/main/storage/wheel_store.cpp`) checks that
   base again before staging and before activation. A change of bank
   first protects the current selector in `wheel_good`. Ordinary timeout
   and shortcut edits keep the existing bank. A repair while running
   from the fallback first reinstates the known-good selector. Power
   loss after restoring the broken slot cannot revive its old settings.
3. There are two 128 KiB banks. Write and read back only the inactive
   bank. The one activation write is `wheel_v2`. A private selector holds
   the slot and the SHA-256 of its exact packed bytes. Role names and
   artwork versions alone cannot distinguish a changed visibility filter.
   The selector has a separate 128-byte allowance beyond the 16 KiB public
   limit. It is never present in a USB file or browser draft.
4. Boot validates the selected pair into temporary state and falls back
   to the last approved combination on failure. The failed files stay
   available for inspection. Repair requires another review. A transient
   NVS error never grants write permission. When the SDK drops a damaged
   blob during a CRC check, only confirmed absence of both primary and
   backup allows an explicit USB repair. The reset journal and separately
   confirmed stock restore are native.

| Evidence | What was exercised |
| --- | --- |
| Native fault injection (`tests/migration/flash/activation.cpp`) | Production store and Rust policy with simulated flash. Stale token, source or pack changed, stage, backup, activation, readback and interrupted repair. A reappearing selector cancels a proposed repair. |
| [Live image](../tests/standalone/check_activation.mjs) | Boot with zero, 4,096 and all 131,072 staged bytes before activation. After activation try a missing, corrupt and well-formed wrong bank with the same role and revision. Check the previous buttons, unchanged files and a successful repair on another reboot. |
| [Protected host](../tests/standalone/check_host.mjs) | One disposable device identity, a private pair and six stock pairs, edited files, refused stale USB editor, failed repair and late writes. Only the reviewed pair was replaced. |
| [Signed rehearsal](../desktop/firmware/tests/updates) | Boot both slots, replace and reject images, interrupt USB and drive copies, roll back before confirmation and after failed touch startup, recover after both slots fail. Serial recovery retained Wi-Fi, display settings and FAT. The 60 to 120 second change and first shortcut save left 2,252 bytes minimum task stack on the signed emulator build. |

The signed image uses disposable test keys. Its dashboard and updater
are separate from the live controller. FW-04 and physical update,
rollback, credential and boot checks remain open. The low stack
measurement is specific to that demo and task.

## Live editing and ownership

A page edit carries an opaque token for the current boot, saved wheel
and equipment configuration. Check on submission and again after the
unlocked draft work. A local timeout change invalidates the draft
without expiring handset artwork. The [live test](../tests/standalone/check_editor.mjs)
changes 60 to 120 seconds on the simulated touch panel. The previous
firmware accepted an older editor at that point. The fixed image returned
409. A new editor saved a shortcut and changed its action. Removing the
public display, Home and shortcut copies before reboot still recovered
all three from approved flash.

The P4 owns the login, local input priority, browser grants and final
dispatch. A rejected browser action cannot take control away from an
accepted one. Accepting Home while already on Home spends the control
version without forcing a new paint. A layout, filter or role change
cancels a held contact. A late completion cannot reopen a dismissed
handset. The [two-browser run](../tests/standalone/check_ownership.mjs)
replayed an obsolete release after takeover, filter replacement,
a same-label action change and logout. There were zero stale commands
and exactly one fresh LG Up. The packed dashboard test exercised slow
reads, local SVG movement, hidden-tab pause, resume, stale receipts,
and [the handset dialog](../modules/local_admin/tests/handset_dialog.mjs).
Access, remote settings and room tests used new logins after reboot.
A locally confirmed reset kept pairings and login. Replacing a receiver
required the old address and discarded its old volume limit.

### Failed export and independent edits

[The rejected-write test](../tests/standalone/check_export.mjs) forces
the virtual USB drive to refuse a changed shortcut. Before the fix the
controller had committed the shortcut, reported a failed edit and then
imported an empty list on reboot. The virtual media adapter (`hardware/main/virtual/drive.cpp`)
now remembers the digests of the exact stale public files on write
failure. The next boot with those bytes keeps approved flash and retries
only missing copies. The original files stay intact until the write
succeeds. A subsequent USB edit has different bytes and goes through
ordinary validation. Both branches passed from the same interrupted
snapshot, including a second rejected write. The physical board reviews
a drive on eject and needs no virtual retry record.

The first signed case sweep passed 16 of 20 against one earlier image.
The other four passed separately after the CRC repair, waiting for the
theme line and the first rendered frame, and rebuilding the shortcut
image with its new stack probe. The final integrated run below is the
place to compare matching images.

## Tool and demo ownership

RUST-17. See [the caller register](rust-ownership.md#caller-review) for
the inventory, including deliberate native dependencies. The full
native run passed all 79 tests. Independent core and planning builds
passed 7 and 25 tests respectively. A direct `dumpbin /dependents`
check found only the Windows kernel and C/C++ runtime dependencies
on the Release builds of `puck_receiver`, `puck_plan`, `puck_config`
and `puck_remote_check`. The dependency scan complements the peer
tests and [firmware link check](../tests/migration/firmware.py).

* The planner (`desktop/simulator/plan.cpp`) owns a document rehearsal
  and independent mock devices. It does not construct a mutable desktop
  Room. The private comparison operation cannot advance the rehearsal
  clock, even with a far-future observation. CLI stdout, stderr and
  status agreed in 356 runs against the pre-switch executable, including
  198 interrupted plans. There were 243 successes, 107 stopped plans and
  six invalid invocations. The comparison digest was
  `76e134308f6e778d13f59615523eb8d923236a88fb99365d6eb25c54a7f4975f`.
  Dropping UI and IR browser inputs reduced the isolated plan executable
  from 1,093,120 to 989,184 bytes at that checkpoint. The later full
  build with the shared policy measured 1,046,016 bytes. Use like
  profiles when comparing tool size.
* The public receiver reader (`desktop/denon/replay.cpp`) accepts
  `--replay` only. Private input, malformed records and removed live
  command arguments cannot start a session. The 168,960-byte executable
  has no Windows receiver transport. Native Denon library comparisons
  and read-only export stay available. The independent live trial
  retains its explicit arming and final transport guard.
* [Demo volume](../rust/app/sim/src/rehearsal.rs) and
  [the one-step trial](../rust/app/policy/src/trial.rs) use distinct
  controller modes. A demo cannot submit a live write. Arming the trial
  is transient and a second turn cannot resend the command. Each
  Windows fault case starts fresh. All eight P4 responses passed.
  The first loopback exposed a difference when a new level and a
  timeout arrived in one call. The log now emits the original timeout
  and only then the new reading, with controls locked. The read-only
  board test passed 19 touch reports and nine pulses. The HID demo
  matched 88 native frames and passed pairing, repeat, disconnect,
  player selection and restart.
* [Shortcut editing](../rust/app/policy/src/shortcuts.rs) uses the
  existing owner. Capture, manual selection, duplicate handling in
  either order, cancel, deletion, failed-save retry, the 400 ms Ctrl
  hint and the ten-second listening deadline run there. The generated
  bridge reads saved key codes without constructing a list per press.
  Keyboard and panel eligibility share [one Home rule](../rust/app/panel/src/pages/home.rs).
  A shortcut passes a 28-byte input and receives one 32-bit key. The
  editor can request a save but cannot execute equipment actions.
  Renaming the native trigger failed the generated checks under both
  MSVC and the P4 compiler. The earlier signed menu run left 2,252 bytes
  of task stack at the first save.
* The unsigned demos originally inherited an SDK setting that disabled
  C++ exceptions. The [dedicated defaults](../hardware/sdkconfig.demo)
  now match the checked presenter and each variant keeps its own SDK
  configuration. The SDK owns final linking in all profiles.

The trial and demo imports are generated from the same workspace as
the production device. The four isolated crate package tests passed.
There is no per-button export, per-row callback, alternate room server
or old controller selected at runtime.

The default unsigned image also saved all six display choices, rebooted,
restored defaults and replaced a running scene with both outlets on.
A fresh consumer exposed a missing document schema in the export list.
After adding the schema explicitly, `tests/module_reuse/export.py` passed
all nine native tests and `--face` built the display in a separate
directory and passed its press and release test. Neither test can rely
on the build tree for application sources. See the [caller review](rust-ownership.md#caller-review)
for retained native libraries and their responsibilities.

## Equipment and packet timing

28 December 2026. Follow the [optional firmware commands](benchmarks.md#equipment-and-contention).
Each peer is independent of the product client. The network fixture
forwards bytes to temporary loopback sockets. The P4 builds TLS sessions,
parses observations, grants permissions and owns the operation.
No companion process makes a control decision.

### Receiver comparison on ordinary images

Eight alternating half-decibel turns and one dropped reply used the
[same control](../tests/standalone/check_level.mjs) and an isolated
receiver. These are ESP-EMU milliseconds from rotary injection. Each
pair is median / p95. With eight samples p95 is also the maximum.
A body timestamp means the peer has the entire request. The level
change is a GET with no separate body. A result is the firmware's
reported outcome. Pixels are the first visible difference at the
emulator scanout, which is sampled separately.

| Image | Guard at peer | Command at peer | Readback | Result | Pixels |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original C++ | 50.4 / 60.5 | 65.8 / 75.5 | 75.8 / 85.5 | 100.9 / 110.7 | 304.3 / 333.5 |
| Integrated | 35.2 / 35.2 | 50.5 / 50.5 | 60.5 / 60.5 | 75.7 / 75.7 | 106.0 / 136.0 |

Both images sent exactly nine changes. Losing the ninth acknowledgement
caused one fresh read, no retry and no false confirmation. The read
arrived at 100.5 and 90.5 ms respectively. The integrated image then
revoked a tenth turn while its guard was pending. Editing the limit
kept the receiver at -40.5 dB. Separate direct handset checks changed
the level and muted once each. Stale diagnostics disappeared even
while quick zone polling continued. This measures the combined effect
of wakeup, controller, rendering and transport changes. An additional
traced build gave 50.5 / 50.8 ms for the change and 123.5 / 146.3 ms
for pixels. Keep probes out of product comparisons.

### Traced handoff and external observations

The tables use one integrated ESP-EMU profile with a fixed ring of
1,024 records. Eight warm commands per row, median / p95 in ms.
Firmware columns start at a turn or accepted Webmin input. Queue
measures dispatch to worker start. First is the first outbound TCP
payload for that worker and port, possibly a read. Effect is the
last payload needed for the command. Delivery includes final readback
where applicable. The last column has a different origin, from guest
test submission to the independent parser. Do not subtract columns
with different clocks.

| Operation | Eligible | Dispatch | Queue | First | Effect | Delivery | Peer |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Denon turn | 0.68 / 0.95 | 1.04 / 1.05 | 0.11 / 0.39 | 7.96 / 9.21 | 47.06 / 47.28 | 72.39 / 72.60 | 50.50 / 50.78 |
| LG Up | 1.24 / 1.25 | 1.37 / 1.38 | 0.14 / 0.27 | 1.93 / 2.05 | 2.31 / 3.07 | 3.45 / 5.08 | 15.06 / 25.32 |
| LG Quick Settings | 1.28 / 1.29 | 1.41 / 1.42 | 0.14 / 0.14 | 1.97 / 1.97 | 2.36 / 2.36 | 3.49 / 4.45 | 15.07 / 25.33 |
| Shield Up | 1.12 / 1.12 | 1.26 / 1.27 | 0.15 / 0.15 | 1.71 / 2.15 | 1.71 / 2.15 | 2.23 / 3.06 | 20.20 / 25.20 |
| HA lamp | 0.68 / 0.68 | 0.74 / 0.75 | 0.08 / 0.09 | 1.22 / 1.22 | 21.27 / 22.25 | 55.44 / 59.93 | 40.45 / 40.76 |

Each row produced eight effects. The eight receiver guards ran in
the same worker job as their writes. LG Up and Quick Settings each
produced eight rejects as well, using exactly the same submitted
versions a second time. Shield received eight complete key frames.
HA used 16 jobs for eight changes since a targeted guard is a separate
decision. One additional already-matched lamp did one GET and zero
POSTs. Losing a reply produced one POST and readback. A retired
account could not complete a pending change. These are distinct
outcomes even though the number of dispatched jobs alone could look
similar. An LG or Shield socket write cannot confirm a TV's visible
state. A peer receiving a key proves transmission only.

| Worker | First worker start to final completed job, ms p50 / p95 | Lowest remaining task bytes | Minimum free internal bytes since boot | Typical / maximum net blocks per window |
| --- | ---: | ---: | ---: | ---: |
| Denon | 71.13 / 71.35 | 16,172 | 210,512 | 7 / 13 |
| LG Up | 1.64 / 3.28 | 14,168 | 210,512 | 3 / 3 |
| LG Quick Settings | 1.64 / 1.65 | 14,168 | 210,512 | 3 / 5 |
| Shield Up | 0.72 / 1.54 | 14,108 | 226,936 | 4 / 5 |
| HA lamp | 54.54 / 59.03 | 14,036 | 226,952 | 3 / 3 |

Each boot includes other workers and its own login and setup. The
largest internal block was 184,320 bytes in all five warm groups.
These are whole-image snapshots, including bounded logs and the test
connection. Net blocks include persistent state and exclude
already-freed scratch. CPU cycles, allocation counts and memory
attributable to a single command cannot be inferred from them.

### Failure and recovery

* The [TV peer](../tests/standalone/check_room.mjs) read exactly
  `type:button\nname:UP\n\n` or the corresponding `QMENU` on the
  persistent input socket. The two TLS payloads were 35 and 50 bytes
  for Up, 35 and 53 for Quick Settings. The first Up after pairing
  took 15.04 ms at the peer. The first after socket replacement took
  15.05 ms. Dropping the socket itself sent no key. A local touch
  produced the first display band 3.90 ms after the captured down,
  release at 12.99 ms and first network data at 15.69 ms. A physical
  panel, finger, router and TV were absent.
* The [Shield peer](../tests/standalone/check_shield.mjs) challenged a
  fresh identity, rejected a stale prompt and verified the approved
  identity on reconnect. Pairing reached the prompt in 2.08 guest
  seconds in this run. A named Up arrived in 20.21 ms during a stalled
  HA read. A routed Play/Pause from the dial released at 55.98 ms and
  sent the single 36-byte encrypted payload at 76.76 ms after down.
  An app change, A-B-A notification, expired guard, local takeover,
  logout and changed receiver source all left the key count unchanged.
  A fresh press after restoration succeeded. Cast discovery and
  receiver diagnostics never had permission to issue the key.
* The [assistant peer](../tests/standalone/check_assistant.mjs)
  observed a targeted GET, POST headers, POST body and targeted
  readback. The four TCP payload sizes were 137, 195, 26 and 137
  bytes in the lamp test. Two forced builds differed in the
  IDF client (`modules/ha_enrollment/ha_https.cpp`) socket option.
  With the default, the median / worst firmware header-to-body gap
  was 41.824 / 191.822 ms. With `TCP_NODELAY` it was 0.406 / 0.406 ms.
  The two eight-command groups had median peer body arrivals of
  81.0 and 35.6 ms and median worker intervals of 88.0 and 53.0 ms.
  The direct fixture uses an explicitly allowed LAN HTTP endpoint.
  A real TLS peer and Wi-Fi still require their own timings.
  Both builds used one body per write. The option is best effort
  and cannot authorize replay. A first pair of identically linked
  images was discarded after comparing hashes.
* [Discovery](../tests/standalone/check_discovery.mjs) found four
  fixtures without pairing or writing. Cancel, browser takeover,
  logout and closed setup denied late approvals. In
  [scenes](../tests/standalone/check_scenes.mjs), local scrolling,
  LG input and receiver monitoring continued across a blocked HA
  write. Cancel did not reissue the in-flight request. Reboot and
  restoring credentials ran no scene. Installed model coverage,
  actual room limits, optical feedback and appliance confirmation
  remain with TV-04, SHIELD-02, CORE-19 and the board trials.

## Controller contention

Use [the fixed-time input driver](../tests/migration/contact.mjs) and
[the equipment runs](benchmarks.md#equipment-and-contention).
The controller and HTTPS handler share one room owner. LVGL has its
own lock. Every value below is measured inside ESP-EMU. A touch can
arrive before LVGL reads it. A browser can receive an acknowledgement
while drawing continues. No timing probe is in the normal release.

### Lock and save costs

The comparison begins at the integrated controller before the save
and frame changes. It isolates those changes from the earlier rewrite.
Each row reports p95 / worst in ms for the named window. A small
window makes p95 equal to the maximum. Durations include time waiting
on an inner lock. Do not add nested timings.

| Activity and window | Before | After | What was measured |
| --- | ---: | ---: | --- |
| Change limit during a held receiver guard | 458.0 / 458.0 | 73.4 / 73.4 | Tick waiting for the controller, 9 passes each |
| Save local timeout from 60 to 120 seconds | 1.37 / 223.80 | 1.38 / 77.92 | Tick holding the controller, 31 passes each |
| Save local timeout, same passes | 0.001 / 0.001 | 0.001 / 0.001 | Tick waiting for the controller |
| Save LG view position | 136.32 / 136.32 | 4.99 / 4.99 | One API hold per run, followed by 4 and 3 ticks |
| Same position change | 136.32 / 136.32 | 4.99 / 4.99 | Tick wait for the owner |
| Same position change | 131.25 / 131.25 | 0.002 / 0.002 | Display acquisition wait, 6 and 1 acquisitions |
| Stale apply during a 20 ms tap | 9.49 / 9.49 | 9.58 / 9.58 | Tick wait, 4 passes each |

1. In reports.cpp the handler now
   releases the owner during draft processing and complete limit
   validation. It rechecks the wheel, generation, target, setup window
   and maintenance state as applicable. The first change alone left a
   159 ms publish. Removing the redundant full reload reduced this to
   71 ms. The former authorization is withdrawn immediately before the
   flash operation while the independent worker can still be busy.
   An intermediate build stayed on the setup list and consumed the
   next detent there. The integrated path returns to Home.
2. Rust identifies approved public files. Settings (`hardware/main/room/settings.cpp`)
   can reuse a healthy bank only if the base still matches, no
   replacement artwork is pending and the change needs no reload.
   The same private store owns activation and independent readback.
   Keep the full path for recovery and role changes. A display-only
   edit took 13.48 ms for encoding and 60.58 ms for verified commit.
   The public file write took 1.36 ms. Before this work the corresponding
   local save included 65.68 ms encoding and 81.65 ms reloading.
   Failed saves with damaged selectors did not overwrite either bank.
3. The Rust frame stamp permits the viewer to use an identical panel
   frame directly. A scrolling list can have off-screen rows and
   retains a separate projection. Reuse alone moved the 138 ms wait
   into an otherwise idle tick. Display notifications (`hardware/main/room/wake.h`)
   now let the controller skip that acquisition when the queue is
   empty. The callback and acknowledgement both run under the display
   lock. The password timer remains independent. The following tick
   peaked at 0.78 ms in the repeated position case. The actual position
   write took 2.81 ms. Local password reveal, second tap, page change
   and automatic hiding after 30 seconds all passed.

### Local timeout save in the Rust controller

Two runs per image of the [controller trial](../tests/migration/timing.mjs)
with `--load` saved the same change from 60 to 120 seconds. This is a
new comparison with the current firmware and emulator. The older results
above used a different controller build. Times below are guest milliseconds.

| Measurement | Before, two runs | After, two runs |
| --- | ---: | ---: |
| Whole local save | 48.010, 48.010 | 41.025, 41.025 |
| Verified settings commit inside the save | 35.859, 35.848 | 28.865, 28.878 |
| Longest controller tick, 32 passes per run | 48.322, 48.322 | 41.335, 41.335 |

The [storage owner](../rust/app/storage/src/wheel/activation.rs) now checks
the active wheel and reads the selected artwork bank once immediately
before writing. It encodes the record with its selector once in the common
case. Near the 16 KiB limit it measures the public document separately.
The [activation tests](../rust/app/storage/tests/activation.rs) check the
read count, damaged artwork, failed activation, readback and reboot.
All four emulator runs passed simultaneous touch, second viewer,
preview, stale apply and logout checks. The save still runs synchronously
outside the LVGL lock. No physical panel or flash latency is inferred.

#### Preparing a display-only save

A second matched comparison used the same 60 to 120 second timeout
change with `tests/migration/timing.mjs --load`. Each image ran twice
on ESP-EMU. The table shows guest milliseconds in the local save window.

| Measurement | Before, two runs | After, two runs |
| --- | ---: | ---: |
| Prepare the settings edit (`encodeWheel`) | 9.886, 9.875 | 6.048, 6.045 |
| Verified commit (`editCommit`) | 28.852, 28.879 | 28.616, 28.633 |
| Whole local save | 41.024, 41.023 | 37.025, 37.025 |
| Longest controller tick, 32 passes per run | 41.336, 41.336 | 37.337, 37.337 |
| Longest display lock hold | 0.545, 0.545 | 0.546, 0.546 |

The [local editor](../rust/app/config/src/files.rs) compares the other
sections in memory. For an isolated display change it passes just the old
display object and the complete proposed wheel to the
[publication planner](../rust/app/policy/src/documents/replacement.rs).
This avoids serializing and parsing the old room, scenes and pages. The
candidate still has to fit the combined limit and contain every required
file. Edits involving pages still use the full comparison.

The controller regained about 4 ms per save. Display lock holds were
effectively unchanged. All four trials passed the concurrent preview,
second viewer, stale apply and logout checks with no missed contacts
in the scripted gestures. The storage commit still includes the final
artwork check and readback. Measure that cost on the board before
changing the save sequence or attributing a touch delay to the lock.

### Overlap and remaining limits

* With nothing pending, four checks over 900 ms took at most 15 us
  each and read no touches. The fixed-time sweep detected 9/9 at 20 ms
  and 9/9 at 96 ms. Injection to changed DSI pixels was 82.5 / 93.8 ms
  and 161.1 / 170.2 ms respectively (median / worst). On release the
  decision finished within 0.76 ms and the last display callback
  within 34.8 ms. Those intervals start at the captured release.
* The [overlap fixture](../tests/migration/timing.mjs) sent three rounds
  of 16 KiB previews with four Home variants, four slower viewer reads
  per gesture, one reversing swipe and a 20 and 96 ms tap. The six
  presses all reached Handsets. Visible medians were 94.7 and 170.9 ms.
  One of 51 swipe reports was overwritten in that run. A prior run
  missed five intermediate samples. Both retained every down and up.
  The worst per-swipe tick p95 / maximum was 1.76 / 1.76 ms holding
  the room and 2.72 / 14.19 ms waiting. Preview work outside the owner
  took 98 to 151 ms. An additional 20 ms press during a stale save
  worked in 87.5 ms. The first one after logout took 90.6 ms.
* At save, 4,173 blocks were live in the earlier integrated load run.
  After logout and a fresh tap there were 4,164. Free 8-bit memory
  recovered from 31,925,551 to 31,950,539 bytes, and the internal
  maximum block stayed 184,320. The minimum free internal reading
  was 210,512 bytes. A stale edit after a local save, setup reset or
  paired-device change returned 409. An old cookie after logout
  returned 401, even with a fresh base revision. The single web task
  serializes HTTP handlers. This tests competing sessions at dispatch
  and local changes during request processing, without assuming
  parallel execution of two HTTP handlers.
* While a scene request was pending, 185 observation conversions cost
  0.92 ms p95 and 1.32 ms worst. One copy of the displayed evidence took
  0.12 ms, 11 history writes peaked at 0.28 ms, one history snapshot at
  0.56 ms, and a separate local pairing update at 0.18 ms. Keep these
  synchronous. Across 193 ticks the owner hold was 2.22 ms p95 and
  72.71 ms worst. The worst display wait was 69.21 ms during a required
  update. Real input, saves and actual frame changes can still wait
  on LVGL or flash. Keep measuring those paths with the physical
  display and Wi-Fi in PERF-03, PERF-13 and PERF-15.

## Combined firmware qualification

**Final results.** Read [press feedback and completion](#press-feedback-and-completion),
[device delivery](#delivery-to-equipment-on-the-final-build), [combined load](#final-combined-load),
[panel and viewer motion](#final-motion-comparison), [link comparison](#final-link-comparison)
and [coverage and open checks](#final-checks). The experiments immediately
below explain how the firmware reached those results.

### Identifying emulator overhead

An early integrated image under two readers took 35.6 ms at the peer
for LG Up, against 20.1 ms on C++. This was a regression even though
firmware output after the controller received the key was earlier.
Tracing only port numbers, lengths and times exposed a queued browser
request behind a 902-byte Denon response and acknowledgements on
the virtual link (`hardware/main/virtual/network.cpp`). The guest
slept one scheduler tick on an empty FIFO between short fragments.
The serial link acknowledges each line before receiving the next.

* An isolated repeat with the previous polling receiver took 40.8 ms
  at the LG peer. An interrupt and one blocking read per byte reduced it
  to 20.2 ms. With the same interrupt, wait for the first byte then drain
  available bytes into a 128-byte buffer without waiting for a full line.
  An A/B repeat gave 10.04 vs 20.38 ms and browser receipts of 15.07 vs
  25.41 ms. The shorter final fragment and the disk acknowledgement
  share this path. Editor, interrupted storage and larger uploads were
  checked again.
* The change costs about 16 KiB of application space in ESP-EMU. The
  physical port uses Wi-Fi and has no virtual UART receiver. Give the
  bridge credit for reducing simulation overhead. Neither this change
  nor replacement of a policy function predicts a Wi-Fi improvement.
* In eight warm trials per group, the resulting instrumented build
  received Denon bodies at 40.5 ms, LG Up at 10.09 ms, LG Settings at
  10.01 ms, Shield at 10.08 ms and HA lamp bodies at 25.64 ms, all
  medians. Denon and HA include preflight. The median queue wait from
  dispatch to the worker was between 84 and 153 us across the five
  groups. A forced loss and a withdrawn ticket remain separate cases.

### Four independent devices

The comparison here isolates the integrated controller and UART change,
before the scheduler and compiler trials. Run [the combined test](../tests/migration/combined.mjs)
using [these commands](benchmarks.md#equipment-and-contention). Start
fresh on each side. Both sides use the same full state endpoint. The
original C++ image lacks the conditional viewer. Compare three pairs
in A-B, B-A, A-B order. Repeat separately with timing probes. Use the
original input build for A. The instrumented control adds only the
matching observation hooks, including timestamps for TCP payloads.
These figures are from the guest clock in ESP-EMU 1.5.0. They exclude
browser paint, physical switches, radio, panel and human input delay.

The guest pairs a test Shield, adds Denon, opens LG control and key
connections and polls two HA switches. Two logged-in sessions exercise
the room. The fixture holds a targeted HA GET, submits one LG key and
injects eleven reports for a 400 ms Settings swipe with four slower
browser reads. After releasing HA it turns the encoder three steps,
checks resumed polling and drops the TV's input connection three times.
Each new socket must stay quiet until a new command. The second session
logs out, the first sends one Shield key and reopens the dashboard.

| Median guest time, ms | Original | Integrated | Original with probes | Integrated with probes |
| --- | ---: | ---: | ---: | ---: |
| Ready | 3,319 | 3,110 | 3,469 | 3,024 |
| LG Up at peer with HA stalled | 20.10 | 10.16 | 20.25 | 10.04 |
| Receipt at the submitting client | 86.00 | 15.21 | 241.50 | 15.07 |
| Last LG payload from controller admission | - | - | 5.45 | 2.31 |
| First changed DSI pixels of the swipe | 121.20 | 84.74 | 122.53 | 82.31 |
| Time HA stayed blocked until the fixture finished its work | 1,346 | 798 | 1,576 | 803 |
| Replacement key socket after a drop, nine cases | 2,801 | 3,349 | 3,285 | 3,267 |
| Fresh key after replacement, nine cases | 20.16 | 10.03 | 20.19 | 10.03 |

All twelve runs consumed the eleven touch reports and showed nine
changed panel frames. Each peer saw exactly four LG Up events over four
key sockets and one Shield event. Denon and HA writes were zero.
The full state reads included 7,003-7,004 bytes of drawing commands
on A and 6,998-7,002 on B. Report receipt variability separately.
The original browser receipt depended heavily on when the next
response was sent. The screen can keep moving while the browser waits.

The ordinary build's median reconnection got **548 ms longer** in this
sample. Its worst case was 4,210 ms versus 4,097. The
client (`modules/lg_webos/webos.cpp`) permits the next request five
seconds after the prior request starts. Time remaining depends on where
the drop lands. An extra pair recorded intervals between actual socket
replacements of 4,982 and 4,796 ms on A, 4,759 and 5,018 ms on B.
These are consistent with that unchanged policy. Reconnection still
takes seconds. There is no immediate retry or automatic key replay.

### Concurrent memory

Median free bytes from the three traced runs at each sampling point.
The internal column is part of 8-bit memory. No values below are
estimates for hardware with Wi-Fi or the physical graphics driver.

| Added load | C++ 8-bit | Integrated 8-bit | C++ internal | Integrated internal |
| --- | ---: | ---: | ---: | ---: |
| Boot and login | 31,994,659 | 31,951,327 | 235,715 | 231,635 |
| Shield | 31,944,747 | 31,899,923 | 235,487 | 231,411 |
| Denon | 31,932,967 | 31,889,571 | 235,287 | 231,211 |
| LG | 31,862,131 | 31,818,731 | 234,975 | 230,899 |
| HA | 31,851,403 | 31,810,343 | 234,775 | 230,699 |
| Second session | 31,839,207 | 31,795,455 | 234,775 | 230,699 |
| Held HA request with input and readers | 31,837,371 | 31,791,339 | 234,775 | 230,699 |
| Polling recovered | 31,838,791 | 31,793,711 | 234,775 | 230,699 |
| After the third reconnect | 31,838,935 | 31,795,523 | 234,775 | 230,699 |
| Reopened after logout | 31,843,051 | 31,797,223 | 234,775 | 230,699 |

The integrated run had 46,032 fewer free bytes during contention,
including 4,076 internal. The minimum internal free reading was
223,964 vs 227,460 bytes. Both retained a largest internal block of
184,320 and largest 8-bit block of 31,457,280. The integrated sample
had 5,234 allocated blocks while held, 5,176 on recovery, then 5,166,
5,177 and 5,172 after the three reconnects, and 5,136 after login.
This short sequence showed no monotonic growth. Recheck over longer
radio interruptions before making a lifetime claim.

| Least remaining task stack in bytes | C++ | Integrated |
| --- | ---: | ---: |
| Controller | 27,600 | 22,380 |
| Web | 34,240 | 32,240 |
| Discovery | 17,548 | 17,116 |
| Denon | 16,464 | 16,304 |
| Shield | 14,268 | 13,692 |
| LG | 14,600 | 14,168 |
| HA | 14,932 | 14,084 |

The diagnostic image keeps a separate ring of 1,024 records. The
compiled object probe (`tests/migration/footprint.py`) measured the
same sizes for both live and release RV32 builds. A job is 184 bytes,
response 144, completion 328, observation 96 and worker 696. These
are nested layouts. Adding them all would double count member storage.
Variable payloads and driver allocations remain separate. The probe
uses a GCC response file on Windows after a second clean build exceeded
the process command-length limit.

The worker (`hardware/main/room/equipment.h`) accepts one outstanding
explicit job per device. Each room link (`hardware/main/room/room.h`)
also keeps its last observation. The HTTPS server (`hardware/main/room/web.cpp`)
sets a 40,960-byte task stack and six open sockets with LRU eviction.
It tracks at most six login sessions separately, with 15 minutes of
inactivity allowed. A single server task runs the synchronous handlers.
An incoming JSON body is limited to 48 KiB before parsing. Account for
parsed objects, strings, network buffers and TLS storage separately.
Two viewers exercised contention with equipment. The separate trial
below reached the socket limit with an unpaired room.

#### Six viewer connections

Use [the isolated room](../tests/standalone/board.mjs), the public fixture
password and a fresh virtual device. Start with `room.api` and five
independent `room.browser()` clients. Sign in 1,125 guest ms apart.
Send simultaneous `state` requests from the first 1, 2, 4, 6, then 6
clients. Wait 200 guest ms and read the dashboard between batches.
Check that all replies contain a drawing. Compare the original ordinary
image and the independent `final_build_graph` image. These are single
capacity checks. The short [motion test](#final-motion-comparison)
provides the repeated performance samples.

| Last reply in guest ms | Original | Current |
| --- | ---: | ---: |
| One warm connection | 20.5 | 15.5 |
| Two, including one new connection | 953.9 | 809.4 |
| Four, including two new | 1,001.9 | 983.1 |
| Six, including two new | 1,306.9 | 1,262.6 |
| Six already connected | 55.9 | 50.5 |

The instrumented build using `dial` took 1,290.5 ms for the first
six and 45.9 ms warm. Adding one connection per batch instead cost
585.5-930.5 ms for the slowest response in each expansion, then
45.6 ms with all six warm. This includes the virtual link and TLS
setup. Reusing the connection matters more than shaving a few
milliseconds off the reply.

For the one-at-a-time trial, use [the memory probe](../tests/migration/probe.mjs)
in place of the intervening dashboard read. Going from six logins on one
socket to six open sockets reduced free 8-bit memory by 128,836 bytes
and internal memory by 560 bytes. The largest internal block stayed at
184,320. Closing all six connections, waiting 1,200 guest ms and
opening one restored 127,440 bytes and all 560 internal bytes.
That left 1,396 bytes less free than the first single-socket sample.
A longer run with the actual radio is still needed.

In all four runs a seventh valid login displaced the first login.
The first client received 401, the other six could still read and
log out, and the first could sign in again. Closing a TCP connection
alone preserves its login. No rate or timeout setting was changed.

### Sustained motion and preview scheduling

The original swipe has 25 inputs per second. It cannot distinguish a
50 fps display from a 60 fps display. [This motion replay](../tests/migration/motion.mjs)
offers 240 distinct positions at 60 Hz with eight reversals back to the
start and a final release at four seconds. Count changed DSI frames
and distinct received views in the middle three seconds. Count unread
intermediate touch reports overwritten over the entire gesture. A
release must be consumed. Sampling a coordinate twice does not recover
the skipped coordinate.

A control with the same full state requests on both ordinary images
gave 25.7 / 24.3 / 24.0 changed frames per second on C++ and 51.7 /
47.0 / 45.3 on the integrated version with zero, one and two readers.
This is one run before the compiler change. The C++ baseline lost
130 / 138 / 144 intermediate samples, the integrated one 32 / 49 / 61.
The revised input timer, scheduler, damage tracking and virtual network
all contribute. Attributing the difference to language alone would be
misleading.

The next comparison uses conditional dial requests and the same
integrated code on both sides, before the preview priority adjustment.
Compare the normal size build with a build that optimizes just LVGL
and its bundled renderer for speed. Order was speed first, size first,
speed first. Readers request at 80 ms and 240 ms intervals with at most
one request outstanding per reader. Entries are medians of three runs.

| Readers | All -Os, fps | LVGL -O2, fps | Unread, -Os | Unread, -O2 | Active viewer changes/s, -Os / -O2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| None | 52.0 | 55.3 | 32 | 14 | - |
| One | 45.3 | 51.3 | 35 | 15 | 11.7 / 11.7 |
| Two | 44.7 | 48.7 | 36 | 18 | 11.7 / 11.7 |

Keep the [LVGL setting](../hardware/CMakeLists.txt) in the two room
builds. It added about 133 KiB to the ordinary virtual application.
The first reader saw p95 request times of 25.6-31.0 ms alone at -O2.
A second session could still cost a lot. In the worst run, the panel
gap reached 83.6 ms, 57 reports were overwritten, and the active client
waited up to 266 ms between distinct responses. The slow reader's
largest gap was 543 ms. The last pair overlapped a host build. These
figures count guest time at response and changed pixels. They do not
time browser paint or measure touch-to-light. Retain the long tail and
the two-reader penalty in the physical test plan.

A cached desktop build had kept a 32 KiB controller stack and speed
optimization for the entire SDK. Clean room builds used 40 KiB and
size optimization. ESP-IDF gives saved settings priority over defaults.
The live build now keys the generated configuration on both default
files. On changes the previous file stays in the build directory and
the emulator uses a fresh one. The separate board menuconfig file and
USB identifiers are unaffected.

#### Editing while touching the dial

[Repeat the maximum-draft test](benchmarks.md#optional-firmware-timing)
with the start of a 20 ms touch delayed by 103, 151 and 199 ms relative
to the upload. The extra offsets overlap validation and serialization.
In the original test a tap could finish before that work began. A timing
sample for acquiring the controller includes time spent descheduled.
An early trace had about 140 ms of wait with only about 19 ms remaining
in the corresponding critical section.

The selected change (`hardware/main/room/web.cpp`) lowers just the
authenticated button preview to the main task's priority through the
last response write. A scoped object restores the original priority
on return and on error. Keeping the entire HTTPS server low could delay
pairing. Raising the controller globally or restoring priority before
serializing the response lost motion samples on repeats.

On matched size builds the three offset taps changed the destination
page after 213 / 180 / 131 ms before and 80 / 90 / 91 ms after. Across
three 96 ms holds the maximum controller waits were 128-131 ms before
and 20-24 ms after. The three concurrent swipes had no missed reports
on either side. The worst frame gap fell from 167 to 100 ms. A separate
nine-offset sweep from 88 through 215 ms admitted all nine taps once.
These are page timings before adding local contact feedback. The stale
apply still failed and a logged-out user could neither preview nor save.
An approved flash write can still delay the controller.

### Press feedback and completion

The original Home tap changed only after release. The migrated
[gesture owner](../rust/app/dial/src/gestures.rs) already returns
`pressed` while a held key remains eligible. The
dial (`modules/live_room/dial.cpp`) draws a thin accent ring at
the original contact using that value. This needs no new ABI record,
Webmin command, full picture or new rendering task. The normal one-shot
wake and the separate remote artwork highlight retain their own paths.

A ring records contact only. A command still requires the current
binding and eligible release. A drag, lost pointer, binding change,
overlay or release invalidates the old area. The
[panel check](../tests/standalone/check_panel.mjs) holds a shortcut,
compares the browser commands, crosses the threshold, returns to the
original point and lifts. The original Home pixels were restored
exactly. One capture changed 1,321 pixels. The ordinary live image grew
704 bytes for this change.

The first implementation requested a redraw for both ends of a tap
already queued in one controller pass. The native redraw check (`tests/desktop/live_display.cpp`)
reported three requests for a single transition, even though LVGL
merged them to one flush. The owner now waits until it has consumed the
batch before showing the ring. A completed tap requests only its final
page. The same test covers a held row whose label stays the same but
whose binding changes, followed by release. No stale selection survives.

On both sides use the selected LVGL and preview settings. Inject nine
contacts per duration at five-millisecond phase offsets. Each value is
median / p95 guest ms. Here p95 is the maximum. The Home shortcut at
(307, 75) cannot change the center line with its cue. Row 233 must
change after the injected up report. Check the final page as well.

| Firmware and contact | First changed pixels from down | Changed center row from up |
| --- | ---: | ---: |
| Ordinary, 20 ms without cue | 79.9 / 86.4 | 59.9 / 66.4 |
| Ordinary, 20 ms with cue | 34.1 / 46.4 | 63.1 / 65.0 |
| Ordinary, 96 ms without cue | 159.5 / 165.3 | 63.5 / 69.3 |
| Ordinary, 96 ms with cue | 37.6 / 47.0 | 60.1 / 69.8 |
| Instrumented, 20 ms without cue | 83.8 / 86.8 | 63.8 / 66.8 |
| Instrumented, 20 ms with cue | 45.4 / 48.4 | 59.8 / 65.9 |
| Instrumented, 96 ms without cue | 155.9 / 163.3 | 59.9 / 67.3 |
| Instrumented, 96 ms with cue | 39.6 / 43.4 | 61.4 / 68.4 |

All 72 contacts reached the intended page. At 20 ms the contact
can already have ended when the first changed band appears. A 96 ms
hold now has visible feedback before release. In the last traced run
the median interval between captured up and the decision starting
was 89 us for both durations. The last flush call came at 29.8 ms.
The scanout observation was later. This improved feedback substantially.
Page completion still takes around 60 ms in the emulator. The optical
target remains open.

In the final overlap check, the three offset taps during maximum
previews produced the first changed band after 39.5 / 36.7 / 41.8 ms
on the ordinary image and 41.2 / 47.6 / 46.9 ms with tracing. Each
image also ran three reversing swipes during edits. All six swipes
consumed all 17 reports, including release, and ended at the intended
17 px offset. The worst gap between changed frames was 100 ms. Three
earlier traced repetitions lost 1, 2 and 0 intermediate samples across
their respective three swipes. One earlier ordinary run lost one. All
retained the final movement and release. Keep checking the cold first
preview, where these misses occurred.

### Delivery to equipment on the final build

Re-run the [six instrumented checks](../desktop/firmware/tests/standalone.py)
with `--timing`. For eight warm operations per group, use the guest
clock from the injected turn or submitted input to the external peer
having the command body or key. The queue column starts at dispatch
and stops on worker pickup. The p95 column is the slowest of eight.

| Operation | Median to peer, ms | p95 to peer, ms | Median queue, us |
| --- | ---: | ---: | ---: |
| Denon level | 40.50 | 40.50 | 104 |
| LG Up | 10.08 | 10.09 | 139 |
| LG Settings | 10.01 | 10.02 | 139.5 |
| Shield | 10.08 | 10.09 | 152 |
| HA lamp | 25.70 | 25.84 | 83 |

Denon and HA include preflight. The receiver and lamp also have lost
reply cases. A withdrawn receiver ticket must produce no write.
The six checks cover level, discovery, HA, room, scenes and Shield.
An observed key does not prove a real display reacted. The emulator
bridge and packet timing are part of this measurement.

### Final combined load

Run the ordinary image three times against the retained C++ binary
in A-B, B-A, A-B order, with the same full state requests. The last
column is a separate three-run check with the conditional viewer and
timing enabled. Versions, image hashes and clocks are listed in the
[build record](benchmarks/qualification.json) and [commands](benchmarks.md#equipment-and-contention).
These are median guest times in ms. The blocked HA read spans the key,
the swipe and four reads from another session.

| Observed event | C++ | Final | Final with probes and dial reader |
| --- | ---: | ---: | ---: |
| Ready | 3,444 | 3,070 | 3,090 |
| LG Up at peer | 20.14 | 10.03 | 10.04 |
| Receipt at submitting client | 236.00 | 15.05 | 15.08 |
| Swipe to first changed band | 119.63 | 48.26 | 41.07 |
| Swipe to movement at row 233 | 119.63 | 83.84 | 83.05 |
| LG input reconnect over nine drops | 3,244 | 3,500 | 3,235 |
| Fresh key after reconnect | 20.15 | 10.03 | 10.04 |

Every run consumed all 11 contact reports. The list moved 153 px and
three clockwise detents brought it back to 93 px. The peers received
four LG keys over four input sockets, one Shield key and zero Denon or
HA writes per run. No dropped connection replayed a key. The final
ordinary build made 23 receiver reads and 18 HA reads. The original
made 23-29 and 20. The worst reconnection took 4,214 ms versus 3,937
on the original. Intervals between consecutive socket replacements
ranged from 4,715 to 5,265 ms including both ordinary images. These
intervals include work between drops. The [later LG trace](combined-load.md#lg-reconnects)
separates registration from the wait for a replacement connection.

The three final instrumented runs had median free 8-bit memory of
31,951,263 bytes at login, 31,795,607 with two viewers, 31,791,155
during contention and 31,796,899 after closing and reopening. The
internal low-water mark was 223,964 bytes. Largest available internal
block stayed at 184,320 bytes. The least stack space across tasks in
this run was 13,788 bytes on the Shield worker. See the [paired memory
readings](#concurrent-memory) for per-device costs at the earlier
checkpoint. The release board uses a different display and network.

### Final motion comparison

In ESP-EMU 1.5.0 run the [motion script](../tests/migration/motion.mjs)
with `--state` on both ordinary images, alternating A-B, B-A, A-B.
Use the same script without `--state` for three runs of the production
dial endpoint on the final build. No trace hooks are needed. With viewing enabled the first reader starts
requests every 80 ms. With two clients the second requests every
240 ms. These are medians of three runs per row. The panel counts
changed frames, the reader counts changed pictures returned, and
unread counts overwritten intermediate reports in all four seconds.

| Endpoint and readers | Panel changes/s | Active reader changes/s | Panel p95 gap, ms | Active request p95, ms | Unread |
| --- | ---: | ---: | ---: | ---: | ---: |
| C++, none | 25.7 | - | 66.8 | - | 130 |
| Final, none | 55.0 | - | 33.4 | - | 14 |
| C++ state, one | 24.0 | 12.0 | 66.7 | 97.0 | 138 |
| Final state, one | 50.7 | 11.7 | 33.4 | 25.8 | 18 |
| C++ state, two | 24.0 | 12.0 | 50.3 | 122.2 | 145 |
| Final state, two | 48.3 | 11.7 | 33.5 | 50.9 | 19 |
| Final dial, none | 54.3 | - | 33.3 | - | 14 |
| Final dial, one | 50.3 | 11.3 | 33.4 | 26.0 | 18 |
| Final dial, two | 47.0 | 11.7 | 33.5 | 45.5 | 19 |

Every run consumed the final release. The longest injection delay was
584 us. The ordinary final image is the same for both no-reader rows.
A reader costs roughly four local changes per second here. The
dedicated request moved 100,483 body bytes in four seconds with one
reader versus 116,063 on the full endpoint. Motion offers little
opportunity for a 304. The main benefit during movement is separating
dial requests from unrelated room reports.

The request duration is different from the gap between distinct views.
With a single dial reader, the median of the three p95 gaps was 164 ms.
With a second reader it was 102 ms, but the worst active gap rose from
170 to 327 ms and a slow reader saw a gap of 970 ms. The longest panel
gap was 83.5 ms with two dial readers and 116.6 ms with two full state
readers. Some runs overlapped host compilation. The clock used here is
the simulated P4 clock. These data show better local throughput with
remaining long pauses. They cannot establish sustained 57-60 fps on
the actual board or p95 browser paint latency on a phone.

#### Browser layout check

A separate desktop check loaded the packed dial and knob scripts and
stylesheet from a clean virtual P4. Use a temporary local document with
the same live article, Webmin container and dial preview. Supply Home
and ten successive Settings command lists captured from the dial API
at 12 px increments. Call `dialPreview(...).live` for each and read
the first clipped label's bounding rectangle. Convert the change in
its vertical position back to the dial's 466 units. Check that the same
text node survives the scroll.

In headless Chrome 159, viewports of 320 x 640, 390 x 844 and
1440 x 900 CSS pixels produced square SVGs 234, 304 and 418 pixels wide.
All three gave the exact offsets 0, 12, 24 through 108 after rounding,
with no label replacement. This was a one-off layout check using
synthetic room data. It excludes networking, phone hardware, GPU
presentation and time to visible pixels. Keep those in PERF-13.

### Final link comparison

Use [the preserved C++ inputs](../tests/migration/reference.json) and
[the final identifiers](benchmarks/qualification.json). All recorded
file checksums use SHA-256. Reproduce the source digest using the same
sorted lines as [the reference](#reference-and-first-switch), excluding
`docs/` and `*.md` so recording results does not change the input identity.
Use the raw file bytes. The factory subset stays at
`246967a126b34bf72e99197f8cee74eef498f77fbe4d24eb3915ad108df08896`.
The configuration JSON hashes match the original in both profiles.
Both final room builds optimize LVGL and its renderer for speed via a
target compile option. That override is outside the SDK configuration.

Verify the ELF, map and application hashes. From each output directory
run `riscv32-esp-elf-size -A media_puck.elf`. The numbers below came
from the preserved original and final ELF files. They are selected
sections in bytes. Use the [benchmark](benchmarks.md#p4-firmware) for
the complete executable code count, including small additional sections.

| Linked section | C++ live | Current live | C++ board | Current board |
| --- | ---: | ---: | ---: | ---: |
| `.iram0.text` | 66,208 | 69,148 | 72,374 | 72,374 |
| `.dram0.data` | 16,282 | 16,138 | 24,546 | 24,482 |
| `.dram0.bss` | 34,728 | 35,432 | 50,048 | 50,728 |
| `.flash.text` | 2,125,976 | 2,544,316 | 2,452,026 | 2,857,874 |
| `.flash.rodata` | 1,464,120 | 1,521,028 | 1,511,276 | 1,564,500 |

The two data sections grew by a combined 560 bytes live and 616 on the
board. The additional board executable bytes are in flash. Board IRAM
text was unchanged. Use [the concurrent memory results](#concurrent-memory)
to see the larger differences in heap and stack use. Storage, CPU load,
dynamic heap use and instruction cache behavior are separate constraints.

The release and live links use one controller with fingerprint
`940a99ace05ce9cc`. Check `controller/riscv32imafc-unknown-none-elf/abi.json`
and the linked archive for each output. See [the generated record counts
and entry points](rust-ownership.md#size-of-the-interface). Run
`python -B tests/migration/footprint.py --build hardware/build-release`
and again for `hardware/build-live`. The [worker dimensions](#concurrent-memory)
matched on both links. The ordinary profiles omit timing and graphics
probes. Release uses the physical board entry and drivers.

An independent build directory with the same final source and defaults
matched all four executable and writable sections. Both read-only
sections grew by 32 bytes. The ordinary live app was 4,371,536 instead
of 4,371,504 bytes and both padded release files were 4,784,128 bytes.
A separate C++ reconstruction matched the recorded executable and
writable section sizes, with 48 more read-only bytes on both profiles.
Different build paths and stamps mean byte-for-byte reproducibility
is a stronger claim than this check supports. The release size check
uses fixed version 0.1.0, timestamp `2026-12-28 00:00 UTC` and note
`Migration test`. Signing rehearsal creates a fresh stamp and test key.

The original `source_excluding_docs`, `first` and `repeat` fields in
[the record](benchmarks/qualification.json) describe the measured sources.
A final compile-list check caught an unused C++ sequencer. The linker
had discarded it, but the live and board builds still compiled it into
an archive. Restrict the source to the independent examples and simulated
accessory buttons. The [ownership check](../tests/migration/firmware.py)
now rejects that translation unit and the old volume implementation in
either firmware profile. It failed against the old compile list as intended.

`final_build_graph` records the resulting source hash, updated repeat
compile lists and a fresh separate build reconfigured with this change.
In both directories only the compile list changed among the recorded
hashes for each profile. The ELF, map and application were identical
before and after the change within each directory. All three executable
sections also matched by address, size and SHA-256 between these two
directories, for both profiles. A subsequent four-client run and the
disposable signed release rehearsal both passed.

### Final checks

Use the [qualification commands](rust-migration.md#native-qualification-sequence)
and the [Rust workspace instructions](../rust/README.md). Use a configured
SDK shell and disposable output trees. The power, display and equipment
tests here used temporary flash, test accounts and independent peers.
The ordinary image omits the timing ring and related diagnostic routes.
No running household installation or PC equipment service supplied a
decision.

| Profile | Evidence on 28 December 2026 |
| --- | --- |
| Visual Studio 2022 x64 Release | `.\run.ps1 -TestAll` passed all 87 tests. Isolated full build with `PUCK_BEAMHOUND=OFF` passed its 79. Core-only passed 7 and plan-only passed 25. The smaller builds omit targets by design. |
| Outside the app | `python -B tests/module_reuse/export.py --build build` passed 9 receiver, HID and HA checks. With `--face` the standalone display passed without the device libraries. |
| Rust 1.99.1 | 85 workspace tests passed, with no ignored or failed cases. The locked offline RV32 release built. All four reusable crates passed from isolated directories and unpacked Cargo archives. |
| Binding and build failures | Six generator tests. Thirteen accepted and deliberately broken probes each with MSVC and RV32. `incremental.py` covered stale output, changed target, schema, lock, additions, removals, pruning, failure and recovery. [Source watch](../tests/migration/watch.mjs) made eight builds, six reloads and preserved the running image and test flash for identical and failed builds. |
| Host display | [Nineteen-step replay](benchmarks.md#optional-frame-trace) matched the original pixels, effects and replies. Repeated with `--local`, ignoring only the deliberately omitted reply content outside the editor. |
| Ordinary ESP-EMU | All 18 checks passed, including the Windows host. USB, access, panel, view, editor, export, remotes, activation, receiver, compression, level, discovery, room, ownership, scenes, assistant and Shield ran on temporary profiles. |
| Measured ESP-EMU | Six equipment scenarios, the [combined workload](#final-combined-load), the [press trials](#press-feedback-and-completion), and sustained movement with zero, one and two readers. Use the traces to separate packet, worker and display costs. |
| OTA demo | Twenty scenario checks plus the signed update suite and USB uploader, including cancellation, approval timeout, power loss, restore and serial repair. This display-only profile has its own updater and test keys. No live room controls. |
| Board release | [Packaging tests](../hardware/release/tests/) passed 14 tests. The separate `check_release` rehearsal used a fresh disposable key and passed serial recovery, confirmation and rollback in ESP-EMU. It rejected a wrong signer, mismatched inputs, modified contents, a merged flash file and oversize output. No user signing material was used. |
| Tools | Twenty Python tool tests. `python -B third_party/deps.py check` confirmed the [pins](../third_party/versions.json). `.\lint-all.ps1 -Check` passed for C/C++, Rust, Python, JavaScript and HTML. |

The [ownership review](rust-ownership.md#maintenance-review)
records the retained native calls, ten implemented changes, ten proposed
changes and the cost of the generated boundary. No second C++ decision
owner is selected at runtime. The native final send guard still runs
after blocking work. The independent examples, synthetic peers, original
replay inputs and compiler probes remain available for regression tests.

The first smoke test timed only the swipe's first changed pixels.
A contact ring can do that. The tightened
test requires movement at row 233, the correct final displacement and
then the correct movement after three detents. Its first expectation
used the wrong sign for clockwise motion. The original and current dial
both move toward the top. The native press test also has to retain an
independent pixel snapshot across several redraws. The final check makes
this explicit so the comparison cannot alias the updated frame.

### Local control after restart

RUST-20 and CORE-19. The [cutover case](../tests/standalone/check_cutover.mjs)
ran on ESP-EMU 1.5.0 with ordinary merged image `51971cfa01f7d148`
(SHA-256 prefix). Run [the standalone command](benchmarks.md#equipment-and-contention)
with `--case cutover`. The fixture supplies a simulated station and
loopback peers. It starts with empty storage and the stock scene and
audio settings.

* Setup paired LG, Denon and Home Assistant, assigned both outlets,
  saved a -30 dB limit and centered the LG Up button. Webmin logged
  out and closed its sockets before the firmware restarted.
* The second boot restored the saved links without another TV approval.
  New equipment reads established readiness without a browser. Local
  touches started Blu-ray and reopened Scenes to cancel during Plug A's
  guarded turn-on. That one request finished. The receiver got no write.
* With Home Assistant stopped, the fixture waited for a failed
  connection attempt. The saved handset position let a center tap send
  exactly one LG Up. Webmin first connected again after the handset closed.
* The puck required login and presented the same certificate. The
  scene result showed cancellation with Plug A unconfirmed. The limit
  stayed private until setup was approved again. Restoring Home Assistant
  gave a fresh read of Plug A on. No duplicate switch or TV command
  appeared through the following 4.1 guest seconds.

**Remaining physical checks.** No serial puck was available. CORE-19
and RUST-20 still need the real boot, Wi-Fi, pairing, PC-off operation,
cancellation, loss of HA, phone reconnection, signed installation and
recovery. FW-04 tracks the live upload path. PERF-01, PERF-13 and PERF-15
need physical touch, optical timings, browser paint, memory under radio
load, extended reconnects and sleep power. Use the [P4 graphics trials](p4-graphics.md)
before enabling an accelerator or changing buffer size on the board.
The emulated checks cannot qualify those changes.
