# Who owns the puck

> Historical checkpoint. For current source paths, diagrams and verification,
> see [the application port](rust-cutover.md). Paths shown as code refer to this checkpoint.

These are the implementation boundaries on 28 December 2026. The
[original study](rust-migration.md) includes alternatives and estimates.
The [first migration](rust-results.md) and
[second pass](rust-consolidation.md) record experiments and failures.
Both diagrams below start after the room moved to the puck. The earlier
Python equipment service has no place in either runtime.

## Before the Rust change

```text
 CST9217 touch, encoder, power       Phone browser
             |                        | HTTPS, Webmin and vector viewer
             v                        v
 +------------------------------ P4 firmware -------------------------------+
 | Board Manager, ESP-IDF, FreeRTOS, Wi-Fi, NVS, USB, signed update         |
 |                |                         |                               |
 |      C++ input, Dial, Face <------> C++ Room, setup and storage          |
 |         |        |                   |              |                    |
 |         |   C++ page drawing         |    nlohmann/json, wheel files     |
 |         |    and hit regions         |                                   |
 |         v        v                   v                                   |
 |      LVGL / vectors       C++ volume, scene sequence, routing, feedback  |
 |         |     |                      |                                   |
 |    MIPI DSI   +----> Webmin          v                                   |
 |                        C++ device workers and per-device libraries       |
 |                        lwIP, HTTP, mbedTLS, WebSocket, TinyXML2          |
 +--------------------------------------|-----------------------------------+
                                        v
                    Denon, LG, Shield, HA, Cast, HEOS
```

Touch eligibility and drawing were separate implementations. Native
utilities could construct mutable room and dial objects. Preview, planning,
the limited receiver trial and the simulated dial could also select
different policy implementations.

## After

```text
      CST9217 and knob                  Phone with Webmin
             |                                | HTTPS and vectors
             v                                v
 +-------------------------- P4 board or ESP-EMU --------------------------+
 | C++ board, Room and dial adapters, LVGL callbacks, locks and timers     |
 |      | One input owner, ordered receipts and fresh native observations  |
 |      | Rust receiver library checks typed fields before dispatch        |
 |      v                                                                  |
 |   Generated C interface     query / init / step / frame / drop          |
 |   +------------------ One live Rust session ------------------------+   |
 |   | Dial, direct control, scenes, routes, gestures, menus and edits |   |
 |   | Room clock, grants, revision, effects and published picture     |   |
 |   | Installed handset catalog, visible keys, motion and release     |   |
 |   | confirmed-volume  guarded-sequence  touch-regions  bounded-json |   |
 |   +-----------|------------------------------|----------------------+   |
 |          Plans and hits               Orders, IDs and deadlines         |
 |               v                              v                          |
 |   C++ presenter, LVGL, SVG        C++ lease checks, workers, clients    |
 |      |               |                       |                          |
 |   MIPI DSI      Webmin vectors     HTTP/TLS, XML, JSON, WebSocket, IR   |
 |                                              |                          |
 |   Denon readback / commands and HA observations -> Rust libraries       |
 |   C++ setup, USB, NVS, OTA <-> isolated Rust document and edit sessions |
 | Board Manager, ESP-IDF, FreeRTOS, lwIP, mbedTLS, TinyXML2, nlohmann/json|
 +----------------------------------------------|--------------------------+
                                                v
                            Denon, LG, Shield, HA, Cast, HEOS

 Build and test only
   Python / CMake / Cargo -> generated bindings, native final link, images
   HID demo              -> HID parser -> Rust media-keys -> native reports
   Windows tools         -> isolated documents, demos, replay and fixtures
   ESP-EMU and Node      -> peripheral model, network bytes, independent peers
```

The first pass had the same five forward operations. It also kept a
reverse receiver call and more decisions in the dial, scene and room
adapters. The second pass sends typed observations into the session.
On a viewer GET, the room captures a revision before releasing the lock.
The reader can then serialize the [drawing](rust-consolidation.md#serving-a-picture-during-a-scroll)
while input advances.

The physical clients and controller run in the guest during a virtual
room test. The emulator host can supply a touch, a frame viewer, virtual
flash and packets. It cannot approve a write, choose a route, read a
secret on behalf of a paired client or make a stale receipt current.
On the board, close the dashboard and remove the development machine.
The entry point and workers stay on the P4. This is an ownership claim.
Physical timing and operation still need the [board trials](backlog.md).

## Size of the interface

Read `abi.json` beside the archive in `<build>/controller/<profile>/...`.
The first migration and the [second pass](rust-consolidation.md) used the
same five exported functions. The device now has **zero application
callbacks into C++**. The interface has more data types and more rules
for interpreting them.

| Private boundary | First migration | Second pass |
| --- | ---: | ---: |
| Fingerprint | `940a99ace05ce9cc` | `32d461de17ffefaf` |
| Event tags | 34 | 45 |
| Record shapes | 81 | 106 |
| Fields across those shapes | 498 | 673 |
| Constants in named groups | 509 in 81 | 751 in 117 |
| Generated lines across 19 outputs | 6,850 | 9,635 |
| Reserved bytes per session, aligned to eight | 5,696 | 6,528 |

Of the original 81 shapes, 64 are unchanged, ten changed and seven
disappeared. The 32 additions cover controller decisions, room state,
document and handset projections, plus typed input and receipts. The
retired shapes include all five records for querying the receiver.
The linked `pk_query` reports 6,456 bytes on RV32 and 6,496 on Windows
x64. Spare capacity is 72 and 32 bytes respectively. Keep multi-row
data in caller-owned buffers. A reserve increase also costs space in
a document session or an independent demo.

| Example borrowed or returned record | RV32 bytes | Windows x64 bytes |
| --- | ---: | ---: |
| Event envelope / reply | 88 / 40 | 104 / 40 |
| One observation | 32 | 32 |
| Scene request / decision | 328 / 112 | 432 / 112 |
| Room event / effects | 40 / 72 | 40 / 72 |
| Dial input / intent | 40 / 32 | 40 / 32 |
| Direct turn / report | 112 / 80 | 112 / 80 |
| Worker order / grant | 16 / 40 | 16 / 40 |
| Installed map input / one result key | 40 / 32 | 80 / 32 |
| Viewer input / state | 80 / 96 | 112 / 96 |
| Handset release / choice | 24 / 20 | 24 / 20 |
| Page input | 56 | 104 |
| Frame request / result | 48 / 48 | 80 / 80 |
| Published revision, asset and sharing permission | 16 | 16 |
| One packed paint operation | 32 | 32 |
| Home key availability | 28 | 28 |
| Shortcut input | 24 | 32 |
| Menu edit | 72 | 88 |
| Isolated one-step request / report | 24 / 64 | 24 / 64 |
| Document operation | 72 | 112 |

Rows describe separate requests. Each request borrows its own columns,
text or byte buffers. Their contents are separate from the sizes above.
A direct turn can contain two receipts, an incoming press, observations
and a timer. The native Denon library supplies comparisons from a
typed reading before the turn. Only small results cross the interface.
The native worker performs a final check at the actual send, including
after any preflight. A decision made before a blocking read cannot
authorize a write after expiry or re-pairing.

The contract (`rust/bindings/contract.py`) describes the fields, ownership,
tags and units. The generator (`rust/bindings/generate.py`) and templates
emit the paired Rust, C and C++ definitions, adapters and layout assertions.
Change them once and regenerate in the build directory. Read the generated
report to check both widths. The [drift tests](../tests/migration/drift.py)
deliberately break native mappings. Keep driver setup, buffer ownership,
crypto handles, network error handling and final permission checks explicit
in the native host. Generating those from a list of class members would
hide the lifetime decisions that need review.

### Shipped call surface

The generator (`rust/bindings/generate.py`) emits this C surface in
`puck_abi.h`. The header in the current build and the linked manifest
are authoritative. The reference study includes proposed signatures
for earlier versions.

```c
uint32_t pk_query(uint64_t fingerprint, PkLimits *out);
uint32_t pk_init(uint8_t *state, uint32_t bytes, uint32_t mode);
uint32_t pk_step(uint8_t *state, const PkBatch *batch, PkReply *reply);
uint32_t pk_frame(const uint8_t *state, const PkProjection *request,
                  PkDisplay *out);
uint32_t pk_drop(uint8_t *state);
```

* Session (`rust/bindings/transport.hpp.in`) checks the fingerprint
  and capacities before initialization. It reserves seven extra bytes
  for address alignment, keeps its storage stationary, rejects reentry
  and drops once. Callers serialize the lifetime, including shutdown.
  A compiler profile selects available code. The requested session mode
  further restricts accepted events (`rust/app/ffi/src/lib.rs`).
  DEVICE is the usual controller. DOCUMENTS is a separate draft or
  rehearsal. DEMO handles restricted simulated input. TRIAL handles the
  bounded receiver step.
* A batch contains **one tagged operation**. For a turn, the sender
  supplies detents, half-dB levels, timestamps, identity and capacity
  inline. The reply holds a ticket, effect, reason, operand and attempt
  number. See volume (`modules/live_room/volume_control.cpp`). A page
  or document uses the same envelope with typed input and output data.
  A single operation can carry many rows or choices.
* The generated C++ helpers pass borrowed buffers for the duration of
  the call. Both sides check layouts. The caller owns memory validity
  and lifetime. The Rust boundary checks lengths, tags, alignment and
  overlap. Copy anything needed by an asynchronous worker. Allocate
  64-bit records on an aligned stack or in the aligned records buffer.
  On P4 a heap allocation can be four bytes off the required alignment.
* A frame request reads one published revision. The caller supplies
  output storage. On insufficient capacity use the required counts,
  resize within the supported bounds and retry the same publication.
  The presenter retains the source while using it. See [drawing and
  revisions](rust-modules.md#from-an-https-request-to-a-reply).

## Extractable components

| Independent crate | What a consumer supplies | What stays in the app |
| --- | --- | --- |
| [confirmed-volume](../rust/libs/confirmed-volume) | Quantized volume and mute, clock, observation and receipt | Receiver identity, approved ceiling, transport and status text |
| [guarded-sequence](../rust/libs/guarded-sequence) | Goals, timed facts and bounded operations | Room roles, scene ordering, device mapping and authorization |
| [touch-regions](../rust/libs/touch-regions) | Integer points, shapes, clipping and geometry | Page identity, current input owner, touch capture, LVGL and artwork |
| [bounded-json](../rust/libs/bounded-json) | Bytes and bounded storage | Wheel vocabulary, validation policy, actions and file approvals |
| [media-keys](../rust/libs/media-keys) | Connection tokens, decoded usages, held keys and a monotonic clock | Radio, peer identity, descriptors, notifications and action mapping |
| [avr-control](../rust/libs/avr-control) | Main-zone fields, command, active format and fresh readings | Identity, authorization, TinyXML2, sockets, retry policy and display |
| [home-observer](../rust/libs/home-observer) | Requested ID, typed JSON object, HTTP result and monotonic time | Credentials, subscriptions, transport, service permissions and text storage |

Each crate owns its manifest and tests. Run `python -B rust/check.py` to
exercise isolated source and package builds. These are local components.
The policy crate, generated binding vocabulary, board adapters and display
plans are product-specific. Keep publication disabled until the intended
license, names and attribution have been reviewed.

At the time of this measurement, C++ libraries could use the generated portable API
(`rust/ports/`, since retired) without a room or display. The portable calls had a
separate fingerprint from the application. The adapter included eleven HID, twelve receiver and seven observer
operations. Keep direct Rust users on the native crate APIs. The radio never calls through the controller session to
classify a report. Native code owns the parser, connections and storage.
An IDF or desktop program linking several modules gets one copy of the
Rust runtime. A Rust-only consumer needs no code generation.

## Caller review

The [original inventory](rust-migration.md#caller-inventory) counted 89
C++ include pairs over 44 headers in 405 files. The same scan at the
trial checkpoint found 96 pairs over 48 headers in 412 files, with 82
incoming from 51 files and 14 outgoing from 12 files. This measures C++
include relationships across the original proposed file groups. It
does not measure FFI calls. In particular the probe still counts a host
including a display data type or a device library. It excludes generated
headers, tests, examples, third party sources and transitive includes.
Directly deleting all the headers would replace local data types with
a second public model. The disposition below includes the five newly
crossed headers. Filenames use the paths in the original table.

| Header group | Last or current caller and reason to retain the native part | Check |
| --- | --- | --- |
| `live_room/dial.h`, `level_evidence.h` | Room and Equipment feed the live session and bind a ticket to the observed receiver. Neither a browser nor the PC owns a Dial. | Controller session, level replay, worker ordering and P4 receiver |
| `dial_actions.h`, `home/buttons.h` | Windows comparison, demo and draft projection adapt simulated input or visible labels. The page and shortcut both consult the same Rust Home policy. Native library availability still applies at send time. | Core permissions, shortcut editor, page comparison and loopback |
| `puck.h`, `output_log.h` | Face holds display facts and lists. History, saved menu origin, learned shortcut state and key eligibility are in Rust. C++ owns output sinks, public strings and mock wake timers. No session crosses between desktop programs. | Menu history, simulator and phase trace |
| `ui/actions.h`, `ui/navigation.h` | Physical inputs, keyboard translation and the independent HID simulator retain their native enums. The generator checks key numbers. Rust selects the live destination. | HID peers, player routes and drift |
| `ui/touch.h`, `ui/touch_surface.h`, `face.h` | The board supplies bounded coordinates. FaceView forwards contact events, retains the frame and schedules LVGL. Rust owns gesture resolution and invalidation. | Gesture, contact and independent FaceView consumer |
| `sequence.h`, `scene_run.h`, `scene_preview.h` | The portable Rust sequencing library handles retries. The C++ sequence worker has been removed. The plan command owns an isolated rehearsal and synthetic equipment. The live scene uses Rust. No planning command can open equipment. | Sequence variations, 356 CLI runs and peer scenes |
| `media.h`, `playback_json.h`, `signal_json.h`, `signal_text.h` | Native receiver and player adapters decode the already parsed JSON and format typed signal and clock facts for the display and offline recordings. The live Cast display uses only the measured position. Rust decides freshness, route and which pages show the information. Synthetic playback alone can toggle a mock player. | Cast, recordings, missing signal, simulator and page traces |
| `denon/avr.h`, `denon/controls.h` | Native library still defines the command vocabulary, optional capabilities, final comparisons and XML. The generated in-place check reuses those rules. No reverse call is needed. | Receiver mapping, invalid options, source and codec changes, loss and reconnect |
| `remote_panel.h`, `image_remote.h`, `schema.h` | C++ owns file review, rendered surfaces and leases. The map, viewer state and current hit are interpreted in Rust. Old surface ownership ends after the last render. | Map, contact, artwork, repair and reopening |
| `scene_tiles.h`, `ui/content.h`, `ui/pages.h`, `ui/radial.h`, `ui/theme.h` | Native content holds validated page facts and maintenance styles. Rust plans geometry, text selection, colors and targets. Maintenance can render its own password card. | Page pictures, negative layouts and settings restore |
| `ui/presenter.h`, `paint.h`, `dial_vectors.h` | LVGL fitting, font measurement, retained drawing, Webmin serialization and preview job delivery remain native. Both projections use the same published plan. | Frame bounds, revision, row and vector checks |
| `home_actions.h`, `page_config.h`, `private_ir.h`, `shortcut_json.h` | Rust validates the public document and action vocabulary. Tooling resolves private IR names locally. Native code expands typed display data and persists confirmed editor results. | Action corpus, invalid IR links, duplicate keys and failed export |
| `scene_config.h`, `scene_properties.h`, `local_document.h`, `dial_defaults.h` | CLI, account setup and storage use an isolated document owner. The native model maps the validated public data to typed library objects or compiled defaults. Local connection files are independent of the public wheel. | Configuration round trip, factory comparison and rejected documents |
| `setup_layout.h`, `switch_config.h`, `switch_plan.h` | Setup and HA enrollment map public roles to locally protected accounts. Rust checks forms, ordered dependencies and control rules. Pairing, device I/O and irreversible approval stay native. | Setup layouts, invalid assignments, delayed approval and account replacement |
| `button_editor.h`, `wheel_files.h`, `display_store.h` | Public file composition and change sets come from Rust. The host owns the synchronized edit, version, approved bank, readback, recovery and USB mirror. | Publication, bank fault, stale editor and signed restore |
| `demo_dial.h`, `mock_equipment.h`, `room_console.h` | Demo and HID run a restricted owner. Their console parses fixture instructions and their mock devices respond independently. The board demo and Windows trace can disagree, so the tests compare both. | Board, simulated keys and CLI decisions |
| `ui_volume/volume.h` | Retired with the C++ volume package. Product, simulator and demo turn logic use confirmed-volume. | Crate extraction, native package tests and volume replay |

The largest intentional difference from the proposed inventory is
keeping already typed native library facts in their existing owners.
Re-serializing each observation into a second JSON document on the UI
path, or giving Rust a mirror of all of Face and Settings, would add
work and couple both sides to unrelated fields. The native presentation
adapter may display a partial reading. It cannot use that reading as
permission to write. Revisit this split if profile data shows conversion
costs or if a second caller starts implementing policy independently.

### What the firmware still links

The [original inventory](rust-results.md#reference-and-first-switch),
[first pass](benchmarks/qualification.json) and [second pass](benchmarks/consolidation.json)
use the same groups. Count each selected first-party C or C++ translation
unit once, using the source template for generated factory and settings
units. Count nonblank lines including comments. Exclude headers, generated
bindings, Rust, the SDK and third-party source.

| Native implementation | Original files / lines | First pass | Second pass |
| --- | ---: | ---: | ---: |
| Application candidates | 59 / 8,651 | 46 / 6,805 | 45 / 6,425 |
| Mixed room code | 5 / 1,308 | 5 / 1,900 | 5 / 1,943 |
| Native room integration | 11 / 1,597 | 11 / 1,923 | 11 / 1,965 |
| Device and transport | 20 / 2,601 | 20 / 2,616 | 20 / 2,621 |
| Rendering and assets | 7 / 1,091 | 7 / 1,173 | 7 / 1,189 |
| Platform and storage | 32 / 2,967 | 31 / 3,183 | 31 / 3,193 |
| **Board total** | **134 / 18,215** | **120 / 17,600** | **119 / 17,336** |
| **ESP-EMU total** | **118 / 16,684** | **104 / 16,122** | **103 / 15,857** |

The first five rows also apply to ESP-EMU. Its platform and storage
group went from 16 files and 1,436 lines to 15 and 1,705, then 15 and
1,714. From the original build to today the application group shrank
25.7% and native release source shrank 4.8%. New room adapters, storage
and instrumentation offset much of the removed C++ volume, scene and
page implementation. Several mixed files kept their names but now pass
decisions through the controller. Counting whole translation units
includes functions that the linker can discard. The
[code-only count](rust-consolidation.md#how-much-moved) also excludes
the two source templates that Tokei does not classify as C++.

The earlier 86% figure was a proposal about a much smaller set of
sources. **We moved policy and planning, and still maintain substantial
C++ code.** Counting all Rust tests and comparing that number to only
the selected native implementation would overstate the Rust share.
Use the [maintenance counts](#measured-maintenance-surface) to estimate
review effort and the [actual linked sizes](benchmarks.md#second-rust-pass)
to estimate flash and RAM cost.

## Maintenance review

The interface is substantially larger than the study's estimate. It is
small at the linker and broad at the source level. An unchanged
`pk_step` prototype can still hide a change to a field, a deadline
or a rejection rule. The contract (`rust/bindings/contract.py`)
currently has 45 event tags. Change its rules revision for a shared
semantic change, even when both layouts stay the same.

### Measured maintenance surface

Here a line means a nonblank line including comments. Tokei's code-only
counts and the before/after call traces are in the
[second pass results](rust-consolidation.md#how-much-moved).

| Responsibility | First pass files / lines | Second pass files / lines |
| --- | ---: | ---: |
| Four independent library `src` trees | 9 / 1,816 | 9 / 1,906 |
| Product policy `src` including inline tests | 43 / 10,387 | 62 / 15,590 |
| Rust boundary (`rust/app/ffi/src`, since retired) including checked borrowing, conversion, state and inline tests | 23 / 3,567 | 25 / 3,767 |
| Other Rust including builds, examples and external tests | 17 / 1,306 | 22 / 2,742 |
| Domain and contract definitions with their native mapping emitters | 6 / 2,150 | 8 / 2,728 |
| Native templates | 9 / 1,094 | 8 / 1,222 |
| Shared generator with validation and emission | 1 / 433 | 1 / 905 |
| Contract tests | 1 / 93 | 1 / 246 |
| Migration harness, C, C++, headers, JS modules and Python | 41 / 5,574 | 42 / 6,453 |

Across 118 Rust files there are 24,865 physical lines, 24,005 nonblank.
The generator emits 2,572 C header lines, 3,447 Rust lines and 3,616 native
adapter lines including layout assertions and blank lines. The table counts
the authors' inputs once. The build also verifies each generated file.

Across `src`, `modules`, `desktop`, `adapters` and `hardware/main`,
excluding test and example directories, 54 files directly include a
generated file at 63 sites. Six include `puck_abi.h` directly. The first
pass counted 47 files and 56 sites. A second search for `Pk` followed by
a capital, `PK_`, `pk_` and `puck::abi` finds **894 matching lines in
87 files**, up from 617 lines in 71 files. These are places to look for
manual changes. They include type names and comments, and miss unqualified
calls. The largest concentrations are room scheduling and dispatch,
the scene planner and the dial.

The source interface grew. Generated masks, request builders and matching
readers remove several opportunities for the two sides to disagree.
For example, 13 room events and six dial events use a shared list of
allowed fields. Adding a flag changes that list, the producer and the
policy. A retry rule using existing facts needs only the policy and tests.
A handset press now consumes a release and resolves delivery in the same
operation. Renaming the tag changed the fingerprint without adding a
field. A feature requiring a new device fact still needs an explicit
contract review. Rebuild every caller when the fingerprint changes.

With the same roots and suffixes (`.c`, `.cpp`, `.cc`, `.h`, `.hpp`,
`.inc`), the original 402 files had 35,575 nonblank native lines. The
first pass had 409 files and 36,386 lines. The second has 410 and 36,405.
The native receiver callback disappeared and two small headers now give
typed effects and receipts to the room and dial. Tests, tools, generated
output and linked firmware all have different scopes. The project has
more source to maintain overall.

### Ten changes during migration

These are observed changes during the switch. They include the one-time
cost of introducing a capability. For sizes below read RV32 first and
Windows x64 second. A single size applies to both. These are final record
sizes, excluding data borrowed for one call.

| Change and users | Shared edit and native responsibility | How to check |
| --- | --- | --- |
| Volume in the live room | A ticket and monotonic observation replaced the previous level decision. The worker still matches the receiver and reads back after delivery. The observation is 32 bytes. | Replay, blocked level, lost reply and one peer write |
| Scene sequencing for live and plan | `PkScene` is 328 / 432 bytes with borrowed arrays. The generated enum checks and native planner changed. No new per-switch function. | Replacement, late samples, optional switch and CLI comparisons |
| Direct device routing | Added typed route rows, epochs and key eligibility. The native caller indexes equipment and guards the approved connection. Each route row is 12 bytes. | A-B-A, expiry, logout and app change |
| Gesture capture for panel and browser | `PkTouch` is 56 / 64 bytes. Inputs have page and binding IDs. The native callback owns the source of coordinates. | Stale release, drag, overlapping targets and contact replay |
| Planning every page | A 56 / 104 byte request borrows page facts and output buffers. Generated fields and presenter hooks replace individual page painters. | Frame and band comparisons, malformed bounds and capacity exhaustion |
| Share an identical panel frame | One 16-byte stamp includes sharing permission. Native code retains the source until rendering finishes. Off-screen list rows need a different projection. | Panel, vector, slow reader and stale revision checks |
| Wheel review and isolated editing | One 72 / 112 byte request carries borrowed buffers, generations and operation. The native store owns readback, approval and activation. | Invalid input, stale editor, interrupted bank and USB recovery |
| Keyboard capture and duplicates | One 24 / 32 byte input and 48-byte report. The native menu owns strings and saves. The generated mapping checks the trigger. | Capture timeout, two duplicate orders, failed save and first reboot |
| HA command body delivery | Native socket option only. The goal, authorization and contract stayed fixed. | Count peer bodies and measure the gap after headers |
| Waiting for input during viewer work | Native wake notification and ownership change only. Existing stamps remain sufficient. | Short taps, password timeout and controller wait under contention |

### Ten ordinary changes to watch

This is a prospective audit. It predicts which changes would cross the
current boundary. Replace estimates with actual edits after the next ten
product changes. Count a shared meaning even if no byte moves. Review
the operation, units, lifetime, schema, templates, native hooks, invalid
case and trace for each shared change.

| Candidate | Expected shared change | Review and cost |
| --- | --- | --- |
| Adjust the volume batching interval | None | Rust rule and replay deadline. Keep the last-send guard. |
| Change the Ctrl hint duration | None | Shortcut policy and timeout tests. Same monotonic clock. |
| Move an existing page label | None | Page planner, pixels and hit boxes. Reuse available fields. |
| Add a scene from existing roles | None | Public wheel data and offline rehearsal only. |
| Remap an existing approved handset key | None | Existing catalog, map and hidden-key tests. No raw device commands. |
| Change HTTP pacing for an existing peer | None | Native transport and lost-reply tests. No new write on failure. |
| Add a sample rate to scene evidence | Layout and units | A 32-bit Hz field and a presence flag grow `PkScene` from 328 to 336 / 432 to 440. Review stale, missing and out-of-range values. A rate shown only by the native diagnostics never needs that field. |
| Add pressure and its maximum to a touch | Layout and units | Two 32-bit values grow `PkTouch` from 56 to 64 / 64 to 72. One alone fails the padding check. Define absent pressure and test cancellation. |
| Add a two-color box using existing operands | Tag and meaning | Keep the 32-byte operation if its operands suffice. Update permitted kinds, emission, validation, both sinks and pixel comparisons. |
| Accept a newly authorized device operation | Permission and meaning | Map a specific action, identity, denial and expiry. Review generated options, the native last-send guard and an unavailable peer. Reuse tickets only when receipt semantics agree. |

Four of these ten examples change a shared meaning. Two definitely
change layout. None calls for an additional export. These are deliberately
varied examples. The recurring rate is still unknown. The layout estimates above
were run through `generate.layouts(4)` and `generate.layouts(8)` with
temporary record additions. A fifth 32-bit payload word on `PkOp` would
increase each operation from 32 to 36 bytes, adding 4,096 bytes at the
1,024-op limit per full buffer. Measure actual usage before making a
rare operation more expensive for every frame.
