# Rust application review

This work follows the [application cutover](rust-cutover.md). The comparison
point is the working Rust implementation at that milestone. See the cutover
for the older C++ application, system diagrams and its earlier benchmarks.

The [package map](rust-modules.md) tracks the later modularization.
The timings and sizes below describe the named review checkpoints.
Use the map for today's package ownership.

## Module checks after the review

The [dependency table](../rust/check.py) checks both declarations and
actual resolved features. The [desktop export](../tests/module_reuse/export.py)
ran the 15 dial tests and rendered 68 cases after omitting the firmware.
The separate services export ran 78 tests without the controller, panel,
simulator or board.
It copies the public factory inputs, never the installed private records.

[Station tests](network-recovery.md#losing-the-wi-fi-lease) use
the board's scheduler with a simulated radio. They now exercise startup,
missing events, stalled leases, repeated interruptions and recovery
after one and ten minutes. The [original traces](network-recovery-baseline.md#radio-and-lease-acquisition)
show the former retry limit. Physical qualification remains under NET-05.

The driver tests cover reconfiguration after a key lookup fails, stale
authorizations and private fields in catalog replies. The storage tests
exercise the same approval and recovery transaction with memory-backed
banks and an actual host directory. The update tests cover split USB
frames, verifier failure, source changes, cancelling a read, duplicate
images and file changes between inspection and approval.

[Webmin](rust-modules.md#from-an-https-request-to-a-reply) maps each request
to a [command](../rust/app/webmin/src/route.rs) once. Its session table owns
the shared password cooldown and at most six active logins. A conditional
read uses the [view tag](../rust/app/webmin/src/etag.rs) for that session.
An unchanged response carries no state document. Four headless reader tests
cover controls changing without a repaint, old pictures finishing after new
ones, failed captures and 96-event history rollover. Eight request tests
cover expired and replaced owners, interrupted reads, invalid credentials,
pairing permission and conditional tags for two simultaneous browsers.
Malformed requests, cancelled holds, disconnects and reader eviction ran
through the live firmware in ESP-EMU.

[Approval policy](rust-modules.md#setup-and-browser-ownership) owns one
setup window. Login credentials stay in the HTTPS task. The room uses an
independent per-login identifier. Setup tests distinguish local input,
the mirrored dial, Webmin forms and USB import. A fresh setup window
cannot approve an old volume edit or an old equipment selection.
The live emulator covered access, concurrent viewers, device ownership,
discovery, the editor, volume limits, Home Assistant, receiver control,
Shield and room recovery. A cold restart preserved the saved records
and pairing information without repeating the last command.

### Equipment without the display

[Worker commands and observations](rust-modules.md#commands-and-observations)
belong to the room. The controller and worker use the same types for volume
evidence, device keys, uncertain delivery and receiver reports. Device
discovery keeps the full address private to the worker when preparing a local
picker. Invalid IPv4 addresses and empty tickets are ineligible. A rejected
or expired ticket cannot be reused.

The configuration tests still cover installed defaults, document validation
and file round trips. The [controller layout tests](../rust/app/controller/tests/layout.rs)
check hidden targets and custom scrolling against the actual panel.
The host run passed 275 tests including the protected receiver and outlet
traces, repeatable frames and the control invalidation cases. It skipped
the optional handset lookup timing comparison.

### Standalone dial and simulated equipment

The [standalone export](../tests/module_reuse/export.py) builds the
[dial](../rust/app/dial/) and [panel](../rust/app/panel/) in an empty project.
It uses two more Rust packages, `touch-regions` and `itoa`. It ran 20 model
and input tests, 13 panel tests, the [input example](../rust/app/panel/examples/input.rs)
and the [LVGL example](../rust/app/panel/examples/press_release.rs).
The service code, configuration parser, scene sequencer, Bluetooth simulator
and receiver trials are outside this export.

The [controller checks](../rust/app/controller/tests/contacts.rs) cover
a receiver replacement between down and up, a stale queued press, a TV
replacement with a held handset key and a repeat of the same identity.
A new identity cancels the old key. An unchanged identity keeps the press.
A fresh tap succeeds in both cases. These tests use synthetic identities.
They do not measure the physical radio reconnect time.

### Receiver monitor and capture

The [receiver monitor](rust-modules.md#receiver-displays) ran from
a supplied face with synthetic observations. Three tests exercise
separate zone and signal expiry, a player reading across loss and rejoin
on the same input, and an extra completion after failure. The optional
step trial takes its page definitions from the host. The desktop export
has no live controller, equipment worker or firmware package. It runs
the monitor example, desktop input and views, the simulated scene and
68 rendered cases.

Two [recorder tests](../rust/app/room/src/device/recorder.rs) check
unavailability, input aliases across captures, standby, invalid settings
and signal round trips. Both firmware and desktop retain the same public
input labels and use aliases for raw codes and custom names.

### Desktop input and page rules

A [desktop press](../rust/desktop/src/controls.rs) carries one key, one
side control or a signed number of crossed rows. A drag displaces a key
on the same motion report. Only the side controls can arm a live step.
The [application](../rust/desktop/src/app/input.rs) applies the simulation
events. The display has no translation table for Bluetooth events or
switch faults. Input, Shield revision checks and the 68 detached desktop
examples passed.

[Page validation](../rust/app/policy/src/documents/geometry.rs) uses the
same ring definition when reading a page and checking its effective
actions. The step page has no side sectors. A hidden sector on a normal
page must still have valid dimensions. The dial owns circle contact,
rectangle bounds and the visible list edges. The tests cover tangent
circles, hidden controls, per-scene changes and menu scroll limits.

### Handset drawings at installation

The [drawing library](../rust/libs/handset-artwork/) takes an SVG and
a list of button spans. It validates the drawing, determines which rows
can disappear and returns the shift of each retained key. The optional
[map adapter](../rust/libs/handset-artwork/src/map.rs) checks the entire
polygon array before editing either caller-owned value. It also handles
the original order of the visibility mask. No filename, action, digest
or role is part of the layout interface.

A temporary comparison tried visibility masks derived from all available
tags and single-button omissions for the six supplied drawings. It
compared the return status, complete output maps and SVG bytes against
the previous implementation. All 397 distinct cases matched, including
114 rejections. The permanent tests cover spanning and partial rows,
the footer, invalid or nested keys, a bad last vertex and a second pass
over processed art. The storage and public settings tests exercise
installation. The live emulator exercised the remotes and Webmin editor.

The library builds separately for the host and bare RISC-V with and
without the JSON adapter. A normal configuration, simulation, room or
tools build has no artwork or XML dependency. The configuration crate
uses the adapter only to check factory profiles in tests.

### Scene commands and delayed writes

The [scene policy](../rust/app/policy/src/scene/command.rs) describes
a power change with an on/off choice. A switch command also carries
its slot, optional flag and group. A request to observe missing evidence
cannot turn into a write. A receiver input comes from the selected scene.
An audio change names a setting and resolves it against the same scene.
A command and its delay have separate owners so changing a wait cannot
start a fresh retry budget.

[Live and simulated dispatch](rust-modules.md#from-a-scene-decision-to-a-device-request)
both check the role for a switch. A delayed write or stale confirmation
keeps its original target. The simulator keeps the intended action and
delivery time together, with no input or audio placeholder on a power
request. A change of layout must keep the original role or discard the
pending operation. The public reports still describe devices, settings,
groups and power in the original format.

- The policy, room, controller, simulator and tools passed 202 tests.
  [Recorded trajectories](../rust/app/room/tests/sequence/trajectories.rs)
  checked 12,989 decisions in 1,500 sequences, including remaining delays.
- All 239 planner executions matched the application cutover byte for byte
  on output and diagnostics, including the exit codes for 188 successes,
  44 failed rehearsals and seven usage errors.
- The P4 scene checks covered cancellation while a switch write was held.
  The assistant and volume runs also passed. Both board variants linked.
  The release desktop suite passed all 48 checks.
- Checking each of the 34 packages separately exposed a missing test
  feature in the tools. Its dial tests explicitly request the simulator
  dashboard. Normal tools builds keep it disabled. The [individual
  checks](../rust/check.py) and the workspace Clippy run both passed.

## Where changes belong

| Change | Owner and invariant |
| --- | --- |
| Page content and touch | [The page planner](../rust/app/panel/src/pages.rs) borrows the face and dispatches each layer directly. Network and handset painters require their data. [List geometry](../rust/app/panel/src/pages/lists.rs) and the model's settings list supply both drawing and hit-testing. [Receiver and observer](../rust/app/panel/src/pages/details.rs) share a readout layout with independent field values. USB and Webmin keep the same page keys. |
| Outlet groups, guard order, delays and conflicts | [Switch plan](../rust/app/policy/src/switches.rs) and [document reader](../rust/app/policy/src/documents/switches.rs). Installation and the scene editor share one expansion rule. Preserve first mention, the strongest requirement and the longest applicable delay. |
| Private HA assignment | [Product role checks](../rust/app/config/src/roles.rs). A saved account may contain retired roles. A new submission may only name current public roles. |
| Scene audio and playback | [Target validation](../rust/app/policy/src/documents/targets.rs) returns typed goals. [Audio policy](../rust/app/policy/src/scene/audio.rs) owns order, signal freshness and codec branches. The product maps a setting to a receiver command. |
| Settings edits | The [file catalog](../rust/app/policy/src/documents/files.rs) defines all 23 entries in export order. [build.rs](../rust/app/config/build.rs) embeds the matching factory inputs. [Review](../rust/app/policy/src/documents/replacement.rs) separates user-visible sections from exact file changes and a reload decision. [Export](../rust/app/policy/src/documents/render.rs) formats just the changes against an installed base. |
| Page controls | [Catalog](../rust/app/policy/src/documents/controls/catalog.rs) maps each of the 53 editable controls to a single binding. [Validation](../rust/app/policy/src/documents/controls.rs) returns resolved actions with the layout only on success. [Product](../rust/app/config/src/pages.rs) owns private button data. [Export](../rust/app/config/src/pages/export.rs) borrows the layout. |
| Key names and availability | [Model keys](../rust/app/dial/src/model/keys.rs) owns the configuration spelling, slot membership and permissions shared by the painter and keyboard. A remote control request is checked against the [browser vocabulary](../rust/app/policy/src/dial/browser.rs) before it reaches the dial. |
| Touch feedback | [Page writer](../rust/app/panel/src/picture/write.rs) keeps the original zone, action and activation rule. [Contact](../rust/app/dial/src/gestures.rs) separates detents, physical edges and complete browser gestures. [Touch surface](../rust/app/panel/src/touch.rs) binds the hold to the displayed page and row identity. The command buffer for drawing retains its compact format. |
| Editing shortcuts | [Editor](../rust/app/room/src/shortcuts.rs) shares immutable bindings with installed settings. The [action catalog](../rust/app/room/src/shortcuts/catalog.rs) is built when a guide or editor is displayed. Confirmation produces a new snapshot. A failed desktop save preserves the original. The live owner collects a pending snapshot once. |
| A live update | [Dial](../rust/app/controller/src/live/dial.rs) orders the work. [Input](../rust/app/controller/src/live/dial/input.rs) drains physical contacts before browser input. [Handset](../rust/app/controller/src/live/dial/handset.rs) keeps an already checked release distinct from a named shortcut or browser coordinates. [Equipment](../rust/app/controller/src/live/dial/equipment.rs) rechecks the route after scene and menu decisions. [Publication](../rust/app/controller/src/live/dial/publication.rs) exports the visible state and takes the pending effects after painting. |
| Volume and other commands | [Dial controls](../rust/app/policy/src/dial.rs) consume one selection at a time. A [volume session](../rust/app/policy/src/level/session.rs) owns the ticket across dispatch and replies. The [live receiver](../rust/app/controller/src/live/volume.rs) shares the last reading only while feedback is pending. The [outlet goal](../rust/app/policy/src/direct/goal.rs) checks the current role assignment before sending. |
| Scene updates | [Scenes](../rust/app/controller/src/live/scenes.rs) accepts a poll, a delivery with ticket, or a disconnect. The [poll](../rust/app/controller/src/live/scenes/observations.rs) filters stale signals on a borrowed view. The [report](../rust/app/controller/src/live/scenes/report.rs) projects the result for the panel and history. A display-only change may remove confirmation without authorizing a write. |
| Device jobs | A job carries a single [reservation](../rust/app/equipment/src/lib.rs). Level, direct, lighting and scene cancellations are distinct even if numeric IDs coincide. A scene cancellation matches the run, while a receipt matches both run and step. Each named source retains its captured generation for the final check. |
| Board updates | The [controller](../rust/app/product/src/board/controller.rs) admits input, runs the dial and publishes to LVGL while holding the display lock. It releases the lock before applying local edits, retiring operations and dispatching work. [Setup forms](../rust/app/product/src/board/pairing/forms.rs) parse requests. [Setup](../rust/app/product/src/board/pairing.rs) owns approval, expiry and one-shot results. |
| Player routing | [Routes](../rust/app/policy/src/routing/players.rs) groups canonical receiver inputs at installation. The simulator and live dial use the same explicit TV port rules, unique preset index and player type. [Configuration](../rust/app/config/src/wheel.rs) handles receiver aliases. The dial looks up the preset ID only when needed. |
| Durable settings | [Activation](../rust/app/storage/src/wheel/activation.rs) binds the receipt to the reviewed bytes and revision. Recheck external state before each write. [Recovery](../rust/app/storage/src/wheel/recovery.rs) owns the prior wheel, repair and interrupted reset. |
| Handset storage | [RMT2](../rust/app/policy/src/documents/assets.rs) validates every range before exposing borrowed slots. [Records](../rust/app/storage/src/records.rs) inflates one slot and checks the actual profile, selection and drawing digest. |
| Handset selection | [Profile reader](../rust/app/policy/src/documents/profile/packed.rs) builds one checked set of regions and vertices for drawing and hit testing. [Visibility and overrides](../rust/app/policy/src/documents/profile.rs) use the original button order. [Installation](../rust/app/config/src/handsets.rs) resolves private IR choices and strips authoring data. |
| USB update exchange | [Packet framing](../rust/app/update/src/wire.rs) owns header numbers, optional fields, length and checksum. The uploader borrows the data payload. A separate peer fixture builds the bytes independently. |
| Receiver feedback | [avr-control](../rust/libs/avr-control/) returns Rust labels. [Scene audio](../rust/app/config/src/audio.rs) stores an optional value of the correct type per setting. Iterate in policy order. Distinguish absent data from a reported off setting. |
| State and service commands | [The HA client](../rust/clients/assistant/src/lib.rs) accepts a service acknowledgement without manufacturing an observation. Only a [reading](../rust/clients/assistant/src/reading.rs) can confirm an outlet. The [desktop example](../rust/desktop/src/observation.rs) owns room-specific roles. |
| Player messages | [player-wire](../rust/libs/player-wire/) uses Rust strings and typed playback states. HEOS keeps zero progress distinct from missing data and clears source and timing on a track change. |
| HID routing | [media-keys](../rust/libs/media-keys/) represents a destination as a nonzero token. No report and a neutral release are distinct. [hid-input](../rust/hid/) compiles descriptors once per peer and validates outgoing usages before notification. |
| Keyboard shortcuts | [Trigger](../rust/app/policy/src/shortcuts/keys.rs) checks the HID usage and distinguishes the four modifier choices. [Menu](../rust/app/policy/src/shortcuts/menu.rs) pairs the touch action and label. [Editor](../rust/app/policy/src/shortcuts.rs) edits an existing typed list, including conflict confirmation. [Product](../rust/app/room/src/shortcuts.rs) resolves device actions and commits after save. |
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

The [open viewer](../rust/app/controller/src/live/panel/viewer.rs) holds one reference
to the checked index with its asset and configuration. A contact batch
can replace view state only after all edges and the final outline pass.
The drawing code reuses the outline bounds for partial redraw. The role
is a device enum. A missing authorization spends the current release,
and a stale asset cannot take a release from a newer picture.

Run the [lookup comparison](../rust/app/config/tests/handsets.rs) from
`rust` with `cargo test --release -p puck-config --test handsets -- --ignored --nocapture lookup_cost`.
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

The [receiver projection](../rust/app/controller/src/live/readings/receiver.rs) reuses
the last reading when the dial is its only owner. A pending command or an open
preview retains an immutable Arc. Rust copies the reading on change while that
reference is held. Missing input, level or mute still disables writes. Unknown
audio settings clear the signal. The [tests](../rust/app/controller/tests/live_display.rs)
also keep a previous sample alive while the receiver disappears.

[Drawing commands](../rust/app/controller/src/view/commands.rs) emit the same
arrays into editable previews and the HTTP response. The HTTP task encodes
a public drawing once per picture revision. [Response assembly](../rust/app/controller/src/view/response.rs)
adds the current serial, control version, session-specific data and other fields
on every request. The cached bytes are a complete array generated from a checked
drawing. Serde writes all variable fields, including external labels. The
[frame tests](../rust/app/controller/tests/frames.rs) check decoded equality for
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

- [Elements](../rust/app/panel/src/picture/element.rs) carry the fields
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
- [All three contact queues](../rust/app/dial/src/gestures/queue.rs)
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

The [installed handset](../rust/app/controller/src/live/panel/catalog.rs) resolves
the IR emitter and learned commands once. Multiple presses share an immutable
command. Replacing a setting cannot invalidate data in a queued order. Public
reports contain the action and device only. The [session](../rust/app/controller/src/live/panel.rs)
consumes each physical release, including releases denied by an obsolete or
missing observation. The [overlay](../rust/app/controller/src/live/panel/overlay.rs)
reuses its previous feedback buffer. A changed message alone invalidates the
banner.

The [demonstration dial](../rust/app/sim/src/dial.rs) owns the model
and delegates input, display updates and console tests to separate modules.
Presentation and input use the same [button state](../rust/app/room/src/buttons.rs).
Live feedback is sampled again after dispatch. The demo reuses monitor,
player and panel strings. A [240-tick comparison](../rust/tools/tests/dial/main.rs)
checks the entire face and monitor against a fresh instance across network
loss, reconnection, shutdown and scene changes.

- The [outlet picker](../rust/app/sim/src/switches/outlets.rs) retains
  the proposed assignment, return position and a different confirmation row.
  [Scene drafts](../rust/app/sim/src/switches/draft.rs) require
  a receiver-on source. Before and After route use the same phase type
  as the plan. Desktop saves a complete JSON object. The monitor escapes
  non-ASCII characters when writing the serial line. Only builds offering
  the demonstration editor retain copies of eligible source objects.
- The [simulated transport](../rust/app/sim/src/equipment/pending.rs)
  owns one payload and deadline. Delayed outlet writes follow the role ID
  across a reorder. Removing that role cancels the simulated write. A
  stale or malformed request cannot claim a second slot.
- [Room previews](../rust/app/room/src/preview.rs) borrow existing
  goal labels and receiver readings. [Route checks](../rust/app/room/src/run/routes.rs)
  reuse the player and TV decision. [Log formatting](../rust/app/room/src/run/report.rs)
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
table fails without issuing a command. The [manual outlet](../rust/app/room/src/manual/outlet.rs)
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
[room tests](../rust/app/room/tests/room.rs) cover replacement during
a write, fresh reads before a retry, and a lost reply followed by a
matching observation.

## Settings and scene properties

The [menu session](../rust/app/dial/src/menu.rs) holds navigation
history and the two original timers. It now edits the visible model
directly. The caller handles a named outcome, including explicit
confirmation of restore. [Lists](../rust/app/dial/src/model/lists.rs)
own fractional scrolling, keyboard selection and visible settings.
[Display state](../rust/app/dial/src/model/display.rs) owns wake
and timeout behavior. The old 13-field menu copy and the unused numeric
key exporter are gone. Webmin uses the
[page catalog](../rust/app/config/src/pages/export.rs) directly.

[Property validation](../rust/app/policy/src/documents/properties.rs)
returns alias references, authored goal keys, TV ports and codec branches.
[Room expansion](../rust/app/config/src/properties.rs) validates
the receiver commands for every scene before consuming a single authored
field. The loader no longer builds a temporary JSON result, reserves
16 KiB for it and parses it again. Only the selected fields are serialized
for the bounded input parser. Both the editor and the loader check the
same public setter and readback pairs. [Tests](../rust/app/config/tests/wheel/properties.rs)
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

The [rehearsal](../rust/app/sim/src/rehearsal/hid.rs) accepts typed
players, keys and HID reports. Its [bounded output](../rust/app/sim/src/rehearsal/hid/turn.rs)
carries just the data each action needs. A release names the original
player. A navigation report includes its connection ID. If more than
four effects are needed, the previous controller state is restored.
[Projection](../rust/app/sim/src/rehearsal/hid/view.rs) builds menu
rows directly and shares their ordinary selection flags. Static device
names and comparison codes are borrowed. The [simulator](../rust/app/sim/src/hid.rs)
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

## A new Webmin viewer during a swipe

An extra connection can cost local frames before the first handler
runs. With the [earlier preview change](rust-results.md#editing-while-touching-the-dial)
still in place, the first swipe after each of three fresh boots of the
worker-subscription build read 16, 16 and 15 of 17 reports respectively.
Every swipe still landed at the correct 17 px offset. The timed image
also lost one report.

To isolate the delay, trace connection, TLS completion and response
completion alongside guest touch reads and changed bands. In one run
the 31,369 byte preview response finished at 213 ms, the unread sample
was offered at 280 ms and the second viewer finished TLS at 540 ms.
Warming both sockets first or running just the preview kept all reports.
Two viewers with no editor also gave a long display gap.

Change just the IDF HTTPS task priority on the same timed sources. The
table shows individual trials in guest milliseconds. One connection is
already open. The second makes a fresh connection at the first point of
the 40 ms per report swipe. The response column ends when that viewer
receives its first full dial body.

| Work | Server priority | Reports read | Longest panel gap | First dial response |
| --- | --- | ---: | ---: | ---: |
| Preview and viewer | IDF default 5 | 16/17 | 100.1 | 555 |
| Preview and viewer | 2 | 17/17 | 50.1 | 590 |
| Preview and viewer | Main task 1 | 17/17 | 66.7 | 475 |
| Two viewers | IDF default 5 | 17/17 | 116.8 | 469 |
| Two viewers | 2 | 17/17 | 100.1 | 351 |
| Two viewers | Main task 1 | 17/17 | 50.1 | 275 |

[Webmin](../rust/bridge/web.c) now shares main task priority from socket
accept through response write. This removes both the one-handler priority
override and the call to restore it on each return path. The simulated
OTA browser and peer servers retain their existing schedule. In the
full instrumented workload all three preview swipes read 17/17 with
50.1, 50.3 and 66.7 ms worst gaps. The six concurrent taps and three
offset taps reached the new page. The local save, stale edit and logout
checks also passed.

Repeat the complete workload on three fresh boots per regular image.
The nine busy swipes consumed 149/153 reports before and 153/153 after,
with the longest gap between panel changes going from 100.3 to 66.9 ms.
The two ordinary builds also differ in their HTTP client and display
lock cleanup. Only the priority experiment above holds the other
source fixed. Scheduling varies with packet timing. These examples do
not predict physical TLS latency or guarantee delivery at 60 Hz.

### Two viewers with their own connections

Repeat the [motion test](benchmarks.md#equipment-and-contention) on
the worker-subscription and HTTPS builds above. Drive 240 positions in
four guest seconds. Count panel changes and changed dial versions in the
middle three seconds. Request times include the whole four seconds. Each
row is the median of three boots. Values on either side of the arrow are
before and after the HTTPS change. Alternate the order of each pair.

| Dial readers | First panel change, ms | Overwritten reports | Panel changes/s | Active viewer changes/s | Active request p95, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| None, original run | 35.4 -> 33.3 | 8 -> 8 | 58.0 -> 56.0 | - | - |
| One, original run | 43.3 -> 35.8 | 17 -> 14 | 55.0 -> 53.0 | 11.7 -> 12.3 | 25.6 -> 25.5 |
| Two, shared connection pool | 43.1 -> 38.6 | 35 -> 15 | 50.7 -> 55.0 | 11.7 -> 11.0 | 26.0 -> 127.4 |
| Two, separate warm connections | 40.6 -> 29.6 | 24 -> 16 | 53.3 -> 54.0 | 11.7 -> 11.7 | 30.3 -> 25.7 |

The shared-pool result exposes a real tradeoff in this workload. The
active viewer's p95 gap between changes rose from 97.8 to 178.4 ms.
Connection tracing found that the second login could reuse the first
session's socket. Later concurrent reads opened fresh TLS connections
during motion. Two cookie jars alone do not model two warmed devices.
The cold connection and shared-pool results remain useful for reconnects.

Add `--separate` to give the second viewer its own HTTPS agent from login
onwards. No read opened a new connection in any of the six two-viewer
trials. With the new firmware the 80 ms and 240 ms viewers received 11.7
and 4.0 changed versions/s respectively. Their request p95s were 25.7
and 25.8 ms. The active viewer still had a 143.5 ms p95 gap between
changed versions. A fast response can carry a version already seen.
These are guest observations. They omit browser painting, actual Wi-Fi,
touch scan latency and the physical panel.

### Scroll damage and touch latency

A Settings scroll used to invalidate a full 466-column strip for the
list marker. A row only partly inside the window could extend the strip
past its vertical edge. In one 60 Hz trace the guest invalidated 128,150
pixels on a move. From the first scrolling move at 37.3 ms to the last
LVGL flush took 14.3 ms. Several later move intervals reached 17 to 19 ms.
The next input could arrive before the previous report had been consumed.

[Frame resolution](../rust/app/panel/src/presenter/frame.rs) now clips
the bounds of each child to the same vertical window used for drawing.
The marker paints nothing. It retains the union of visible child bounds
so that a change to the window still invalidates the old and new contents.
The algorithm reuses the existing extent array. Touch geometry, renderer
commands, Webmin's complete list, the 8 ms input interval and the 16 ms
refresh interval are unchanged.

[Frame checks](../rust/app/controller/tests/frames.rs) compare incremental
draws to full 466-row renders and keep both pre-port checksums. Additional
Settings and Choices frames exercise row boundaries, reversals and jumps
at 50, 96, 128 and 466 rows. On partial surfaces each test scroll must
submit fewer pixels than a full-width strip of the list height.

Repeat the [normal-image motion trial](benchmarks.md#equipment-and-contention)
with `--separate`. The two builds differ only in the extent calculation.
Use three boots per build in alternating order. None of the readers
opened a fresh connection during motion. Each cell is the median of
three runs before and after. The active reader requests every 80 ms.

| Readers | Changed frames/s | Missed reports per swipe | First change ms | Panel gap p95 ms | Active changes/s | Active GET p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 58.0 -> 60.0 | 8 -> 0 | 39.1 -> 35.3 | 17.1 -> 16.8 | - | - |
| 1 | 55.3 -> 60.0 | 14 -> 0 | 38.6 -> 29.3 | 33.4 -> 16.8 | 12.3 -> 12.0 | 25.5 -> 15.6 |
| 2 | 53.7 -> 60.0 | 16 -> 0 | 32.3 -> 36.8 | 33.4 -> 16.7 | 12.0 -> 12.0 | 30.3 -> 20.9 |

Across all nine swipes the original consumed 2,053 of 2,169 reports.
The new build consumed all 2,169. Seven of the nine new runs produced
180 changed frames in the three-second measurement. The other two
gave 175 and 177. First change still depends on scan phase. In the
two-reader case it was 4.5 ms later at the median. This trial added
1,138 bytes of live executable code and 1,200 bytes to the live image.

The first pair also ran `--require-taps`. Both delivered 54/54 contacts
and every required reader saw the new page. Each row below combines
nine 20 ms and nine 96 ms contacts with the same reader count. Times
are guest milliseconds from down to cue or from release to the indicated
result. A viewer finishes on receipt of the changed JSON.

| Readers | Median cue before / after | Median center before / after | Slowest center after | Active median after | 240 ms reader median after |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0 | 38.6 / 40.3 | 61.1 / 60.5 | 68.3 | - | - |
| 1 | 40.2 / 42.7 | 59.4 / 61.8 | 70.8 | 76.3 | - |
| 2 | 40.5 / 38.5 | 61.8 / 62.7 | 70.5 | 76.3 | 180.2 |

The primary benefit is sustained motion. A page change still needs a
full repaint. A traced 96 ms press reached the end of the Rust decision
about 0.22 ms after the firmware captured the release and the last LVGL
flush about 29.2 ms after capture. Register polling and emulated DSI
delivery contribute to the total seen at the center line.

Two earlier trials without `--separate` exposed the cost of a second
connection starting on the first two-viewer tap. The second viewer's
TLS completion came 506 and 671 ms after injection. Its changed reply
arrived 501 and 666 ms after release. The local cue took 45 and 46 ms.
This is a connection cost even when both cookies are already valid.
Neither the guest CPU timings nor DSI events measure a physical panel.

### First change after an idle Webmin view

Run the shipped [feed scheduler](../modules/local_admin/room/dial_feed.js)
with guest time and one warm HTTPS session on the list repaint build.
Use a settled Home frame whose last update was two seconds ago. Prime
the scheduler with an unchanged conditional read and inject a 96 ms
contact at each offset from 0 to 1,150 ms in 50 ms increments after
that read. This spans a common cycle of the three intervals. Alternate
the order of the three settings each time. Change only the visible
idle interval. Use the normal 80 ms pace as soon as a new frame arrives.
Stop when the client receives Handsets. The observer runs the browser
scheduler and HTTP requests, excluding DOM rendering and the separate
full-dashboard timer.

| Visible idle interval | Idle requests/s | Median release to HTTP ms | p95 ms | Slowest ms | Median release to center pixels ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 600 ms | 1.67 | 233.3 | 505.4 | 506.0 | 59.7 |
| 300 ms | 3.33 | 113.5 | 220.6 | 226.5 | 59.7 |
| 240 ms | 4.17 | 89.7 | 155.6 | 156.5 | 60.0 |

All 72 trials reached the new page. Unchanged conditional replies took
a median 10.4 ms and returned no body. The new 240 ms choice costs
2.5 extra requests per idle second per visible browser. A held touch
may itself advance the serial and put the viewer back on the active
schedule. These results apply to the tested contact duration and phase
grid. They are not an upper bound on a future request. Active readers
still start at most one GET at a time, back off to 1.5 s on failure
and stop on hide. The [controlled clock test](../modules/local_admin/tests/check_feed.mjs)
checks the new start spacing, validator reuse, input receipts and
recovery.

## Sharing Webmin snapshots

This follows the [measured control build](#firmware-motion-and-webmin).
[Positions](../rust/app/controller/src/live/panel/positions.rs) keeps the
saved record key and image digest for each installed device. A zoom or
drag changes the shared public object in place if the room owns it.
An outstanding HTTP reader keeps its original positions and revision.
Loading the same profile with a different drawing cannot inherit the
old position. A failed storage write stays pending for the next save.

The [room](../rust/app/product/src/board/reports.rs) retains public
controls until the page, controls or scene time changes. A dial read
captures those controls and handset positions by reference and takes
a new copy of the control version, picture number, serial and browser
permission. The [web task](../rust/app/controller/src/view/response.rs)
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

[The device binding](../rust/app/controller/src/live/direct/binding.rs)
compares source, generation, codec and readback. [The rehearsal](../rust/app/room/src/manual.rs)
can omit transport waits. Both paths share the same messages for a
[write](../rust/app/room/src/manual/delivery.rs) and a
[one-shot lighting action](../rust/app/room/src/manual/lighting.rs).
The control tests cover a stale receipt after a replacement in the same
turn, simultaneous feedback, a new installation in the same millisecond,
unchanged state, and exact agreement between live and simulated retry
logs. The revised policy also matched the preceding implementation on
300,000 generated turns.

## Account enrollment

The [running client](../rust/app/profiles/src/account.rs) can read
an approved account. [Enrollment](../rust/app/profiles/src/account/enrollment.rs)
owns the pending token and server. Only a successful lookup provides a
verified selection. A refresh checks the origin first. An unavailable
device can keep its existing assignment, but cannot be newly assigned.

USB and Webmin now use the same [proposal](../rust/app/profiles/src/account/proposal.rs).
It is either a request to forget the account or the selected switch and
lighting links. A preview can read the links without duplicating the
token. The room rechecks the approval owner and settings version before
applying a change. The save consumes the proposal, checks its origin once
more and encodes the private record directly into a buffer cleared on
drop. A cancelled request needs no serialization. The [USB templates](../rust/app/profiles/src/account/files.rs)
are separate from private storage.

The tests exercise a server change between selection and approval,
invalid or missing assignments, explicit removal, unchanged offline
links and token handling. ESP-EMU exercised the read-only preview,
targeted reads, a missing response, USB replacement, account removal
and reboot with the desktop equipment service disabled.

### Home Assistant requests in the equipment queue

[Webmin on the board](../rust/app/product/src/board/assistant.rs) checks
the replacement address, owner, attempt and settings generation. The
same adapter resets the USB token entry before submitting a file.
The [worker](../rust/app/equipment/src/enrollment.rs) receives only the
roles and the values for a connect, preview, assignment or file import.
A new attempt owns its own session. Temporarily losing a server during
preview leaves that session available for a deliberate retry.

[The queue](../rust/app/equipment/src/queue.rs) no longer accepts arbitrary
setup callbacks. An ordinary control keeps its request for preflight or
delivery. A setup receipt carries the purpose, approval number and reply.
The original request drops before the queue lock, including a submitted
PIN or token file. A proposed change still retains the session it needs
until the room accepts or discards the change. Only the room writes
a private record after matching the active attempt and approval.

[Host tests](../rust/app/equipment/src/enrollment/tests.rs) exercised
discarding a proposed change, retrying after a failed preview, releasing
an abandoned session and importing an unchanged file without a server.
The [firmware test](../tests/standalone/check_assistant.mjs) ran on both
sides of the change. An HTTP 503 did not require re-entering the token.
Closing setup during an assignment invalidated the ticket. The delayed
answer saved no account. A new approval and discovery succeeded.

### Webmin shutdown and network changes

The [inbox](../rust/app/webmin/src/inbox.rs) owns one request slot and
the listener for one lease. The [board](../rust/app/product/src/board/inbox.rs)
provides the wake signal and chooses how to answer the work. A handler
can request a short operation but cannot own the room or run it on the
HTTP task. A [host test](../rust/app/webmin/tests/inbox.rs) uses a
controller that cannot move between threads. Another closes a listener
with an edit still in the slot. The handler gets a 503 before the server
waits for it, and the next listener receives no old edit. A failed start
now schedules a retry on the same lease. The access, ownership and
editor trials passed in ESP-EMU. See [listener retries and dropped browser
reads](network-recovery.md#browser-connected-to-the-puck).

## Worker subscriptions

There are [six room endpoints](../rust/app/profiles/src/endpoint.rs).
The four controllable devices can pair. Discovery has no saved peer.
Cast starts on demand. HEOS belongs to the recorder. The controller
keeps a fixed array of optional [links](../rust/app/product/src/board/equipment/links.rs)
and polls in the same order on every turn. Only the external settings,
reports and protocol fields use string keys. Two scenes pointing at one
receiver input now receive the same report, without an internal flag from
the first scene leaking into the second.

Each [subscription](../rust/app/profiles/src/subscription.rs)
owns its immutable peer or approved account. The Home Assistant task no
longer holds the startup page tree or reconstructs a second account
from flash. The room and driver share one map with a slot for every
role, including empty slots. Rebinding clears the old readings and
advances the worker generation. The [account tests](../rust/app/profiles/src/tests.rs)
insert a new role before a linked outlet and check both snapshots.

The worker [builds a full sample](../rust/app/equipment/src/queue.rs)
before taking the queue lock. It rechecks the generation under lock and
releases the displaced sample or setup callback after unlocking.
Heartbeats still leave any unread reply intact. A drop probe tries to
take the lock during cancellation. The delayed peer tests exercise
competing work, source changes and a fresh operation queued while the
old worker is still returning.

165 host tests passed in this batch. The live image changed from
3,888,752 to 3,876,688 bytes. Board code went from 2,924,176 to 2,911,046
bytes, crossing the secure padding boundary from 4,390,912 to 4,325,376
bytes before signing. See [firmware accounting](benchmarks.md#why-the-images-end-up-almost-the-same-size)
for the original C++ comparison.

## Dispatch and device reports

The [work plan](../rust/app/policy/src/room/dispatch.rs) carries the
actual volume ticket, the direct or lighting operation, or both numbers
identifying a scene and its current step. A press gets its operation
when the room reserves it. Readback and writing remain different kinds
of work. The [board adapter](../rust/app/product/src/board/dispatch.rs)
stores either the displayed receiver snapshot or the Shield revision
with the order. Completion transfers the original label to the dial.
Receiver preflight still checks the linked worker and the displayed
Shield revision. A cancelled, superseded or late request has no fallback
transport.

Repeated switch reports reuse the role names. [Validation](../rust/app/controller/src/live/scenes/observations.rs)
updates the batch in place, so scene and direct controls see the same
power states. An old slot cannot borrow freshness from a neighboring
outlet. A repeated reading keeps its start and stability times. Duplicate
or unsorted slots, invalid timestamps and mismatched generations clear
the batch. [Tests](../rust/app/controller/tests/switches.rs)
also remove and reorder roles. A private assignment must still match
the installed role at the same slot before a service call.

The [device reports](../rust/app/equipment/src/projection.rs)
borrow live samples and compare just the affected fields before copying.
The worker retains the original signal and switch values when they age
out. A change to Cast position alone preserves pending controls.
Changes to the app, the input, the control keys or the rest of the
playback record still reach the controller. [Regression tests](../rust/app/equipment/tests/reports.rs)
exercise simultaneous changes, expiration, recovery and removal.

A Windows release probe fed the previous rebuild loop and the incremental
projection the same samples. Across 2,400 deterministic combinations
of presence, freshness and hidden fields, all public readings, available
keys and five controller flags agreed. The measurements below used five
connected devices, a receiver signal, three TV inputs, a Cast timeline
and up to four assigned outlets. Each of eight processes alternated the
order of the two implementations. Each case warmed up for 16 updates,
then timed 2,000. Times are medians in microseconds. Heap counts include
Rust allocations and resizes during the update. Inputs were built before
timing. These numbers isolate a room observation and exclude LVGL,
transport and serialization to the browser.

| Update | Previous us | Incremental us | Previous heap requests | Incremental heap requests |
| --- | ---: | ---: | ---: | ---: |
| No change | 3.565 | 0.531 | 104 | 0 |
| Cast position | 3.655 | 0.736 | 104 | 0 |
| Receiver input and Cast position | 3.594 | 1.216 | 104 | 19 |

On the signed test images all 22 update scenarios passed. One
[USB shortcut check](../desktop/firmware/tests/updates/check_shortcuts.mjs)
originally tapped on the UART state announcement, before LVGL drew the
review. The rerun waited for the same pages-only review as Webmin and
then issued a single local approval. The checks used ephemeral keys
and emulated devices. They include power interruption, corrupt or
incompatible images, cancelled updates, bootloader rollback, local
approval and a lost USB reply.

### One reading from receiver to dial

The [receiver driver](../rust/app/equipment/src/drivers/denon.rs)
passes a typed Rust reading to [the poll state](../rust/app/equipment/src/receiver.rs).
The worker, [displayed sample](../rust/app/equipment/src/projection.rs),
[contact authorization](../rust/app/controller/src/live/readings/receiver.rs)
and [recorder](../rust/app/product/src/board/capture.rs) share it.
An unchanged zone reuses the last allocation. A volume change can
carry the previous diagnostic fields but cannot renew their timestamp.
A different source cannot inherit the old codec. Expiry hides the
signal both in Webmin and in the dial's authorization snapshot, while
leaving the worker sample intact. Partial values can still be displayed.
A write requires a complete reading and a fresh preflight on the receiver.

At this step the public object was assembled when a value changed.
The [later player pass](#readings-and-setup-requests) defers this to a request.
Only the [desktop fixture reader](../rust/app/controller/src/recording.rs)
needs to recover the reading from this format. Its decode still falls
inside the replay measurement. The application also dropped its private
JSON construction macro. Standard `serde_json` builders now cover the
wire representations.

Two measurements answer different questions.

- For compatibility, repeat the 2,400-case report comparison above using
  a complete receiver reading and the production key list. The values,
  keys and five flags all matched. Across eight processes the new
  projection cost 0.458 us unchanged and 0.673 us on a Cast step with
  zero allocations. Changing both the receiver source and Cast position
  took 1.600 us and 27 requests. This loop now includes creating public
  JSON for a changed receiver. Previously the worker paid that cost
  before the projection timer started.
- For the entire handoff, use matching Windows release builds immediately
  before and after the receiver change. Alternate order across eight
  pairs. After 16 warm-ups measure 2,000 samples including a clone of
  the incoming reading, worker processing, one queue copy, report update
  and any required dial refresh. Retain the original -50 dB command
  snapshot throughout. The fixture has stereo PCM and two channels.
  It alternates -50 and -51 dB in the last case. Public output, signal
  clock, displayed volume and pending volume matched. No socket, XML
  parsing, queue wait or LVGL work falls inside this probe.

| Handoff | Median us before / after | Heap requests before / after | Requested bytes before / after |
| --- | ---: | ---: | ---: |
| Complete poll without change | 3.674 / 0.534 | 80 / 9 | 3,505 / 73 |
| Zone poll without change | 3.338 / 0.292 | 73 / 2 | 3,440 / 8 |
| Zone poll changing volume | 5.335 / 2.616 | 101 / 39 | 4,896 / 1,841 |

The 90 focused host tests and five ESP-EMU cases for receiver,
compression, volume, scenes and room setup passed. The live image
decreased from 3,892,560 to 3,891,760 bytes. Board executable code
decreased from 2,920,720 to 2,919,848 bytes. The padded board image
remained 4,325,376 bytes before signing.

### Readings and setup requests

[Worker observations](../rust/app/equipment/src/sample.rs) now
carry one kind of device data. The TV, Shield, Cast and receiver share
immutable readings through the queue. Home Assistant keeps the ordered
switch evidence and lighting names. A HEOS monitor returns the player's
progress directly. The [recording task](../rust/app/product/src/board/capture.rs)
creates a public event after checking for a new sample and the capture
limit.

The [projection](../rust/app/equipment/src/projection.rs)
distinguishes missing, expired, failed and available devices. The
[handset](../rust/app/controller/src/live/panel/catalog.rs) checks a
typed list of keys. An absent list means the press cannot be checked.
A present, empty list still permits the usual decision about an IR
fallback. A Shield revision of zero is valid. A missing or expired
revision cannot authorize a press. Changing an unselected TV label
leaves controls alone. A new port changes the list, and a different
selected input invalidates the previous route. Losing the pointer
socket can remove keys even when the input stays the same.

The dial borrows the readings. Only a dashboard or diagnostics request
needs [the public object](../rust/app/equipment/src/projection/public.rs).
The [desktop reader](../rust/app/controller/src/recording.rs)
converts saved values at replay time. On the board, the full TV
comparison every 250 ms no longer builds the available button list or
a JSON tree while idle. A Cast position step remains distinct from
a stream, power or routing change.

In a matched Windows release probe, eight alternating pairs of processes
each ran 16 warm-ups then 5,000 iterations per case. The fixture had a
stereo PCM receiver, three TV inputs, Shield, Cast, one assigned switch
and three lighting scenes. The probe simulated client values after
network decoding. It compared the same dashboard bytes, ordered button
lists, change flags, volume label and TV source across 256 combinations
of availability, signal and switch expiry and app changes. All matched.
The first row reconstructs the old connected TV report and button list
from the same fields. The next row compares existing samples. The next
three include the changed worker sample, a queue copy, projection and
the dial's player update. The last row builds and serializes the
`readings` portion of the dashboard, without HTTP or other page data.
The earlier receiver-only probe used a different workload.

| Case | Median us before / after | Heap requests before / after | Requested bytes before / after |
| --- | ---: | ---: | ---: |
| TV poll, same source and sockets | 2.932 / 0.034 | 55 / 0 | 2,774 / 0 |
| All five observations unchanged | 0.987 / 0.114 | 0 / 0 | 0 / 0 |
| Volume changes | 4.695 / 1.241 | 47 / 18 | 1,912 / 408 |
| Cast advances | 3.201 / 0.556 | 22 / 3 | 2,668 / 97 |
| Shield switches app | 5.039 / 0.668 | 62 / 3 | 4,252 / 93 |
| Webmin readings, through JSON bytes | 6.335 / 5.230 | 82 / 84 | 8,810 / 8,866 |

The extra two requests and 56 bytes occur on a dashboard read. No
device speedup can be inferred from Windows microseconds. At this step
the live emulator image fell from 3,889,440 to 3,886,848 bytes and board
executable code from 2,916,080 to 2,914,218. The padded release stayed
at 4,325,376 bytes before signing.

[Setup operations](../rust/app/equipment/src/operation.rs)
carry the address and model, picture group, emitter, discovery target
or Shield request with the corresponding operation. The one-time
code stays in a zeroizing string. The prompt records the configuration,
owner, host and attempt. The controller checks the pending operation,
ticket, owner, scope, generation and deadline before accepting
[a reply](../rust/app/product/src/board/pairing.rs). A reply contains a
single payload. Discovery stays typed through dial selection. Repeated
scene inputs share [one receiver list](../rust/app/equipment/src/reports.rs).
The browser sees the existing field names and order for unassigned
inputs. Account changes still require the controller to consume a
one-use callback. The button editor takes the paired-device flags
directly and adds switch and scene actions while constructing each Home
slot. The room editor selects only the room fields.

## HTTPS, LAN and pairing ownership

[One IDF HTTP client](../rust/clients/transport/src/http/esp.rs) owns each
synchronous request handle. The regular equipment session and the
on-device test browser use the same checked reads and writes. Windows
and IDF share [the response bound](../rust/clients/transport/src/http.rs).
The [test browser](../rust/app/product/src/admin/response.rs) also
checks the inflated body, including the first byte beyond the limit.
The TLS server keeps its callback and certificate material alive until
the SDK joins its task. The loopback browser releases the client before
its header collector.

[The LAN socket](../rust/clients/players/src/sdk.rs) holds one optional
connection. Drop closes its top transport once and releases the WebSocket,
underlying stream and TLS context in that order. The SDK's certificate
callback runs synchronously. Its task-local lookup is scoped to the
connect call, including a failed handshake. An empty expected fingerprint
requires an explicit enrollment. A successful transport still needs
a verified leaf before a fingerprint can become current.

A [pairing reply](../rust/app/profiles/src/pairing.rs) has an
equipment type and a single owner. Cancelling the window, superseding
the job or receiving a late answer drops its zeroizing key. The room
checks the original approval, endpoint and configuration before calling
[private storage](../rust/app/profiles/src/devices.rs). Only the
sealed value enters the device JSON record. The public wheel and pairing
record formats stay the same. The receiver limit follows the host and
model. Resaving the same pair keeps it. Changing either clears it.

The [webOS parser](../rust/libs/player-wire/src/webos.rs) now has
separate registration and live entry points. The [connection owner](../rust/clients/players/src/webos.rs)
accepts a key only during registration, clears the packet scratch before
returning an outcome, and reuses a saved key only on resume. A delayed
registration cannot amend a live session. Power, foreground, input lists
and picture settings borrow their own packet fields. A boolean, an integer
and a numeric string stay distinct through the public report. The tests
cover a reply at the wrong stage, late registration, an oversized key
and out-of-order setting reads.

49 host tests passed in the client and product libraries, including
embedded PEM terminators, wrong device or fingerprint, failed replacement
and receiver changes. ESP-EMU accepted the TV and Shield flows and
rejected late replies after a cancellation, sign-out, competing session
and an edit. A cold boot retained the approved credentials and settings.
The board and live links passed with 2,911,396 and 2,542,136 bytes of
code respectively at this point in the review.

## Display and emulator ownership

The [offscreen LVGL session](../rust/app/panel/src/lvgl/screen.rs) holds
the host lock throughout the session. The widget, frame and callback
state each have a stable address. The session outlives the screen and
the widget drops before its parent. A frame reader owns an immutable
share of the pixels. A flush can reuse the allocation immediately unless
a previous snapshot is still live. In that case only the first write
needs a copy. The [display test](../rust/app/controller/tests/live_display.rs)
holds an old frame through a refresh. It checks both frames without
holding a borrow across a C callback. The [embedding guide](../src/README.md)
includes the standalone Rust example and the separate export check.

The [maintenance display](../rust/app/product/src/device/maintenance/view.rs)
separates file review from login feedback. Refreshing a countdown
needs only login progress. An unchanged tick no longer copies the
whole review. The [password card](../rust/app/product/src/lvgl/admin/password.rs)
and click state live under the display lock, through teardown.

The emulator's [boot description](../rust/app/product/src/device/emulator.rs)
and [packet decoder](../rust/app/product/src/device/emulator/cable.rs)
can be tested on the host. The board adapter reads the bounded virtual
flash window. It releases the temporary login seed after first use.
The [host relay](../desktop/firmware/emulator/network.mjs) can put a USB
write receipt between two fragments of one network packet. The former
decoder discarded the partial packet on a receipt. Receipt handling
now leaves assembly intact. Tests cover success and failure receipts,
fragment sizes, the 1,500 byte limit, malformed input and credit recovery.
These changes apply to ESP-EMU. The physical board uses Wi-Fi and USB
drivers.

Both the regular and loaded contact trials passed on this image, along
with activation, the viewer, editing and compression recovery. The dial
example, detached panel and headless exports ran outside the product
workspace. A separate IDF consumer of the four network clients booted
in ESP-EMU with its network disabled.

## Page choices and desktop reports

The [page editor](../rust/app/policy/src/documents/content.rs) uses the
same catalog for input validation, field descriptions and applying changes
to a private copy. It publishes the result only after every field passed.
[Buttons](../rust/app/dial/src/model/keys.rs) share their name, player
permission and inverse lookup. The set of actions available in each
handset family matched the cutover in all 356 key/family combinations.
Rendering and hit testing use the same ordered
[ring positions](../rust/app/panel/src/pages/ring.rs).
The emulator exercised viewing, editing, handsets, Bluetooth reconnection
in both orders and the queued contacts. The Bluetooth probe checks
the result after the SDK releases the parsed report map.

[Desktop readers](../rust/desktop/src/views/reports.rs) decode each complete
line into the receiver's type and keep the timestamp of its first byte.
A partial line cannot extend the freshness of a sample. An invalid
age revokes playback for the matching session. A late packet from a
previous session leaves the current track alone. Each linked reader
belongs to its view. A Windows repaint and the hit test share one
immutable dashboard. The live and desktop players share the
[playback clock](../rust/app/dial/src/model/media.rs).

A failing [Shield test](../rust/desktop/src/views/shield/tests.rs)
reproduced a late Play/Pause after a malformed report. A tap awaiting
a fresh receiver poll now loses its authority on invalidation, revision
change, or an app or power change even at the same revision. It requires
a fresh, actually presented screen. Checking the tap no longer builds
a second dashboard.

The 47 Windows checks passed. Comparing all 78 captured PPMs with the
Rust cutover found unintended space changes in the Bluetooth and Shield
labels. Restoring them and the standby label gave 78 byte-for-byte
matches. The 19-step local and viewer traces agreed with the cutover
and the viewer trace also agreed with the saved C++ trace. Over those
steps the viewer went from 7,701 allocations (1,348,935 bytes) to 7,536
(1,336,740 bytes). The local path went from 5,269 (967,448 bytes) to
5,107 (955,366 bytes). These are cumulative request sizes on Windows.

## Editing pages during a swipe

The [page draft](../rust/app/controller/src/view/vectors.rs) takes its
own copy of the visible state and shares the current receiver sample.
It never borrows the active touch target, queue or mutable picture.
Validation uses the saved wheel, the submitted revision and the same
[replacement rules](../rust/app/config/src/files.rs) as Apply.
An omitted room property disappears. A replacement cannot set the
private bank selector. The editor checks the revision again before
returning a result or installing an edit.

The [preview renderer](../rust/app/panel/src/presenter/preview.rs)
projects only the viewer. It does no damage calculation and allocates
no second face for each page. A repeated Settings window can reuse the
fitted lines. In the [frame test](../rust/app/controller/tests/frames.rs)
the initial 128-row page and five moves take one font lock in total.
Changing an off-screen label to different text of the same length
requires another fit. The [response](../rust/app/controller/src/view/response.rs)
holds serialized command arrays in title order. Both the trial and live
server accept those bytes. A harness-only decode after the timer checks
the byte order against the regular JSON serializer and normalizes the
build label for the historical checksums.

### Desktop editor cost

Use the final editor step of `puck_trace --local` on the Windows
Release build. Compare eight process starts per version in alternating
order. Take the median of the 11 instrumented samples per process and
then the median of those eight values. No screen pixels change. The
requests and bytes are cumulative Rust allocator traffic for this one
edit. They do not measure peak RAM.

| Version during review | Requests | Requested bytes | Median us | Range of run medians, us |
| --- | ---: | ---: | ---: | ---: |
| Build a JSON tree, before final serialization | 5,009 | 937,617 | 1,267.8 | 1,156.6-1,394.4 |
| Move edited sections, stream the response | 2,724 | 640,127 | 1,029.7 | 960.1-1,172.2 |
| Also skip panel fits and damage for previews | 2,707 | 629,597 | 987.8 | 912.1-1,097.8 |

The last two versions include serialization. All 19 step signatures
matched across all runs, including effect, pixels, reply, invalidation
and band counts. These timings predate the LVGL width change below.

### Loaded editor on the P4 emulator

On a diagnostic live image, run [timing.mjs](../tests/migration/timing.mjs)
with `--load --require-taps`. Add `--events` to record the spans.
Each boot includes 12 previews of 16,384 bytes with four named Home
pages. A second signed-in client makes four dial reads per preview.
Three previews coincide with a 640 ms swipe at 40 ms intervals. Nine
coincide with a tap, including taps begun 103, 151 and 199 ms after
starting the request. The trial also checks a local save, rejection of
a stale edit and logout. Times are guest milliseconds. Each comparison
alternates three fresh boots per image. Percentiles use the nearest
rank over all events. Different comparisons have different controls.

| Editor change | Before, median / p95 | After, median / p95 |
| --- | ---: | ---: |
| Complete request, 36 | 211.69 / 247.41 | 194.55 / 217.11 |
| Editor inside the request, 36 | 37.92 / 61.52 | 27.72 / 51.36 |
| First changed DSI pixels after contact, 27 | 39.94 / 49.29 | 35.76 / 47.19 |
| Release to changed center, 27 | 62.08 / 79.04 | 62.78 / 76.50 |

Every contact landed. The longest display-lock wait increased from
10.31 to 33.45 ms. A trace of the 151 ms case showed the tap decision
finishing about 0.23 ms after the captured release, followed by a dial
read waiting 23.35 ms for the end of the display flush. The controller
could not accept another request during that wait.

### Holding a frame through a refresh

The [presenter](../rust/app/panel/src/presenter.rs) belongs to the
controller. The [widget](../rust/app/panel/src/lvgl/mod.rs) holds an
immutable reference to the fitted local frame. Recording into the
other buffer and publishing it normally returns the previous one to
the presenter for reuse. If the display still holds an older frame, the
presenter allocates fresh staging space. Tests defer the first physical
refresh through three more changes, project each change for Webmin and
compare the old and new panels with a full redraw at 50, 96, 128 and
466 rows per buffer.

A [dial read](../rust/app/product/src/board/reports.rs) no longer needs
the display lock for a regular picture or to scroll a list with unchanged
labels. A new list can require fitting extra rows. The HTTP task receives
only the public fitted commands. The widget retains the original line
storage through LVGL's drawing callbacks.

| Same editor workload with a separate display frame | Before | After |
| --- | ---: | ---: |
| Longest dial call on controller, 144 reads | 33.445 ms | 0.102 ms |
| Longest display-lock wait in 27 tap windows | 33.406 ms | 0.002 ms |
| Longest wait in nine swipe windows | 8.88 ms | 8.91 ms |
| Preview median / p95 | 194.85 / 221.75 ms | 194.86 / 216.70 ms |
| First cue median / p95 | 39.79 / 47.26 ms | 40.44 / 47.55 ms |
| Release to center median / p95 / worst | 63.06 / 74.13 / 76.54 ms | 61.44 / 71.82 / 84.55 ms |

All swipes showed 16 changes and reached the same final position.
The longest gap was about 67 ms on five of nine swipes after this
change and one of nine beforehand. Some long gaps occurred without a
long measured lock wait. The improvement is in controller availability.
The results do not show a consistent improvement in physical feedback.

### Fitting one line

[The LVGL adapter](../rust/bridge/graphics.c) uses `LV_TEXT_FLAG_EXPAND`
when measuring the width of a string. Rust has already chosen the line
and handles truncation. LVGL can skip the word-wrapping pass and keep
its own kerning, fallback and glyph widths. An isolated Windows comparison
of both flags gave identical widths on 28,160 combinations of 11 sizes,
five spacings (-1 to 3) and 512 labels including empty, long, non-ASCII,
unsupported, multi-line and control text. Three passes per flag took
a median 31 ms and 15 ms respectively.

Changing only that flag in the instrumented image reduced median editor
work from 28.16 to 27.64 ms. All nine swipes had 16 changes per build,
with worst gaps of 50.23 and 50.26 ms. The full request median was
194.90 and 196.41 ms. P95 rose from 221.85 to 352.98 ms. Receiving and
decoding the incoming body took up to 152.10 and 174.19 ms respectively.
That interval ends before the preview starts. All 36 connections were
reused per build. A desktop source search was also using a CPU core
during part of the experiment. Treat the long tails as observations.
The emulation cannot measure Wi-Fi throughput or display scanout.

## Selection, playback and storage

- [List windows](../rust/app/dial/src/model/lists.rs) keep row indices
  and counts as `usize`. A selection and a keyboard cursor can each be
  absent. Signed displacement and the fractional scroll offset still
  use the existing gesture units. The first arrow key can reveal the first
  visible row without accidentally choosing it. A selection above the
  screen or beyond a shortened list cannot activate a row. Tests cover
  the fifth partly visible row and both Enter usages.
- [Playback](../rust/app/dial/src/model/media.rs) has an optional
  progress value. Zero percent is a real reading. A live stream can be
  playing with no percent, duration label or progress arc. The clock
  carries both elapsed seconds rounded down and remaining seconds rounded
  up. The monitor compares the number and seconds on screen without
  cloning a string per poll. Missing signal strength and an observed
  zero-bar signal are also distinct.
- The [offline planner](../rust/tools/src/bin/puck_plan/main.rs)
  parses arguments and reads the chosen configuration.
  [Rehearsal](../rust/tools/src/bin/puck_plan/rehearsal.rs) owns
  equipment, switch faults, optional interruption and output. The
  comparison of 239 invocations with the Rust cutover matched all
  354,087 output bytes, including the exit codes for 188 successes,
  44 failed rehearsals and seven usage errors. The desktop receiver
  keeps its current operation separately from its status text.
- [Remote storage](../rust/app/storage/src/records.rs) accepts only
  `Bank::First` or `Bank::Second` for writing. A read of the unbanked
  factory image has no bank. The [wheel](../rust/app/storage/src/wheel.rs)
  carries the bank number and digest together or neither. The private
  selector, restore byte and handset generation bits retain their
  original numeric assignments. [Activation tests](../rust/app/storage/tests/activation.rs)
  cut writes, refuse a factory image that overlaps the install target,
  revoke old handles, resume an interrupted reset, and reject malformed
  reset targets without displacing the selected bank.

### USB ownership

[The two links](../rust/app/product/src/device/usb/link.rs) share a port
reservation. Only the upload tool can travel between maintenance jobs.
The drive owns a non-null storage handle and stays on the mounting task.
The adapter keeps the lower-case eFuse serial valid for the boot because
TinyUSB's descriptors borrow the string. The [header generator](../rust/bridge/generate.py)
emits distinct USB and LVGL event values from the Rust declarations.

Driver shutdown precedes storage deletion, mass-storage driver release
and wear-levelling unmount. If TinyUSB refuses deletion while writes
are outstanding, the puck leaves the lower layers alone and refuses
to reopen FAT until restart. A failed tool shutdown disables USB for
the boot but does not block ordinary settings storage. A
[host double](../rust/app/product/src/device/usb/link/tests.rs)
forces errors at each transition and checks the cleanup order, blocking
of a second owner, serial bytes and the host-to-app handoff. Physical
ejection and the behavior of a particular PC still need a board trial.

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
  filtering. [Picker actions](../rust/libs/ir-picker/src/picker.rs) distinguish
  a brand from a category during replay, and CXX checks the category type.
  The [filter survey](../rust/libs/ir-picker/src/bin/ir_picker_tests.rs) still
  finds 434 brand/type lists with multiple decoded sets, 404 narrowed by
  one button and 180 further narrowed by a pair. C++ keeps the matcher with its index and converts vendor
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

### Choosing the screen and owning SDK resources

The board returns a [display](../rust/app/product/src/platform/controls.rs)
from its one startup call. A lock guard stays on the task that took it.
[Mounting the dial](../rust/app/product/src/lvgl/mod.rs), the password
card, the maintenance overlay and the refresh timer takes that display
and guard. Incoming events cannot signal the dial until its semaphore
has been initialized. The worker timing report receives names and stack
space from the [task adapter](../rust/app/product/src/platform/task.rs).
Only the adapter stores task handles, for workers that run until reboot.

On Windows, a [screen](../rust/app/panel/src/lvgl/screen.rs) creates its
own widgets. The same interface works with the PSRAM framebuffer.
The [two-screen test](../rust/app/controller/tests/frames.rs) selects
screen B, draws on A, drops A before the widget and checks the pixels of
B. The delete callback clears the object's handle. An invalidation after
display teardown is harmless. The [LVGL example](../rust/app/panel/examples/press_release.rs)
uses the public interface without a raw screen pointer.

The [NVS handle](../rust/app/product/src/platform/store.rs) checks integer
widths and uses the actual destination length for the second blob or
string read. Drop closes the handle on every exit. A [signed upload](../rust/app/product/src/device/update/esp.rs)
owns one operation and its destination together. Finishing consumes the
operation even on error. Only the verified destination can be selected.
The [USB test double](../rust/app/product/src/device/usb/link/tests.rs)
checks failed handoffs and the release order down to wear levelling.

A [LAN connection](../rust/clients/players/src/sdk.rs) passes its own stream,
optional WebSocket and TLS context to the handshake. The wrapper is
destroyed first and the PEM storage last. [Webmin](../rust/app/product/src/admin/sdk.rs)
retains dynamic response headers through send. It reclaims the callback
and key material only after the server task stops. The [loopback browser](../rust/app/product/src/trial/sdk.rs)
borrows header strings and chunks for one synchronous callback at a time.

Clippy warns on undocumented unsafe blocks in the application, panel,
runtime, Win32 window, probes and allocation counter. For a new adapter,
identify the owner, what may move, the buffer length, the thread and
which call ends the borrow. Run the feature that compiles the adapter.
The host omits device-only callbacks. The board omits the loopback peer.
A clean lint result alone cannot demonstrate that a native caller meets
the stated contract.

### Pairing and receiver report costs

The [dial search](../rust/app/equipment/src/discovery.rs) owns
the results, settings generation and setup window together. The dial
returns a ticket. Looking it up consumes the choice, including on a
generation, window or device mismatch. A second occurrence of the same
ticket cannot create a second choice. Four tests cover reuse, expiry,
wrong-device selection and collisions. The [input report](../rust/app/equipment/src/reports.rs)
inserts each item by source as it arrives. Duplicate names keep the last
entry, scenes can share it, and the browser still receives unassigned
inputs in name order.

In two successive P4 links during this change, the release's executable
sections fell from 2,929,758 to 2,917,948 bytes. Inspection of the first
ELF showed a specialized stable sort for pairs of source and input
references and B-tree balancing for the ticket map. Both disappeared in
the second ELF. The same batch included SDK edits, so the whole 11,810
bytes cannot be attributed to the two containers alone. The unsigned
release crossed a 64 KiB alignment boundary from 4,390,912 to 4,325,376
bytes. The live image changed from 3,901,488 to 3,889,744 bytes. For the
final build and original C++ comparison see [benchmarks](benchmarks.md).

## Verification during the review

- The previous and revised switch CLIs agreed on 46 invocations of the
  public [switch fixtures](../tests/config/switch_preview.py), including
  extra JSON exports and 26 rejected commands. Compare status, output and
  diagnostics using the same example and input files.
- The page and settings batch passed 162 tests. The [catalog test](../rust/app/policy/src/documents/controls/catalog.rs) changes each control in isolation. An empty Home override inherits the ordinary Home bindings while an explicit `none` stays hidden after [export](../rust/app/config/tests/wheel/controls.rs).
- The following 159-test handset and configuration batch included the 64 KiB document boundary, 128 buttons, invalid polygons, all visibility tags, actual handset drawings, installation and activation. Source profiles may have IP commands. Installed profiles must already contain resolved assignments.
- The keyboard and display batch passed 170 tests with graphics enabled. The key table covers exactly usages 4 through 101. A test checks every possible usage byte against all four modifier choices. The graphical test compares partial and full redraws.
- The touch and key changes passed 152 tests across the policy, panel and product crates, then three new checks and the rest of the 86 policy unit tests. These cover movement outside the glass, a dial turn while holding a list item, and all 4,096 player permission masks. The live path now sets one mask instead of visiting all 77 actions per update.
- All 63 selected settings, contact and dial tests passed after changing shortcut storage. [Counting tests](../rust/app/room/src/shortcuts/tests.rs) verify zero menu requests on installation, an idle tick or an ordinary key, one on first open, reuse on reopen, and fresh loading after reconfiguration.
- The live dial split passed 162 tests including stale releases, route changes, competing controls and frame comparisons. All 19 steps in the [display sequence](../tests/migration/trace.py) agreed with the cutover on results, band counts and invalidated and submitted pixels in both local and Webmin modes. Full results also matched the [C++ reference](../tests/migration/pre-frame.json). The instrumented host requested 69 fewer allocations and 10,101 fewer bytes in each mode. These are totals across the sequence, distinct from peak live memory.
- The control batch passed 141 tests, including stale volume replies and outlet reassignment. An additional comparison against the cutover policy agreed on 300,000 generated direct-control updates, covering decisions, deadlines, outstanding requests and permitted outlets. It included clock values near both 32-bit and 64-bit rollover. The benchmark still measures 4,000 level round trips with setup outside the timer.
- The scene batch passed 164 tests. Delayed signals were discarded across an input change without modifying the worker sample. Repeated inputs retained their original stability time while newer read timestamps displaced older ones. The preceding live image passed volume, compression, assistant, handset and panel runs in ESP-EMU.
- The reservation batch passed 164 tests. The [queue test](../rust/app/equipment/tests/equipment.rs) tries both matching and mismatched cancellation for each of four job types and changes each of six source counters in isolation. Both board variants passed Clippy, live and release images linked, and the firmware symbol checks passed.
- The combined device run after the queue and pairing changes passed with four clients, two viewers, local scrolling during a held read, three TV reconnects, a missing receiver reply and a single Disc IR selection. Six separate ESP-EMU runs covered discovery, access, browser ownership, scenes, Shield and room setup.
- The routing batch passed 161 tests. The [route matrix](../rust/app/controller/tests/routes.rs) now has independent expectations for 18,432 combinations of presets, aliases, ports and equipment flags. It no longer uses either implementation to predict the other's answer.
- The page cleanup removed the 896-line accessor module. The page tree
  including its root went from 3,512 to 2,080 lines at this step. Glyphs
  use Rust Unicode escapes. The three number labels use the existing itoa
  dependency directly. The [touch test](../rust/app/panel/tests/touch.rs)
  tries every restore section and fractional scroll position with 57-pixel
  rows. No pixel in the opening row may confirm a reset. The [wheel test](../rust/app/config/tests/wheel/layout.rs)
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
