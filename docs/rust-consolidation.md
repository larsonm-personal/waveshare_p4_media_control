# Second Rust pass

> Historical checkpoint. For current source paths, diagrams and verification,
> see [the application port](rust-cutover.md). Paths shown as code refer to this checkpoint.

## Starting point

Use revision `b48cb1a1bb3c5810f7c5873f44a130ece3eb08c9`. Its 1,281 public files
match the [first migration](rust-results.md#final-checks). Preserve the
[before and after measurements](benchmarks.md#matched-migration-comparison)
and [build fingerprints](benchmarks/qualification.json). See [the five work items](done.md#second-rust-pass), the
[interface review](rust-ownership.md#size-of-the-interface) and the
[measurements for this pass](benchmarks.md#second-rust-pass).

At the start, Tokei 14.0.0 counted 44,431 C++ code lines, of which
17,119 were tests and fixtures, 158 examples and 17,061 in the
118 .cpp files selected by the board link. The other 10,093 were
desktop, virtual-only, demo, tool and other library code. Headers,
C, generated build output and two .cpp.in templates are separate.
Rust had 16,689 code lines. Of those, 13,517 were implementation,
including 3,379 in the FFI crate. The rest were tests, build scripts
and examples. Count inline test modules separately for this comparison.

| Review | Release C++ code lines in the starting files |
| --- | ---: |
| Scene control | 1,053 |
| Dial decisions | 1,794 |
| Public settings | 1,717 |
| Room and Webmin | 1,316 |
| Handsets | 1,607 |

These 40 files share responsibilities with native device libraries.
The counts describe what to inspect. Keep a native adapter when it
protects a necessary lifetime or calls an established library. Aim to
remove repeated decisions and reduce conversion work. Use changes in
behavior, ownership and integration cost to judge the result.

## Acceptance checks

* Keep one implementation of each rule. The native boundary checks
  lengths, ownership, authorization and the final hardware operation.
  Keep the four independent crates buildable without the product.
* Extend generated operations where needed. Measure record layouts,
  fields, imports, exports, authored code and adapters separately.
  Keep public commands and templates stable. Account for new buffer
  capacity, copied data and stack requirements on the P4.
* Run the [native and firmware checks](rust-migration.md#native-qualification-sequence)
  with isolated synthetic peers and temporary flash. User settings,
  credentials and physical equipment are outside the test inputs.
* Use the [same fixed workloads](benchmarks.md), measure ordinary
  and instrumented firmware separately and keep the raw reference.
  Report regressions, rejected variants and any untested hardware.
  Compare local touch, changing frames and independent viewers.
  Require the final release event, not just a changed pixel.
* Keep RUST-20 and the physical performance work separate. ESP-EMU
  cannot measure optical latency, radio behavior or power usage.

## Scene lifecycle

RUST-30 moved selection, budget ownership and replacement, link checks,
receipt and readback eligibility, failure, retry and withdrawal into
[Lifecycle](../rust/app/policy/src/scene/lifecycle.rs). The same owner
drives the native planner and the live room. A document session returns
hypothetical decisions only. The device event gate still refuses them.

* A selection names an installed revision and a one-based row. The host
  pins the strings and resolved tasks until a replacement is accepted.
  The session retains small values only. Zero names an anonymous invocation
  in the sequencer comparison. Each accepted selection increments the run.
  Another tap on a pending row leaves attempts, deadline and receipt alone.
* The request carries the start and stability stamps, link facts, optional
  outstanding work and typed audio choices. A single result gives the
  current phase, attempt, codec branch, reason, next wake, deadline and
  at most one new write ticket. Only a nonzero matching run and ticket can
  accept a delivery. The old transport can finish after cancellation.
  Replacing it needs fresh evidence, including after a queued job drains.
  No reply can take the place of a new observation.
* A frozen switch still spends its timed read attempts. The first
  implementation treated it as a busy transport, which prevented optional
  switch retirement. The unchanged CLI and log expectations caught this.
  A pre-write match is now excluded while a mismatch retains its read budget.
* Confirmation sets the finish time. Later power or input changes remove
  the selection. A protected outlet waking after shutdown leaves a blocked
  result with manual retry. Neither case can dispatch anything. Device
  adapters retain observation sampling, equipment-specific formatting,
  receipt logging and actual queue admission.

The matched run passed 79 native, 7 core-only and 25 plan-only checks,
12,989 seeded comparisons, Rust workspace tests and strict Clippy, RV32
build and contract checks. The session took 5,656 bytes on the native
host. The P4 live image was 4,378,544 bytes including 2,621,056 bytes of
executable code. The job grew from 184 to 192 bytes with the receipt ID.
The [independent peer check](../tests/standalone/check_scenes.mjs)
recorded one cancellation, one outlet write, two receiver writes,
13 outlet reads and 23 receiver reads through a manual input change.
Read counts are observations of this run, not timing assertions. Room
and scene checks exercised restart, a stalled HA write, LG navigation,
local scroll, browser takeover and a repeated selection without a PC
equipment service. No production device or flash was used.

## Dial input and feedback

RUST-31 put the input queue, release choice, keyboard cursor, gesture
syntax, player mask, pairing stages, eligibility and audio picker in
[the dial policy](../rust/app/policy/src/dial.rs). Webmin and host
replay now use the same parser. The generated player table supplies
the key, usage, command and permission bit to both sides. Native callers
keep the screen, LVGL contact cue, discovered device strings, equipment
samples, worker admission and last-send checks. Direct control returns
typed satisfaction and a single timed notice. Lighting can cover a
receiver notice without restarting its lifetime.

A deferred volume intent belongs to the receiver generation, page and
ceiling at the first detent. Reversal can erase it. Coalescing cannot
move the 1,200 ms deadline. A competing selection, changed context or
lost readback clears it. A handset key cannot turn into an anonymous
wheel command. The controller may wake for a receipt or expiry even
with no new input. Replacing a discovered device invalidates the old
press even with the same visible row. Failing a save leaves the old
binding usable. A document session can ask about availability but
cannot enter the device queue.

The new fixed-record calls validate input and output before mutation.
A P4 boot trial caught a reply at address 4 modulo 8. Receive aligned
records on the stack before caching the result. The
boundary test (`tests/migration/session.cpp`) exercises every parent
offset, an unaligned reply, overlap, wrong mode and a deferred turn.
The controller passed 79 Windows tests, focused boundary rechecks,
Rust workspace tests, strict Clippy, RV32 compile, generation checks and
independent level, compression, panel, viewer and room firmware trials.
A cold restart preserved settings without repeating an equipment write.
The ordinary live image was 4,381,856 bytes with 2,625,218 bytes of code.

| Ordinary ESP-EMU workload | Starting revision | After RUST-31 |
| --- | ---: | ---: |
| 20 ms tap, median first pixels / release to destination (ms) | 43.16 / 61.13 | 42.34 / 59.63 |
| 96 ms tap, same measures (ms) | 40.82 / 61.19 | 41.61 / 61.69 |
| Completed taps | 18/18 | 18/18 |
| Panel changes in three seconds, 0 / 1 / 2 readers | 167 / 150 / 143 | 167 / 151 / 144 |
| First reader changes with one / two readers | 35 / 34 | 36 / 36 |
| Panel p95 gap with two readers (ms) | 33.48 | 33.48 |
| Idle touch reads in 900 ms | 0 | 0 |

In a separate timing build a captured 20 ms release reached the
controller after a median 90 us, finished its decision at 734 us
and completed its last flush at 29.84 ms. Idle had three housekeeping
ticks in 905 ms, zero display decisions and zero touch reads. A
conditional browser request for the same frame returned zero body
bytes. One changed / unchanged pair took 15.50 / 10.09 ms of guest
time. The normal 80 ms reader saw p95 request times of 25.57 ms alone
and 51.07 ms with a second 240 ms reader. The slower reader had a
449 ms worst visible gap. These short virtual runs show similar
motion and tap performance. Individual network tails vary substantially.
Repeated maximum previews, simultaneous input, a local save, stale
apply and logout also passed with a second observer.

## Public settings

RUST-32 joins the public [page compiler](../rust/app/policy/src/documents/controls.rs)
and [geometry edits](../rust/app/policy/src/documents/geometry/input.rs).
The CLI, simulator, USB importer, firmware and Webmin now use the same
resolved controls. A public page projection used to build synthetic JSON
for individual checks and then check the shapes again in a separate call.

* The generated catalog identifies action locations, defaults and allowed
  keys. A single synchronous request borrows scene IDs, role facts, defaults,
  layout and the original public pages. The reply carries six 32-bit words
  per edit, then 280 signed words (1,120 bytes) of checked shape data.
  All key slots are compared with the imported bindings. Overlap checks
  include inherited and overridden Home rings. Menus retain their own IDs
  even if the public rows are reordered. No callback into a C++ resolver
  or second geometry reader remains.
* Switch roles, guarded outlets, lighting IDs, linked targets and ordered
  scenes are checked with the actual assignment. Native adapters still own
  catalog identity, property aliases, formatted text, SVG and raw pulses.
  A private desktop capture of 7,168 durations can exceed the entire
  public byte budget. Its binding is checked using a placeholder and the
  native IR library checks the original pulses. Public export drops the
  recording. USB refuses it.
* The wheel editor (`modules/wheel_files/wheel_files.cpp`) produces an
  immutable typed projection alongside the public bytes. Separate draft
  and installed references prevent a rejected change from leaking into
  the dial. A committed display preference can reuse the checked topology.
  A full replacement checks the approval, pack, flash readback and recovered
  selection first. Activation adopts the projection from the selected
  bytes. Local setup slots and bank selectors stay native. The storage
  parser checks duplicate keys, including escaped names, before a JSON
  object could discard them.
* Boot and restore lend that projection and its public source to the dial.
  The input path no longer copies the complete wheel into a reload event
  or recompiles it under the display lock. A preview projects only its
  own validated draft. Editing and rendering the public files still
  involve JSON serialization outside this path. The record limit stays
  16,384 bytes and the public file limit stays 8,192 bytes. The selector
  has its existing separate 128-byte storage allowance.
* Keep the installed screen and sleep timers during a reload. The
  wheel store (`hardware/main/storage/wheel_store.cpp`) supplies a
  separate NVS preference only for a factory wheel. The desktop display
  reader intentionally suppresses timers. Calling it on the board had
  reset the active timers even though flash and the exported file still
  held the right values. The [editor test](../tests/standalone/check_editor.mjs)
  now checks 120 seconds and 480 minutes in the file and `2 min` and `8 h`
  on the dial after restart. It reproduced the lost label on the older
  image. The [signed recovery test](../desktop/firmware/tests/updates/check_release.mjs)
  independently checks each visible change, both after recovery and the
  original pixels after restoring defaults.

The 79 native checks, focused activation and CLI reruns, Rust tests,
strict Clippy, RV32 build and generated contract checks passed. The P4
editor, room, USB, activation and export checks covered a stale edit,
a lost export followed by a newer USB edit, unavailable storage, a power
cut, missing and damaged banks and a valid but mismatched pack. The
ordinary live build after the layout change was 4,375,280 bytes with
2,621,678 bytes of code, before the final private record parser check.

With maximum previews and a second observer on the timing build, the
recorded editor spans ranged from 62.22 to 95.26 ms. Three 20 ms taps
during scrolling workloads had a 91 us release-to-decision-start time,
0.753 to 0.757 ms to decision completion and 30.50 to 31.05 ms to last
flush. The three taps deliberately phased against the preview reached
the decision in at most 1.05 ms and the last flush in at most 31.47 ms.
There were zero missed samples. Local save, stale apply and logout passed.

## Room publication and scheduling

RUST-33 gives the same Rust session ownership of
[changes and effects](../rust/app/policy/src/room.rs) and
[the next wake](../rust/app/policy/src/room/schedule.rs).
The adapter lends observations with the start time of the actual read.
Each outlet has its own time and generation. Neither reusing the latest
report nor advancing a clock renews it. Wakeups use absolute deadlines,
a 250 ms idle cap and a 1 ms retry when work is already due.

* A local edge and a browser submission are checked under one display
  acquisition. The room distinguishes grants, control versions, visible
  pictures and public serials. A clock repaint preserves a held target.
  Replacing the owner cancels its pending grants. The public frame,
  receipt and one-shot worker effects are separate. Browsers share the
  prepared command image, and an unchanged conditional read has no body.
* Rust reads the dial, level, direct and scene deadlines in place.
  Native code still owns the HTTPS sessions, credentials, actual leases,
  storage, timers, display lock, worker queues and final permission check.
  The generated room adapter checks the fixed-size inputs and outputs.
  A 64-bit scene receipt still fits the 192-byte native job. Completions
  use 336 bytes and each worker 712. Native session use was 5,848 bytes.
* A scene check twice rejected the first selection. The P4 could place
  a cached C++ reply four bytes off Rust's eight-byte alignment. A probe
  confirmed that address and a successful aligned exchange on the same
  request. The planner now receives on the stack before caching. The
  revised run sent one outlet write and two receiver writes, recorded
  one cancellation and did not start a scene on restart. A separate
  host TCP assertion in ESP-EMU did not recur in three ownership reruns.

All 79 native tests, Rust tests, strict Clippy, RV32 and generated
contract checks passed. The ordinary P4 live image measured 4,383,776
bytes and 2,629,552 bytes of executable code. The independent firmware
tests covered activation, reconnect, delayed approvals, loss of a level
or compression reply, a stale grant, six simultaneous sessions, eviction
on a seventh login, resume after a slow reader and a changed input
owner. The [extended access test](../tests/standalone/check_access.mjs)
with `--expiry` kept production timeouts and made no browser polls during
the five-minute setup and fifteen-minute login waits. Both expired.

In a timing build, the combined workload held an HA read for 799.50 ms.
LG Up arrived after 10.01 ms, the input receipt after 15.50 ms, and
the local swipe consumed all eleven samples. The run counted four LG
keys, four sockets, one Shield key, 23 receiver reads and 18 HA reads
including three LG reconnects and a reopened viewer. Minimum internal
heap was 223,972 bytes. The lowest reported stack margin was 13,772
bytes on Shield. Warm dispatch-to-worker medians over eight requests
per group were 105 us for Denon, 83.5 us for HA, 140 us for LG Up,
139 us for LG Settings and 153 us for Shield. The separate forced
Denon loss had a 6.91 ms wait.

The ordinary run completed 18/18 taps. Median first pixels / release
to changed center were 40.74 / 62.94 ms for a 20 ms tap and
40.94 / 56.44 ms for a 96 ms tap. Panel changes with zero, one and two
readers were 166 / 152 / 142. The two-reader panel p95 gap was 33.51 ms.
The 80 ms and 240 ms readers saw 34 and 11 changes with p95 gaps of
92.25 and 547.53 ms. Their polling and delivery times are independent of scanout. During
repeated maximum previews, three ordinary short touches reached decision
completion in 0.785 to 0.820 ms after capture of release. The three
deliberately phased against a preview took at most 1.504 ms to decision
completion and 53.52 ms to last flush. All are guest times.

## Handset installation and dispatch

RUST-34 separates editable sources from the installed layout. A source
may name an IP protocol, a catalog reference and visibility tags. The
original reader (`modules/image_remote/profile.cpp`) checked every
key before any override or filter. RUST-36 moved those checks to the
[Rust reader](../rust/app/policy/src/documents/profile/author.rs).
An independent winding-number test checks the resulting map without
shipping a second implementation. USB and the desktop
packer remove source-only fields, apply the choices and adjust the SVG
and the polygons together. Private transmitter assignments stay with
the native owner.

* The [resolved map reader](../rust/app/policy/src/documents/profile/packed.rs)
  checks the public map from a decompressed bank. It reuses the binding
  rules for room overrides and the independent [polygon library](../rust/libs/touch-regions/).
  Image bounds, key IDs, exact actions, points and extents are checked
  before the owner installs anything. Duplicate escaped fields, extra
  source tags, invalid text, a bad last key or intersecting polygons
  discard the candidate. The full pack, decompression, role, drawing
  digest and bank checks still belong to storage.
* One indexed map per installed role feeds the puck, a Webmin tap on
  the original SVG coordinates and a shortcut by stable button ID.
  [The catalog](../rust/app/policy/src/bindings/catalog.rs) selects the
  action and delivery from API availability, guarded functions, the
  approved transport, player aliases, busy state and assignment presence.
  Private transmitter commands, destinations and sockets stay native.
  The native receiver library still checks device-specific input,
  compression and menu facts. A failed API send never creates a second
  IR send.
* [Viewer state](../rust/app/controller/src/live/panel/viewer.rs) checks the role,
  configuration and displayed asset again when consuming a release.
  One call consumes a press and selects its delivery, using the original
  key slot and the current capability bits. Previously C++ made a second
  request after consuming the release. Even a denied release is spent.
  An old asset cannot consume a newer press. A discarded release explicitly
  disables delivery because a zero transport number would mean API.
  The host keeps the picture alive through the last draw and releases
  the old raster on close. Webmin uses the same labels and polygons and
  verifies the active ticket when reading the SVG. A different filter may change
  the drawing without changing its public revision. Existing positions
  without the matching private digest open at the default position.
  This does not change the public wheel format or expose that digest.
* The first catalog used two bytes per key and needed 6,912 bytes for
  the Windows state. Keeping one verb byte plus two bit sets for each
  group of 32 keys brought this to 6,520. The final state and reserve
  are in [the interface inventory](rust-ownership.md#size-of-the-interface).
  One player mask and an IR-only flag replace repeated lookups.
  No native pointer survives an exchange.

The differential tests (`tests/migration/regions.h`) exercised six
stock pairs, 97 layouts, 74,038 hits and 9,036 projected outlines, plus
twelve invalid geometry cases. The installed reader also checks the
typed button, text, action and polygon against each filtered source.
Native tests separately cover same-ID replacement, delayed frames,
lost capture, hidden or disabled keys and invalid map buffers. The
[firmware replacement test](../tests/standalone/check_remotes.mjs)
changes a filter at the same public revision, rejects a stale tap and
saved view, then verifies a new position across restart.

The artwork comparison originally captured some DSI frames before
the simulated scan completed. A second read 70 ms later found 53 of
156 receiver captures still changing. After settling, all 78 matched
between the two render paths. The [test](../tests/migration/artwork.mjs)
now checks the final flush after actual movement and allows scanout
before comparing exact pixels. Those waits are outside the reported
event times. The timing assertions and exact image comparison remain.

## Work shared by the five changes

* A bounded [browser parser](../rust/app/policy/src/dial/browser.rs)
  consumes the authenticated input bytes directly. It accepts at most
  1,024 bytes and rejects unknown, duplicate or mixed fields, invalid
  coordinates, a stale version and an obsolete map before dispatch.
  The Webmin response format stays the same.
* Menu definitions (`rust/bindings/menus.py`) supply displayed order,
  dynamic rows and semantic tap actions. Tests reorder the review
  buttons, compare both outputs and check that the build fingerprint
  changes. The pairing task receives a typed choice and a result ID.
  Rust resolves an equipment slot and its Home, favorite or scene
  binding in one operation. A missing action cannot fall through to a
  neighboring key. The separate lookup operation has been removed.
* [Worker selection](../rust/app/policy/src/room/dispatch.rs) binds each
  order to a lane, deadline, grant, required evidence, source generation
  and current ticket. Native code still acquires the queue slot and
  checks permission at send time. An accepted write keeps its original
  identity across a browser change. The generated C++ order carries the
  typed argument to the worker and exposes only the public history
  fields. Numeric receipt tags replace repeated status string handling.
  A pending order retains the specific source proof it needs, replacing
  copies of all device reports. On RV32 a job returned to the starting
  184 bytes after reaching 192. Compared with the start, a response went from 144 to
  128, a completion from 328 to 312 and each worker from 696 to 680.
* Unchanged successful TV and Shield polls update their timestamps
  without copying a full reading or waking the controller. A first
  reading, a change, an error, a stale device and a solicited response
  still reach the owner. A [freshness pass](../rust/app/policy/src/room/freshness.rs)
  checks the clock set and ordered outlet facts together. An invalid
  final entry leaves the previous deadlines intact. A source change
  invalidates a pending preflight even if the old source later returns.
  A clock update alone preserves the button under the finger.
* The scene summary, public dial and worker orders stay typed. The
  public JSON is built lazily for the first reader after a change.
  A contact cue is independent of the shared image. The native replay
  reconstructs the prior trace format only in its host fixture.
* Wi-Fi display data arrives at setup, reload, listener startup, a
  station change or a change in signal bars. The next room pass uses
  that typed record. An unrelated action does no JSON lookups for it.
  A preview inherits the exact displayed network state. A change in
  signal level cannot count as a new equipment observation.
* The [direct controller](../rust/app/policy/src/direct/turn.rs) consumes
  lighting feedback and an active completion before a new selection
  and retry. It emits at most one new order. An idle controller skips
  the exchange. The native receiver adapter computes comparisons from
  the actual Denon library before entering Rust. This removes the last
  reverse call, the five related wire records and the temporary receiver
  pointer. Reentry protection remains tested without a runtime callback.
* The history reader (`hardware/main/room/reports.cpp`) takes an ordered
  snapshot of up to 96 immutable records while it owns the room. It
  formats the response after releasing ownership. In a matched scene
  test the snapshot held the lock for 4 us in two trials, down from
  526 us when the entire response was formatted inside. One extra poll
  arrived in one trial. A matching 25-event run kept the same public
  contents apart from clocks. The interval measures only time holding
  the lock.

### Serving a picture during a scroll

The room (`hardware/main/room/reports.cpp`) now takes the dial or
dashboard header and a handle to the corresponding picture under the
same lock. It releases ownership before retiring the previous JSON tree,
building commands or copying them to a GET response. A second reader
of that picture uses the same commands. A conditional hit still returns
304 before capture. A response to a change made by POST can still build
a dashboard synchronously.

The presenter (`src/ui/presenter.cpp`) copies only primitives,
fitted lines, image metadata and highlighted points for the first
reader. It retains no native drawing, raster cache or Rust borrow.
After encoding, that snapshot is released. A slow reader can keep an
older revision alive but cannot see or block publication of a new one.
This trades some transient memory for less time holding the room lock.

A list has more rows in the viewer than on the puck. The viewer
projects all rows into the existing spare buffer. Rust validates label
order, lengths and offsets. Native fitting can reuse the previous
strings when the bytes and every label's length, width, font, spacing
and alignment match. Moving a row can hide a separator. Match the
sequence of labels independently of those separators and keep the new
positions. Any relative anchor or changed label requires LVGL for the
fit. The comparison (`tests/migration/pictures.cpp`) checks the first
and last positions of a 128-row list, an off-screen same-length edit,
an abandoned request and a retained picture across an asset replacement.

The table isolates this change within RUST-34. It compares the same
timing build before capture, after moving command work and destruction
outside the lock, then after reusing fitted labels. Four cycles opened
Settings, scrolled and opened Home through `/api/dial`, then opened
Settings and Home through `/api/state`. Each first read was followed
by an ordinary dial read and one with the matching ETag.

| Median guest us | Before | Capture | With label reuse |
| --- | ---: | ---: | ---: |
| Room lock, 12 changed dial reads | 2,209.5 | 638.5 | 215 |
| Room lock, four changed scroll reads | 2,107.5 | 643.5 | 226.5 |
| Room lock, eight changed dashboard reads | 2,686 | 729 | 511 |
| Room lock, 12 repeated dial reads after dial GET | 504.5 | 164 | 161 |
| Room lock, 12 conditional dial hits after dial GET | 8 | 8 | 8 |
| Full request, 12 changed dial reads | 15,500 | 15,499 | 15,500 |

All 20 matched command streams and dial responses agreed across builds
after replacing serial, version and paint identifiers. An immediate
second dial response for the same picture matched byte for byte.
Each new revision produced commands once. Conditional replies had no
body. The minimum internal heap in this test went from 223,424 to
223,392 bytes. These readings do not establish a peak for every page.

In a separate loaded run, the longest of the observed dial holds in
each of three scrolls was 2.16, 14.36 and 12.04 ms before these changes.
With capture alone it was 0.80, 10.38 and 10.40 ms. With both changes
it was 0.27, 0.39 and 0.40 ms. These short runs show less contention.
The full request includes network scheduling and delivery. It did
not show a comparable median reduction.

## How much moved

Use Tokei 14.0.0, `tokei -f -o json .`, on the two source trees.
Count code, excluding blank lines and comments. Separate tests, fixtures,
examples and Rust build scripts. Split out inline Rust test modules and
check that their totals reconcile with the whole files. Header categories,
generated outputs, third-party code, C and scripts are separate.

| Code lines | At b48cb1a1 | After RUST-34 | Change |
| --- | ---: | ---: | ---: |
| Rust application policy | 8,448 | 12,112 | +3,664 |
| Rust libraries | 1,690 | 1,767 | +77 |
| Rust ABI implementation | 3,379 | 3,446 | +67 |
| **Rust implementation** | **13,517** | **17,325** | **+3,808** |
| Rust tests | 2,993 | 5,893 | +2,900 |
| Rust examples and build scripts | 179 | 187 | +8 |
| **All Rust** | **16,689** | **23,405** | **+6,716** |
| C++ selected by the board release link | 17,061 | 16,774 | -287 |
| Other C++ implementation, tools and demos | 10,093 | 10,098 | +5 |
| **C++ implementation, tools and demos** | **27,154** | **26,872** | **-282** |
| C++ tests and fixtures | 17,119 | 17,854 | +735 |
| C++ examples | 158 | 158 | 0 |
| **All C++** | **44,431** | **44,884** | **+453** |
| C Header, including most native C++ headers | 9,024 | 9,453 | +429 |
| C++ Header | 64 | 64 | 0 |

Rust's share of the Rust and C++ totals moved from 27.3% to 34.3%.
Excluding tests, examples and build scripts, it moved from 33.2% to
39.2%. The aspirational 40% across all source in these two languages
remains above the actual result. The first-pass proposal used entire
translation units as candidates. Most of them still contain substantial
native work. The Rust implementation includes some desktop and demo
support, so comparing all of it with just the board C++ subtotal would
overstate Rust's share on the device.

| Same five C++ groups | Before | After | Change |
| --- | ---: | ---: | ---: |
| Scenes | 1,053 | 1,006 | -47 |
| Dial | 1,794 | 1,703 | -91 |
| Public settings | 1,717 | 1,444 | -273 |
| Room | 1,316 | 1,342 | +26 |
| Handsets | 1,607 | 1,573 | -34 |
| **Total** | **7,487** | **7,068** | **-419** |

The five groups lost 419 C++ lines. The room gained code for public
snapshots and device facts. Outside those groups the native display
adapter gained fitted text reuse and ownership of delayed pictures.
Together with the other native changes this leaves a net reduction of
282 C++ implementation lines. Across 50 C++ implementation files,
2,642 lines of code came out and 2,360 went in. The new checks added 735 C++ test lines.

The FFI crate's share of Rust implementation fell from 25.0% to 19.9%. Its absolute size
grew by 67 code lines. The [source inventory](rust-ownership.md#measured-maintenance-surface)
shows more native references to the interface and more generator code.
The [private contract](rust-ownership.md#size-of-the-interface) kept five
exports, removed the reverse callback and grew from 81 records to 106.
It is easier to change policy using facts already supplied. A new device
fact, field or unit still requires checking both producers and consumers.

### Calls and allocations

An instrumented Windows x64 Release copy counted `pk_step`, `pk_frame`,
reverse calls and C++ `new` around the same replay (`tests/migration/trace.cpp`).
The first 18 cases cover the dial. The last, much larger case is a page
preview. Local mode excludes browser serialization. Shared mode adds it.
Both modes matched all 19 cases by name, pixels, reply, effects, changed
pixels, bands, submitted area and invalidation. The editor is independent
of the viewer setting. None of these cases used the old receiver callback.

| Work per replay | Before | After |
| --- | ---: | ---: |
| Dial step calls in either mode | 82 | 73 |
| Dial frame calls, local / shared | 13 / 16 | 3 / 6 |
| Local allocations / requested bytes | 1,881 / 82,837 | 132 / 10,232 |
| Shared allocations / requested bytes | 5,331 / 340,864 | 3,719 / 277,683 |
| Preview step / frame calls | 73 / 21 | 32 / 14 |
| Preview document operations | 45 | 4 |
| Preview allocations / requested bytes | 15,534 / 1,848,786 | 6,087 / 667,298 |

The 18 dial cases used 11,808 then 10,512 bytes of fixed request and
reply records, 6,408 then 5,312 bytes of outer input rows and 2,304 then
2,604 bytes of offered output space. For local frame records the total
went from 2,080 to 480 bytes. Shared frame records went from 2,560 to
960. These are record sizes and capacities. They exclude nested borrowed
storage. Neither a capacity nor a borrow implies a copy. Allocation totals
measure requested space over time and exclude other allocators.

### Isolated comparisons

* A fixed-seed comparison of the older individual button events with the
  combined turn matched 1,000,000 state transitions. It compared operation
  identity, effects, waits, flags and notices, including 3,403 combinations
  of a new press with both receipts. The effects included 704,908 with no
  order, 110,120 checks, 88,767 writes and 96,205 lighting activations.
* A four-turn compression trace issued a request, lost a response, repeated
  the selection and observed the matching result. The intermediate version
  made 14 step calls and seven reverse calls. The combined path made four
  step calls with no reverse calls. On one logical processor, six runs per
  version in balanced order gave medians of 6.41 and 1.91 us per trace,
  with the same checksum. Each run took the median of 15 batches of 2,500.
  These are isolated native timings, with no equipment or network waiting.
* A separate comparison used the six installed maps. The sum of per-map
  median parse and validation times was 7,645 us for the source reader
  and 1,287 us for the installed Rust path including scratch preparation.
  C++ allocations fell from 64,852 to 320, with 2,636,859 and 462,557 bytes
  requested respectively. Each reader ran eight times per map in balanced
  order. The installed reader handles a narrower format. This comparison
  excludes storage, inflation, SVG parsing, rasterization and upload.
  The isolated change added 14,322 bytes of executable P4 code.

The comparison builds used temporary instrumentation. The
[repeatable measurements](benchmarks.md#second-rust-pass) use the
ordinary tools and separate firmware timing builds.

## Final checks

The [paired report](benchmarks/consolidation.json) compares the start of
RUST-30 and the end of RUST-34. Keep it separate from the later library
ports. See [the six quick cases, sizes and build flags](benchmarks.md#second-rust-pass).
Ordinary images measured the visible results. A separate timing image
measured work inside the firmware. These are simulated guest times.
They cannot establish physical panel latency, hardware FPS or the
arrival rate in a particular phone browser.

### Local input

Three paired runs supplied nine taps per duration per build per run.
None of the 54 taps on either build was lost. Each row gives the median
and p95 over 27 observations in milliseconds. First change starts at
contact. The destination uses the changed center of the next page,
starting at release.

| Tap and phase | Before median / p95 | After median / p95 |
| --- | ---: | ---: |
| 20 ms, first change | 41.40 / 48.63 | 41.57 / 47.15 |
| 20 ms, destination | 61.26 / 67.13 | 58.19 / 66.26 |
| 96 ms, first change | 38.88 / 48.57 | 37.44 / 51.00 |
| 96 ms, destination | 61.26 / 69.26 | 62.01 / 69.26 |

The longest first change on the second build was 51.19 ms. One
intermediate scroll report was superseded over nine short swipes on
each build. Every swipe reached the same row. In a separate instrumented
run the nine 20 ms taps took a median of 281 us from sampled release
to a decision and 29.15 ms to the final flush. Waiting for input,
painting and scanout account for much more time than that decision.
One small increase or decrease in visible latency can be a scan phase.

### Continuous motion and the phone viewer

The [scroll](../tests/migration/motion.mjs) offered 240 points over four
seconds. Four paired trials alternated build order. Count distinct pixel
changes in the middle three seconds and divide by three for the rate.
The first viewer asks for the dial every 80 ms. A second authenticated
viewer asks every 240 ms. Counts, gap percentiles and times below are
medians across the four trials. A superseded point is an unread
intermediate report when a later one arrives. Release was consumed in
every trial.

| Readers | Panel changes/s before / after | Panel p95 gap, ms | Superseded points over 4 s |
| ---: | ---: | ---: | ---: |
| 0 | 55.3 / 56.0 | 33.36 / 33.33 | 14 / 9.5 |
| 1 | 51.0 / 54.0 | 33.41 / 33.39 | 29 / 16.5 |
| 2 | 48.2 / 51.2 | 33.46 / 33.43 | 47.5 / 21 |

| Viewer | Distinct updates/s before / after | Update p95 gap, ms | Request p95, ms |
| --- | ---: | ---: | ---: |
| First, alone | 12.0 / 11.7 | 97.04 / 160.86 | 25.62 / 15.63 |
| First, with second | 11.5 / 11.5 | 102.11 / 92.15 | 30.53 / 25.39 |
| Second | 3.8 / 3.8 | 539.53 / 539.45 | 365.15 / 340.01 |

The panel retained more changes with readers active. The faster GET
does not guarantee a fresh picture per poll. In particular the single
viewer sometimes saw about two polling periods between visible changes.
The two-reader worst panel gap still reached about 83 ms. These runs
measure the polling client and emulated network only. Count changes
seen by a real browser separately before tuning the polling period.

In the final timing build the median lock hold for a changed dial was
213 us, a changed scroll 220.5 us, a repeated read 158 us and a matching
ETag 8 us. All 20 normalized command streams matched the earlier
[isolation trial](#serving-a-picture-during-a-scroll).
In the loaded scrolls the longest dial holds were 262, 371 and 268 us.
Editor operations still held the lock for up to 53.44 ms.
Three taps during a preview on the ordinary build reached first pixels
in 46.41, 46.41 and 59.11 ms. Keep testing input during editing.

### Equipment, artwork and recovery

Three paired combined runs delayed the Home Assistant response for
796 to 807 ms on the new build. The LG peer saw its request within
10.17 ms and the receipt arrived within 15.50 ms. All three swipes
consumed 11 reports. The separate timing build handled four active
clients, two viewers, lost Denon acknowledgement, protected power,
a single Disc IR selection and three LG reconnects. Two trials recorded
at least 223,364 bytes of internal heap and 13,836 bytes of remaining
Shield worker stack.

Across six profiles, two filters and six cache policies the
[artwork suite](../tests/migration/artwork.mjs) completed 72 runs.
Each traced 78 positions at three scales, hold, release and close.
The prefetch and extra-strip variants matched ordinary pixels exactly.
Wider sampling changed at most 1,017 pixels in one frame. Forced memory
pressure and partial allocation changed at most 180. Those modes kept
the same visible geometry. They use different sampling boundaries.
Do not treat them as pixel-identical. Each run created the artwork once,
did not reparse the key map and released it on close.

One further replay checked the math-library change described in the
[size comparison](benchmarks.md#p4-sizes). On the two timing builds
bracketing that work, all 936 handset commands matched, including clip
and geometry. Of the 466 x 466 RGB565 frames, 686 matched byte for byte.
Replaying the three affected profiles reproduced the changed hashes.
Across the 250 changed frames, 26,268 pixels differed, at most 186
(0.086%) in a frame. The largest absolute channel difference was 12
on a 0 to 63 scale, doubling the 5-bit red and blue differences. These
were local antialiasing differences on the two LG profiles and Shield.
A third timing build, immediately after restoring SDK math, matched
the final image at all 40 sampled positions on the LG MR23, including
39 that differed on the earlier link. This is evidence for the effect
of library selection. It does not isolate an individual math function.
Keep the SDK providers fixed for future pixel comparisons.

The full standalone suite also checked editor revisions, pairing,
ownership, offline operation, restart, damaged stock repair and backup.
The signed trial confirmed the candidate image and exercised rollback.
All updates used disposable profiles, keys and virtual flash. No
equipment credentials or physical board were required. The native
release suite passed 79 tests and the build with the optional picker
passed 87. The plan and core builds passed 25 and seven respectively.
The Rust tests, standalone packages, generated-interface drift checks,
incremental rebuilds and repeated live and board builds passed.
Both repeated images matched their respective recorded hashes.
