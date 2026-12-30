# Rust application review

This work follows the [application cutover](rust-cutover.md). The comparison
point is the working Rust implementation at that milestone. See the cutover
for the older C++ application, system diagrams and its earlier benchmarks.

## Where changes belong

| Change | Owner and invariant |
| --- | --- |
| Page content and touch | [The page planner](../rust/app/policy/src/pages.rs) borrows the face and dispatches each layer directly. Network and handset painters require their data. [List geometry](../rust/app/policy/src/pages/lists.rs) and the model's settings list supply both drawing and hit-testing. [Receiver and observer](../rust/app/policy/src/pages/details.rs) share a readout layout with independent field values. USB and Webmin keep the same page keys. |
| Outlet groups, guard order, delays and conflicts | [Switch plan](../rust/app/policy/src/switches.rs) and [document reader](../rust/app/policy/src/documents/switches.rs). Installation and the scene editor share one expansion rule. Preserve first mention, the strongest requirement and the longest applicable delay. |
| Private HA assignment | [Product role checks](../rust/app/product/src/config/roles.rs). A saved account may contain retired roles. A new submission may only name current public roles. |
| Scene audio and playback | [Target validation](../rust/app/policy/src/documents/targets.rs) returns typed goals. [Audio policy](../rust/app/policy/src/scene/audio.rs) owns order, signal freshness and codec branches. The product maps a setting to a receiver command. |
| Settings edits | The [file catalog](../rust/app/policy/src/documents/files.rs) defines all 23 entries in export order. [build.rs](../rust/app/product/build.rs) embeds the matching factory inputs. [Review](../rust/app/policy/src/documents/replacement.rs) separates user-visible sections from exact file changes and a reload decision. [Export](../rust/app/policy/src/documents/render.rs) formats just the changes against an installed base. |
| Page controls | [Catalog](../rust/app/policy/src/documents/controls/catalog.rs) maps each of the 53 editable controls to a single binding. [Validation](../rust/app/policy/src/documents/controls.rs) returns resolved actions with the layout only on success. [Product](../rust/app/product/src/config/pages.rs) owns private button data. [Export](../rust/app/product/src/config/pages/export.rs) borrows the layout. |
| Key names and availability | [Model keys](../rust/app/policy/src/model/keys.rs) owns the configuration spelling, slot membership and permissions shared by the painter and keyboard. A remote control request is checked against the [browser vocabulary](../rust/app/policy/src/dial/browser.rs) before it reaches the dial. |
| Touch feedback | [Page writer](../rust/app/policy/src/picture/write.rs) keeps the original zone, action and activation rule. [Contact](../rust/app/policy/src/gestures.rs) separates detents, physical edges and complete browser gestures. [Touch surface](../rust/app/panel/src/touch.rs) binds the hold to the displayed page and row identity. The command buffer for drawing retains its compact format. |
| Editing shortcuts | [Editor](../rust/app/product/src/room/shortcuts.rs) shares immutable bindings with installed settings. The [action catalog](../rust/app/product/src/room/shortcuts/catalog.rs) is built when a guide or editor is displayed. Confirmation produces a new snapshot. A failed desktop save preserves the original. The live owner collects a pending snapshot once. |
| A live update | [Dial](../rust/app/product/src/live/dial.rs) orders the work. [Input](../rust/app/product/src/live/dial/input.rs) drains physical contacts before browser input. [Handset](../rust/app/product/src/live/dial/handset.rs) keeps an already checked release distinct from a named shortcut or browser coordinates. [Equipment](../rust/app/product/src/live/dial/equipment.rs) rechecks the route after scene and menu decisions. [Publication](../rust/app/product/src/live/dial/publication.rs) exports the visible state and takes the pending effects after painting. |
| Volume and other commands | [Dial controls](../rust/app/policy/src/dial.rs) consume one selection at a time. A [volume session](../rust/app/policy/src/level/session.rs) owns the ticket across dispatch and replies. The [live receiver](../rust/app/product/src/live/volume.rs) shares the last reading only while feedback is pending. The [outlet goal](../rust/app/policy/src/direct/goal.rs) checks the current role assignment before sending. |
| Scene updates | [Scenes](../rust/app/product/src/live/scenes.rs) accepts a poll, a delivery with ticket, or a disconnect. The [poll](../rust/app/product/src/live/scenes/observations.rs) filters stale signals on a borrowed view. The [report](../rust/app/product/src/live/scenes/report.rs) projects the result for the panel and history. A display-only change may remove confirmation without authorizing a write. |
| Device jobs | A job carries a single [reservation](../rust/app/product/src/equipment/mod.rs). Level, direct, lighting and scene cancellations are distinct even if numeric IDs coincide. A scene cancellation matches the run, while a receipt matches both run and step. Each named source retains its captured generation for the final check. |
| Board updates | The [controller](../rust/app/product/src/board/controller.rs) admits input, runs the dial and publishes to LVGL while holding the display lock. It releases the lock before applying local edits, retiring operations and dispatching work. [Setup forms](../rust/app/product/src/board/pairing/forms.rs) parse requests. [Setup](../rust/app/product/src/board/pairing.rs) owns approval, expiry and one-shot results. |
| Player routing | [Routes](../rust/app/policy/src/routing/players.rs) groups canonical receiver inputs at installation. The simulator and live dial use the same explicit TV port rules, unique preset index and player type. [Configuration](../rust/app/product/src/config/wheel.rs) handles receiver aliases. The dial looks up the preset ID only when needed. |
| Durable settings | [Activation](../rust/app/product/src/device/wheel/activation.rs) binds the receipt to the reviewed bytes and revision. Recheck external state before each write. [Recovery](../rust/app/product/src/device/wheel/recovery.rs) owns the prior wheel, repair and interrupted reset. |
| Handset storage | [RMT2](../rust/app/policy/src/documents/assets.rs) validates every range before exposing borrowed slots. [Records](../rust/app/product/src/device/records.rs) inflates one slot and checks the actual profile, selection and drawing digest. |
| Handset selection | [Profile reader](../rust/app/policy/src/documents/profile/packed.rs) builds one checked set of regions and vertices for drawing and hit testing. [Visibility and overrides](../rust/app/policy/src/documents/profile.rs) use the original button order. [Installation](../rust/app/product/src/config/handsets.rs) resolves private IR choices and strips authoring data. |
| USB update exchange | [Packet framing](../rust/app/product/src/device/update/wire.rs) owns header numbers, optional fields, length and checksum. The uploader borrows the data payload. A separate peer fixture builds the bytes independently. |
| Receiver feedback | [avr-control](../rust/libs/avr-control/) returns Rust labels. [Scene audio](../rust/app/product/src/config/audio.rs) stores an optional value of the correct type per setting. Iterate in policy order. Distinguish absent data from a reported off setting. |
| State and service commands | [The HA client](../rust/runtime/src/assistant.rs) accepts a service acknowledgement without manufacturing an observation. Only a [reading](../rust/runtime/src/assistant/reading.rs) can confirm an outlet. The [desktop example](../rust/desktop/src/observation.rs) owns room-specific roles. |
| Player messages | [player-wire](../rust/libs/player-wire/) uses Rust strings and typed playback states. HEOS keeps zero progress distinct from missing data and clears source and timing on a track change. |
| HID routing | [media-keys](../rust/libs/media-keys/) represents a destination as a nonzero token. No report and a neutral release are distinct. [hid-input](../rust/hid/) compiles descriptors once per peer and validates outgoing usages before notification. |
| Keyboard shortcuts | [Trigger](../rust/app/policy/src/shortcuts/keys.rs) checks the HID usage and distinguishes the four modifier choices. [Menu](../rust/app/policy/src/shortcuts/menu.rs) pairs the touch action and label. [Editor](../rust/app/policy/src/shortcuts.rs) edits an existing typed list, including conflict confirmation. [Product](../rust/app/product/src/room/shortcuts.rs) resolves device actions and commits after save. |
| Drawing trials | [Physical hooks](../hardware/main/physical/graphics.c) use SDK types to measure calls and callback intervals. [Rust reporting](../rust/app/product/src/device/graphics.rs) accumulates completed refreshes and tracks frame budgets. See [the procedure](p4-graphics.md). |

The switch parser previously emitted twelve numbered step types and a
bit field. A second pass looked up names in the original document and
reconstructed the plan. It now returns the typed plan directly. The
`serde` feature is optional and selected by the host plan inspector.
The panel, controller and device use the plan without that serializer.
The installer moves resolved scene expansions into the
working configuration. Its switch plan keeps the shared groups, roles,
guard and defaults. A service gets the role list explicitly and cannot
reach unrelated room fields through that reference. The handset reviewer no longer
needs internal JSON descriptions of
validated records or a machine-endian offset table. The on-flash format
and public wire protocols remain the same.

## Handset touch lookup

The old viewer checked every vertex offset, then walked all polygons
for each press and release. The [new index](../rust/libs/touch-regions/src/indexed.rs)
validates once. Four 16-bit bounds per key exclude distant polygons
before the existing strict interior test. The bounds cost 128 to 368
bytes on these maps or 1,024 bytes at 128 keys. That is the index
overhead alone. The profile also stopped storing a second vertex range
on each button. The default feature set of touch-regions needs no heap.

The [open viewer](../rust/app/policy/src/viewer.rs) holds one reference
to the checked index with its asset and configuration. A contact batch
can replace view state only after all edges and the final outline pass.
The drawing code reuses the outline bounds for partial redraw. The role
is a device enum. A missing authorization spends the current release,
and a stale asset cannot take a release from a newer picture.

Run the [lookup comparison](../rust/app/product/tests/handsets.rs) from
`rust` with `cargo test --release -p puck-product --test handsets -- --ignored --nocapture lookup_cost`.
The two paths use identical source polygons and a 32 by 64 grid per
profile. Both runs agreed on all 12,288 points. Times are the range of
two runs on the Windows host. Each run reports the median of five timed
batches of eight grid sweeps. These numbers exclude file reading,
projection, dispatch, rendering and screen refresh.

| Profile | Buttons | Prior lookup (ns) | Indexed lookup (ns) |
| --- | ---: | ---: | ---: |
| Denon RC1262 | 45 | 1631-1779 | 34-42 |
| LG MR26GA | 24 | 767-950 | 21-27 |
| LG MR23GN | 38 | 1517-1549 | 27-55 |
| Panasonic N2QAYA000217 | 34 | 1122-1143 | 32-47 |
| Panasonic N2QAYB001206 | 46 | 1268-1472 | 46-48 |
| Shield 2019 | 16 | 572-580 | 18-32 |

The default and optional library tests cover concavity, winding, exact
edges, fractional points and invalid geometry. The subsequent viewer
batch passed 129 tests with graphics enabled. The P4 still needs a
physical measurement from contact to visible feedback.

## Controller and viewer allocations

The [receiver projection](../rust/app/product/src/live/readings/receiver.rs) reuses
the last reading when the dial is its only owner. A pending command or an open
preview retains an immutable Arc. Rust copies the reading on change while that
reference is held. Missing input, level or mute still disables writes. Unknown
audio settings clear the signal. The [tests](../rust/app/product/tests/live_display.rs)
also keep a previous sample alive while the receiver disappears.

[Drawing commands](../rust/app/product/src/display/commands.rs) emit the same
arrays into editable previews and the HTTP response. The HTTP task encodes
a public drawing once per picture revision. [Response assembly](../rust/app/product/src/display/response.rs)
adds the current serial, control version, session-specific data and other fields
on every request. The cached bytes are a complete array generated from a checked
drawing. Serde writes all variable fields, including external labels. The
[frame tests](../rust/app/product/tests/frames.rs) check decoded equality for
two different headers on one capture, escaped names and strings, stale captures
and rejected duplicate commands.

A temporary release probe ran the three [standard display workloads](../rust/checks/src/bin/puck_bench.rs)
through the local path, then measured the separate capture and HTTP steps.
The baseline already includes the shared router. Each row covers 2,000 warm
iterations after 16 warm-ups. Counts include Rust allocations and reallocations
at their requested size. They exclude LVGL's allocator, TLS, sockets, browser
rendering and physical scanout. Bytes are cumulative requests per operation,
not peak live memory. The full-response rows include copying the same small
header fixture on both sides and producing the final body. A fresh cache models
the first reader. A populated cache models another reader of the same drawing.
A 304 skips both. The probe decoded a representative response for each
workload and compared it with the drawing and header outside the timer.

| Host operation | Calls before | Calls after | Bytes before | Bytes after |
| --- | ---: | ---: | ---: | ---: |
| Unchanged Home or alternating half-dB volume, local | 7 | 0 | 301 | 0 |
| Alternating settings swipe, local | 0 | 0 | 0 | 0 |
| Copy a Home snapshot under the display lock | 4 | 4 | 2692 | 2692 |
| First Home body, 74 commands | 341 | 22 | 58783 | 15617 |
| Another Home body | 179 | 15 | 31239 | 4706 |
| First Settings body, 42 commands | 237 | 21 | 34008 | 9337 |
| Another Settings body | 127 | 15 | 18342 | 3616 |

Eight release runs per build alternated in groups of four (before, after,
after, before). These medians are microseconds per response on Windows.
All eight new times beat all eight old times in each of these four cases.

| Body preparation | Before | After |
| --- | ---: | ---: |
| Home, fresh drawing | 23.05 | 5.74 |
| Home, second reader | 15.84 | 0.82 |
| Settings, fresh drawing | 14.51 | 3.31 |
| Settings, second reader | 10.52 | 0.69 |

Local times overlapped. For example, a changing volume took 3.57 to 5.60 us
before and 3.31 to 5.67 us after. The probe excludes display refresh, network
latency and browser paint. These results measure CPU work and say little
about the actual frame rate on a puck.

No heap-free claim applies to a new device, changing text lengths, outstanding
commands, new pages or arbitrary gestures. The six stable benchmarks keep
their previous boundaries. A full desktop exchange includes a materialized JSON
command list and does not measure a single local touch.

A matched ESP32-P4 release build of the first encoded-cache implementation with
Serde JSON `raw_value` linked 2,934,674 bytes of code and padded to 4,390,912
bytes. Caching only the drawing array and retaining the original dependency
features linked 2,922,060 bytes and padded to 4,325,376 bytes. The 12,614-byte
code difference crossed a padding boundary. Float round trips remain enabled.

## Drawing and handset input

- [Elements](../rust/app/policy/src/picture/element.rs) carry the fields
  for one kind of primitive. A label references a checked text range.
  Its optional link is a nonzero backward distance to a label in the same
  row. Invalid ranges and cross-row links fail validation. The operation
  size has a 32-byte ceiling on both targets. The legacy word layout
  survives only in the fixture hash comparison.
- The [presenter](../rust/app/panel/src/presenter.rs) separates frame
  preparation, font fitting, damage tracking and replay. Its immutable
  viewer snapshot includes fitted lines, geometry and image references.
  It omits the original text block. The host copy probe requested three
  allocations and 2,611 bytes for Home (previously four and 2,692)
  and three and 1,705 for Settings (previously four and 1,786).
- [All three contact queues](../rust/app/policy/src/gestures/queue.rs)
  share a 16-sample bound. Identical consecutive moves can collapse.
  A return to the origin after moving away must still be a drag.
  Overflow cancels the interrupted contact. A fresh press can start a new
  gesture. Rotation and restoring a view are separate from touch samples.
- The [widget](../rust/app/panel/src/lvgl/mod.rs) owns fitted text for the
  whole refresh. Temporary text in an extra drawing callback is copied
  into the LVGL task. [Handset SVG](../rust/app/product/src/lvgl/artwork/svg.rs)
  nodes borrow their tree. The independent render list and owned labels
  survive after parsing. [Strip storage](../rust/app/product/src/lvgl/artwork/strips.rs)
  outlives all its canvases, including on a partial allocation. The
  [SDK generator](../rust/bridge/generate.py) takes callback, SVG and trace
  tags from Rust. The [drift check](../tests/migration/drift.py) checks the
  values and references for each build scope.

Eight alternating release runs per version around the drawing enum change
gave median Home render times of 4,109 and 3,942 us, Settings 400 and
392 us. The unchanged level workload moved from 0.609 to 0.684 us. All
ranges overlapped. The P4 release linked 3,420 fewer bytes of code at
that step and retained the same unsigned padded size. The 199 passing
host tests after the widget changes included the panel pixel comparisons.
The separate timing-only handset lookup test was excluded. All 19 local
and viewer steps agreed with the cutover, including damage and display
bands. Across those steps the viewer run requested 111 fewer allocations
and 11,656 fewer bytes, the local run 108 fewer and 11,543 fewer.

## Scene and handset ownership

The [installed handset](../rust/app/product/src/live/panel/catalog.rs) resolves
the IR emitter and learned commands once. Multiple presses share an immutable
command. Replacing a setting cannot invalidate data in a queued order. Public
reports contain the action and device only. The [session](../rust/app/product/src/live/panel.rs)
consumes each physical release, including releases denied by an obsolete or
missing observation. The [overlay](../rust/app/product/src/live/panel/overlay.rs)
reuses its previous feedback buffer. A changed message alone invalidates the
banner.

The [demonstration dial](../rust/app/product/src/sim/dial.rs) owns the model
and delegates input, display updates and console tests to separate modules.
Presentation and input use the same [button state](../rust/app/product/src/room/buttons.rs).
Live feedback is sampled again after dispatch. The demo reuses monitor,
player and panel strings. A [240-tick comparison](../rust/app/product/tests/dial.rs)
checks the entire face and monitor against a fresh instance across network
loss, reconnection, shutdown and scene changes.

- The [outlet picker](../rust/app/product/src/sim/switches/outlets.rs) retains
  the proposed assignment, return position and a different confirmation row.
  [Scene drafts](../rust/app/product/src/sim/switches/draft.rs) require
  a receiver-on source. Before and After route use the same phase type
  as the plan. Desktop saves a complete JSON object. The monitor escapes
  non-ASCII characters when writing the serial line. Only builds offering
  the demonstration editor retain copies of eligible source objects.
- The [simulated transport](../rust/app/product/src/sim/equipment/pending.rs)
  owns one payload and deadline. Delayed outlet writes follow the role ID
  across a reorder. Removing that role cancels the simulated write. A
  stale or malformed request cannot claim a second slot.
- [Room previews](../rust/app/product/src/room/preview.rs) borrow existing
  goal labels and receiver readings. [Route checks](../rust/app/product/src/room/run/routes.rs)
  reuse the player and TV decision. [Log formatting](../rust/app/product/src/room/run/report.rs)
  writes retries, timeouts and group labels into the same message.

The last transport batch passed 200 host tests. A comparison against the
cutover planner matched exit status, stdout and stderr on 239 invocations
(354,087 bytes across both streams). For both the factory and
[example](examples/switch-scenes.proposal.json) rooms this included all
25 ordered scene pairs, goal previews, switch fault modes, linked TV power
and interrupted shutdown. The Windows exit statuses agreed on 188 successes,
44 unsuccessful rehearsals and seven rejected commands. The demo firmware
after the draft changes matched the frozen cutover display trace through
saving six options, reboot, reset and scene replacement. The later live
image passed scene, remote, editor and ownership tests in ESP-EMU.
The release linked 2,916,312 code bytes at that point.

### Retry storage

The [retry table](../rust/app/policy/src/scene/retry.rs) belongs to the
installed room. It allocates a budget and a skip flag per configured role
once. A poll never grows either slice. Changing a layout invalidates the
active request and its permission, even when the new layout has the same
number of outlets and can reuse the existing storage. A stale receipt may
not complete a new request. A task or pending write outside the installed
table fails without issuing a command. The [manual outlet](../rust/app/product/src/room/manual/outlet.rs)
in the simulator supplies one typed task and observation to the same
worker. It no longer constructs a temporary scene or copies the role name.

Target type sizes use `size_of` with the firmware compiler and flags.
Each configured role adds 16 bytes for a retry budget and one byte for
a skip flag. These are storage sizes, before allocator metadata and
rounding. They are not free-heap measurements.

| P4 type | Before | New fixed part | With [two factory outlets](../src/defaults/room.json) | With 256 outlets |
| --- | ---: | ---: | ---: | ---: |
| Scene lifecycle, including its worker | 4,592 | 256 | 290 | 4,608 |
| Separate manual worker, demo only | 4,504 | 168 | 202 | 4,520 |

The scene lifecycle saves 4,302 bytes in the factory room. At the full
256-slot limit either structure costs 16 extra bytes plus allocator
overhead. The generic constructor retains capacity for every byte value
for callers without an installed role list. [Lifecycle tests](../rust/app/policy/tests/scene_lifecycle.rs)
exercise zero, small, resized and full tables, including slot 255. The
[room tests](../rust/app/product/tests/room.rs) cover replacement during
a write, fresh reads before a retry, and a lost reply followed by a
matching observation.

## Settings and scene properties

The [menu session](../rust/app/policy/src/menu.rs) holds navigation
history and the two original timers. It now edits the visible model
directly. The caller handles a named outcome, including explicit
confirmation of restore. [Lists](../rust/app/policy/src/model/lists.rs)
own fractional scrolling, keyboard selection and visible settings.
[Display state](../rust/app/policy/src/model/display.rs) owns wake
and timeout behavior. The old 13-field menu copy and the unused numeric
key exporter are gone. Webmin uses the
[page catalog](../rust/app/product/src/config/pages/export.rs) directly.

[Property validation](../rust/app/policy/src/documents/properties.rs)
returns alias references, authored goal keys, TV ports and codec branches.
[Room expansion](../rust/app/product/src/config/properties.rs) validates
the receiver commands for every scene before consuming a single authored
field. The loader no longer builds a temporary JSON result, reserves
16 KiB for it and parses it again. Only the selected fields are serialized
for the bounded input parser. Both the editor and the loader check the
same public setter and readback pairs. [Tests](../rust/app/product/tests/wheel/properties.rs)
include duplicate aliases, unchanged plans after errors, both codec branches,
and path-specific errors for invalid inputs.

A Windows release diagnostic ran 500 operations per process, in 8
alternating runs per build. Each expansion includes cloning a fresh
input. A resize counts as a request for its new size. Counts and bytes
are cumulative Rust allocator traffic per operation. Time is the median
in microseconds. This measures setup work outside the frame loop.

| Operation | Heap requests before / after | Bytes requested before / after | us before / after |
| --- | ---: | ---: | ---: |
| Expand factory scenes | 305 / 161 | 50,710 / 21,432 | 12.11 / 7.67 |
| Load factory model | 763 / 619 | 166,408 / 137,130 | 156.35 / 151.88 |
| Expand example scenes | 345 / 181 | 55,274 / 23,986 | 14.53 / 9.38 |
| Load example model | 705 / 541 | 96,526 / 65,238 | 38.70 / 33.04 |

Factory model timings overlapped. The stable difference there is 144
fewer allocations and 29,278 fewer requested bytes. The [example](examples/switch-scenes.proposal.json)
has no full factory page set. Compare each row only with its own baseline.
The navigation checksum, all 19 local and viewer trace steps, and the
239 planner invocations matched. The linked release grew by 1,680 bytes
of code to 2,918,940 during this step, still 4,325,376 before signing.

## Bluetooth rehearsal

The [rehearsal](../rust/app/policy/src/rehearsal/hid.rs) accepts typed
players, keys and HID reports. Its [bounded output](../rust/app/policy/src/rehearsal/hid/turn.rs)
carries just the data each action needs. A release names the original
player. A navigation report includes its connection ID. If more than
four effects are needed, the previous controller state is restored.
[Projection](../rust/app/policy/src/rehearsal/hid/view.rs) builds menu
rows directly and shares their ordinary selection flags. Static device
names and comparison codes are borrowed. The [simulator](../rust/app/product/src/sim/hid.rs)
no longer translates numbered labels, scans for an empty command, or
maintains another copy of the menu-open flag.

The desktop executable matched its predecessor on all 369 full frames
and both output streams over seven sessions. The [ESP-EMU run](../desktop/firmware/tests/check_hid.mjs)
matched 88 snapshots against the previous desktop build, including
keyboard layouts, mismatched codes, clicker binding, Shield navigation,
repeat timing and lost links. Restart cleared the simulated pairings.
Radio interoperability remains a separate physical check.

## Firmware motion and Webmin

Use the [motion and contact commands](benchmarks.md#equipment-and-contention).
The emulator ran ordinary P4 images with new flash and loopback equipment.
The [C++](../tests/migration/before.json), [cutover](benchmarks/after-cutover.json)
and [control review](benchmarks/after-controls.json) live application
hashes matched after removing the first 128 KiB of merged flash.
The full state endpoint works on all three. The dedicated dial endpoint
came later, so it has its own cutover comparison. The [host comparison
and image sizes](benchmarks.md#original-c-through-rust-cleanup) use
different timers.

Play 240 positions at 60 Hz and release after four guest seconds.
For each endpoint alternate earlier and later firmware A-B, B-A, A-B.
Numbers below are medians of the three runs per build. Count changed
DSI frames and distinct pictures received by the active viewer during
the middle three seconds. The first reader polls every 80 ms, the second
every 240 ms. The first change starts at the first position report.
The request column measures the active HTTPS reader. All times are
emulated milliseconds.

| Build and endpoint | Readers | Panel changes/s | First change | Panel p95 gap | Reader changes/s | Request p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C++ state | 0 | 25.0 | 99.5 | 66.8 | - | - |
| Review state | 0 | 58.0 | 34.5 | 17.0 | - | - |
| C++ state | 1 | 24.3 | 109.6 | 66.3 | 11.3 | 102.2 |
| Review state | 1 | 53.7 | 36.8 | 33.4 | 11.7 | 25.7 |
| C++ state | 2 | 24.3 | 125.6 | 50.2 | 11.7 | 96.8 |
| Review state | 2 | 53.0 | 43.3 | 33.4 | 12.0 | 35.7 |
| Cutover dial | 0 | 57.3 | 36.9 | 17.2 | - | - |
| Review dial | 0 | 58.0 | 40.1 | 16.9 | - | - |
| Cutover dial | 1 | 53.3 | 37.7 | 33.4 | 11.7 | 25.5 |
| Review dial | 1 | 55.3 | 37.6 | 33.4 | 12.0 | 25.6 |
| Cutover dial | 2 | 52.7 | 40.1 | 33.4 | 12.0 | 45.7 |
| Review dial | 2 | 53.3 | 45.0 | 33.4 | 12.0 | 25.8 |

The largest gain predates the cleanup. The complete firmware also
changed input sampling, wakeups, partial refresh and LVGL optimization.
Every motion run consumed the final release. With two full state readers,
the original missed 144 intermediate reports versus 30 at the review.
On the dedicated endpoint this count rose from 32 to 35. With two dial
readers the review's median active-reader p95 gap was 97.2 ms. Its longest
gaps were 83.4 ms on the panel, 239.9 ms on the active reader and 511.3 ms
on the slow reader. Short tests cannot establish sustained hardware fps,
screen scanout delay or browser paint latency. Some runs overlapped
other host work. Use these as guest measurements.

The ordinary review build also recognized all nine 20 ms taps and all
nine 96 ms taps. Median time to a local press cue was 42.4 and 40.3 ms.
From release to the new page at row 233 the medians were 61.5 and 59.6 ms.
During the 16 KiB preview and second observer test, taps 103, 151 and
199 ms into the upload reached the new page without missing a contact.
One of three busy swipes overwrote two intermediate reports. The local
save, stale apply, logout and subsequent local control checks passed.

## Sharing Webmin snapshots

This follows the [measured control build](#firmware-motion-and-webmin).
[Positions](../rust/app/product/src/live/panel/positions.rs) keeps the
saved record key and image digest for each installed device. A zoom or
drag changes the shared public object in place if the room owns it.
An outstanding HTTP reader keeps its original positions and revision.
Loading the same profile with a different drawing cannot inherit the
old position. A failed storage write stays pending for the next save.

The [room](../rust/app/product/src/board/reports.rs) retains public
controls until the page, controls or scene time changes. A dial read
captures those controls and handset positions by reference and takes
a new copy of the control version, picture number, serial and browser
permission. The [web task](../rust/app/product/src/display/response.rs)
writes them into the final response. The [request router](../rust/app/product/src/board/webmin.rs)
handles input and authorization separately. A conditional read that
matches the current session and the exact decimal serial skips the body.
Full state and input still return their additional fields.

A Windows Release probe used the same current drawing and cached
controls for both algorithms. Populate each of the three factory roles
with x 0.5, y 0.75, scale 1.7. Include the full dial header, revision
1055678, version 8033013, serial 73, current drawing number and pairing
enabled. Run the old header copy and role list construction and the new
snapshot capture against the same encoder. Compare decoded responses and
lengths before timing. Reverse the order on alternating runs. Take the
median of eight runs of 2,000 operations after 16 warm-ups. These are
Rust heap requests per response, cumulative requested bytes and host
microseconds. The [earlier probe](#controller-and-viewer-allocations)
used a much smaller header, so compare across each row here.

| Request | Calls before | After | Bytes before | After | Time before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| First Home | 92 | 8 | 23,111 | 14,270 | 6.953 | 3.853 |
| Another Home | 85 | 1 | 12,200 | 3,359 | 3.422 | 0.511 |
| First Settings | 91 | 7 | 16,835 | 7,986 | 5.581 | 2.560 |
| Another Settings | 85 | 1 | 11,114 | 2,265 | 3.464 | 0.513 |

The remaining request on a cache hit allocates the output buffer.
These numbers exclude TLS, dispatch, the initial creation of the
shared controls, artwork loading and browser presentation. Across all
eight iterations of the probe the local Home and Settings paths made
zero measured Rust heap requests.

The first implementation of sharing brought board executable size to
2,927,576 bytes and the unsigned file to 4,390,912 bytes. Using the
four known device slots and sharing the key writer brought those figures
to 2,923,210 and 4,325,376 with 576 bytes of signing padding. This is
an example of the [64 KiB step](benchmarks.md#why-the-images-end-up-almost-the-same-size).
A change to the radio or another unrelated feature could just as
easily move the file back over that boundary.

## Manual controls

The [direct policy](../rust/app/policy/src/direct/turn.rs) keeps an
operation ID together with its typed result. Lighting can complete
while an outlet or receiver still has work. Handle both old replies
before replacing a target. A successful outlet check can occupy the one
available worker slot for that turn. Reading unchanged state can wake
the owner without granting a write or logging a delivery.

[The device binding](../rust/app/product/src/live/direct/binding.rs)
compares source, generation, codec and readback. [The rehearsal](../rust/app/product/src/room/manual.rs)
can omit transport waits. Both paths share the same messages for a
[write](../rust/app/product/src/room/manual/delivery.rs) and a
[one-shot lighting action](../rust/app/product/src/room/manual/lighting.rs).
The control tests cover a stale receipt after a replacement in the same
turn, simultaneous feedback, a new installation in the same millisecond,
unchanged state, and exact agreement between live and simulated retry
logs. The revised policy also matched the preceding implementation on
300,000 generated turns.

## Account enrollment

The [running client](../rust/app/product/src/private/account.rs) can read
an approved account. [Enrollment](../rust/app/product/src/private/account/enrollment.rs)
owns the pending token and server. Only a successful lookup provides a
verified selection. A refresh checks the origin first. An unavailable
device can keep its existing assignment, but cannot be newly assigned.

USB and Webmin now use the same [proposal](../rust/app/product/src/private/account/proposal.rs).
It is either a request to forget the account or the selected switch and
lighting links. A preview can read the links without duplicating the
token. The room rechecks the approval owner and settings version before
applying a change. The save consumes the proposal, checks its origin once
more and encodes the private record directly into a buffer cleared on
drop. A cancelled request needs no serialization. The [USB templates](../rust/app/product/src/private/account/files.rs)
are separate from private storage.

The tests exercise a server change between selection and approval,
invalid or missing assignments, explicit removal, unchanged offline
links and token handling. ESP-EMU exercised the read-only preview,
targeted reads, a missing response, USB replacement, account removal
and reboot with the desktop equipment service disabled.

## Native boundary

- [ESP-IDF and board calls](../rust/bridge/) use C for SDK-owned structures,
  bit fields, macros, callback types and inline functions. This covers
  FreeRTOS, ESP partitions, NVS protection, TinyUSB, FAT and wear levelling,
  signed OTA descriptors, TLS and credentials, Wi-Fi, HTTP, mDNS, the
  display, input and the emulator network driver. LVGL and its rendering
  dependencies, including ThorVG, come from the external build. Wrapping
  these SDK types by hand in Rust would reproduce a version-sensitive ABI.
  [Generated headers](../rust/bridge/generate.py) are checked against both
  the Rust declarations and the C definitions. [Drift tests](../tests/migration/drift.py)
  reject unused and missing entry points, including test-only hooks.
- [Board fixtures](../tests/board/) and [HID probes](../modules/hid_remote/tests/)
  have small C drivers for virtual hardware, SDK event types and link-time
  interception. The [IR flash check](../modules/closet_ir/tests/esp_idf/main/memory.c)
  uses an SDK address predicate. The optional physical graphics trial has
  four linker wrappers. The release excludes those measurements.
- [IR picker](../rust/libs/ir-picker/) uses external Beamhound on a PC.
  CXX checks the upstream enum values at compile time. Rust handles power
  aliases, user-facing failure messages, sample categories, history and
  filtering. C++ keeps the matcher with its index and converts vendor
  containers. The standalone filter needs no C++ compiler. Building the
  optional matching feature requires C++17 and the pinned source.
- [Capture history](../modules/closet_ir/esphome/iotorero_history/history.h)
  is compiled by ESPHome for a separate ESP32 accessory. Its fixed ring
  receives a C++ vector on the ESPHome loop and writes ArduinoJson replies.
  The [standalone test](../modules/closet_ir/tests/ring.cpp) exercises that
  same implementation. A Rust version would add an Xtensa build and a
  second ABI for callbacks and the ring. The accessory currently installs
  from a YAML package and header. Neither the accessory nor the PC matcher
  is a dependency of the P4 image.

## Verification during the review

- The previous and revised switch CLIs agreed on 46 invocations of the
  public [switch fixtures](../tests/config/switch_preview.py), including
  extra JSON exports and 26 rejected commands. Compare status, output and
  diagnostics using the same example and input files.
- The page and settings batch passed 162 tests. The [catalog test](../rust/app/policy/src/documents/controls/catalog.rs) changes each control in isolation. An empty Home override inherits the ordinary Home bindings while an explicit `none` stays hidden after [export](../rust/app/product/tests/wheel/controls.rs).
- The following 159-test handset and configuration batch included the 64 KiB document boundary, 128 buttons, invalid polygons, all visibility tags, actual handset drawings, installation and activation. Source profiles may have IP commands. Installed profiles must already contain resolved assignments.
- The keyboard and display batch passed 170 tests with graphics enabled. The key table covers exactly usages 4 through 101. A test checks every possible usage byte against all four modifier choices. The graphical test compares partial and full redraws.
- The touch and key changes passed 152 tests across the policy, panel and product crates, then three new checks and the rest of the 86 policy unit tests. These cover movement outside the glass, a dial turn while holding a list item, and all 4,096 player permission masks. The live path now sets one mask instead of visiting all 77 actions per update.
- All 63 selected settings, contact and dial tests passed after changing shortcut storage. [Counting tests](../rust/app/product/src/room/shortcuts/tests.rs) verify zero menu requests on installation, an idle tick or an ordinary key, one on first open, reuse on reopen, and fresh loading after reconfiguration.
- The live dial split passed 162 tests including stale releases, route changes, competing controls and frame comparisons. All 19 steps in the [display sequence](../tests/migration/trace.py) agreed with the cutover on results, band counts and invalidated and submitted pixels in both local and Webmin modes. Full results also matched the [C++ reference](../tests/migration/pre-frame.json). The instrumented host requested 69 fewer allocations and 10,101 fewer bytes in each mode. These are totals across the sequence, distinct from peak live memory.
- The control batch passed 141 tests, including stale volume replies and outlet reassignment. An additional comparison against the cutover policy agreed on 300,000 generated direct-control updates, covering decisions, deadlines, outstanding requests and permitted outlets. It included clock values near both 32-bit and 64-bit rollover. The benchmark still measures 4,000 level round trips with setup outside the timer.
- The scene batch passed 164 tests. Delayed signals were discarded across an input change without modifying the worker sample. Repeated inputs retained their original stability time while newer read timestamps displaced older ones. The preceding live image passed volume, compression, assistant, handset and panel runs in ESP-EMU.
- The reservation batch passed 164 tests. The [queue test](../rust/app/product/tests/equipment.rs) tries both matching and mismatched cancellation for each of four job types and changes each of six source counters in isolation. Both board variants passed Clippy, live and release images linked, and the firmware symbol checks passed.
- The combined device run after the queue and pairing changes passed with four clients, two viewers, local scrolling during a held read, three TV reconnects, a missing receiver reply and a single Disc IR selection. Six separate ESP-EMU runs covered discovery, access, browser ownership, scenes, Shield and room setup.
- The routing batch passed 161 tests. The [route matrix](../rust/app/product/tests/routes.rs) now has independent expectations for 18,432 combinations of presets, aliases, ports and equipment flags. It no longer uses either implementation to predict the other's answer.
- The page cleanup removed the 896-line accessor module. The page tree
  including its root went from 3,512 to 2,080 lines at this step. Glyphs
  use Rust Unicode escapes. The three number labels use the existing itoa
  dependency directly. The [touch test](../rust/app/panel/tests/touch.rs)
  tries every restore section and fractional scroll position with 57-pixel
  rows. No pixel in the opening row may confirm a reset. The [wheel test](../rust/app/product/tests/wheel/layout.rs)
  also round-trips distinct observer and receiver labels and geometry.
  194 tests passed. All 19 local and full traces matched the cutover, and
  their full results matched the old C++ fixtures.
- The encoded response cache passed Webmin viewing, slow readers, editing,
  old revision rejection and remotes in ESP-EMU. The combined workload
  included a local swipe, a held read, four active clients, two viewers,
  three TV reconnects and lost-reply handling.
- The offline picker survey agreed before and after on 434 brand/type
  lists with multiple decoded sets. One key narrowed 404 of them. A pair
  narrowed 180 further. This uses an existing local Flipper index.
- The 96-row PPA build linked four wrappers and five generated diagnostic
  callbacks. Reconfiguring the same tree to `off` removed all nine.
  For that build pair the trial added 2,860 bytes of linked code,
  320 bytes of read-only data and 160 bytes of static RAM. Both images
  padded to 4,325,376 bytes before signing. These figures compare
  the two modes on the same source snapshot during the review.
  Threshold and error accounting are covered by host tests. Neither a
  successful link nor simulation measures the physical display.
- The host suite passed all 47 CTest cases after the client and switch
  changes. The HID review retained all 70 descriptor bytes and passed
  the four host map fixtures. The [P4 probe](../rust/probes/src/hid/mod.rs)
  reached `HID offline check passed` in ESP-EMU with both synthetic
  connection orders, malformed reports, reconnects and held-key release.
  Live radio and application behavior still need a hardware trial.
