# Who owns the puck

These are the implementation boundaries on 28 December 2026. The
[original study](rust-migration.md) includes alternatives and estimates.
The [migration record](rust-results.md) gives the experiments and failures.
Both diagrams below start after the room moved to the puck. The earlier
Python equipment service has no place in either runtime.

## Before the Rust change

```text
 CST9217 touch, encoder, power       Phone browser
             |                        | HTTPS, Webmin and vector viewer
             v                        v
 +------------------------------ P4 firmware -------------------------------+
 | Board Manager, ESP-IDF, FreeRTOS, Wi-Fi, NVS, USB, signed update          |
 |                |                         |                               |
 |      C++ input, Dial, Face <------> C++ Room, setup and storage           |
 |         |        |                   |              |                   |
 |         |   C++ page drawing         |    nlohmann/json, wheel files     |
 |         |    and hit regions         |                                   |
 |         v        v                   v                                   |
 |      LVGL / vectors       C++ volume, scene sequence, routing, feedback   |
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
 Panel and encoder                  Phone browser
        |                                | HTTPS to the P4
        v                                v
 +--------------------------- Same P4 on board or in ESP-EMU ----------------+
 | C++ board input, Room, Webmin, LVGL ownership and worker scheduling        |
 |                  | events, observations, receipts, draft ranges           |
 |                  v                                                        |
 |       Generated private C interface, one pinned live owner                |
 |   +-------------------------- Rust -----------------------------------+   |
 |   | policy: control, scenes, routes, permission, observation lifetimes |   |
 |   |         contacts, menus, shortcuts, page and handset plans        |   |
 |   |         public wheel documents, draft comparison and setup        |   |
 |   | confirmed-volume    guarded-sequence    touch-regions   bounded-json|  |
 |   +---------|----------------------------|------------------------|---+   |
 |             | ordered frames             | tickets and goals      |       |
 |             v                            v                        v       |
 |   C++ presenter, LVGL, SVG      Final guard and workers    Validated edits |
 |     |                |           |  Denon AVR rules        Secret handles  |
 |     v                v           |  HTTP/TLS, XML, JSON    NVS / USB / OTA |
 |  MIPI DSI      Webmin vectors    |  WebSocket, LAN, IR                    |
 |  Board Manager, ESP-IDF, FreeRTOS, lwIP, mbedTLS, TinyXML2, nlohmann/json |
 +----------------------------------|---------------------------------------+
                                    v
                 Independent paired equipment and HA roles

 Build and test only
   Python / CMake / Cargo -> generated bindings, native final link, images
   Windows tools         -> isolated documents, demos, replay and fixtures
   ESP-EMU and Node      -> peripheral model, network bytes, independent peers
```

The physical clients and controller run in the guest during a virtual
room test. The emulator host can supply a touch, a frame viewer, virtual
flash and packets. It cannot approve a write, choose a route, read a
secret on behalf of a paired client or make a stale receipt current.
On the board, close the dashboard and remove the development machine.
The entry point and workers stay on the P4. This is an ownership claim.
Physical timing and operation still need the [board trials](backlog.md).

## Size of the interface

Read the manifest produced by the exact archive in
`<build>/controller/<profile>/.../abi.json`. At the final integrated
checkpoint the fingerprint was `940a99ace05ce9cc`. There were five calls
into Rust and one reverse symbol in the device profile, 81 record shapes,
498 fields, 509 named constants in 81 groups, and 6,850 generated lines
across 19 outputs including the Rust definitions and layout checks.
A private session reserves 5,696 bytes aligned to eight. The display-only
build has no AVR callback. The ABI has grown well beyond the pilot.
The risk is changing the meaning of fields used on both sides. Counting
only the exported names substantially understates it.

| Example borrowed or returned record | RV32 bytes | Windows x64 bytes |
| --- | ---: | ---: |
| Event envelope / reply | 88 / 40 | 104 / 40 |
| One observation | 32 | 32 |
| Page input | 56 | 104 |
| Frame request / result | 48 / 48 | 80 / 80 |
| Published revision, asset and sharing permission | 16 | 16 |
| One packed paint operation | 32 | 32 |
| Home key availability | 28 | 28 |
| Shortcut input | 24 | 32 |
| Menu edit | 72 | 88 |
| Isolated one-step request / report | 24 / 64 | 24 / 64 |
| Document operation | 72 | 112 |

These are alternatives. A request borrows the active columns, text or
byte buffers separately. The table excludes their contents. The control
loop does not copy an 81-record object, allocate a session per input or
call Rust for each glyph. The reverse call checks a bounded batch of typed
AVR options against native library facts. It has no network side effect.
The native worker performs a final check at the actual send, including
after any preflight. A decision made before a blocking read cannot
authorize a write after expiry or re-pairing.

The [contract](../rust/bindings/contract.py) describes the fields, ownership,
tags and units. The [generator](../rust/bindings/generate.py) and templates
emit the paired Rust, C and C++ definitions, adapters and layout assertions.
Change them once and regenerate in the build directory. Read the generated
report to check both widths. The [drift tests](../tests/migration/drift.py)
deliberately break native mappings. Keep driver setup, buffer ownership,
crypto handles, network error handling and final permission checks explicit
in the native host. Generating those from a list of class members would
hide the lifetime decisions that need review.

### Shipped call surface

The [generator](../rust/bindings/generate.py) emits this C surface in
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

/* Rust calls this one native rule evaluator in the device profile. */
uint32_t pk_avr_eval(const PkReceiver *current, const PkReceiver *previous,
                     const PkOption *choices, uint32_t count,
                     PkFacts *facts, PkVerdict *results);
```

* [Session](../rust/bindings/transport.hpp.in) checks the fingerprint
  and capacities before initialization. It reserves seven extra bytes
  for address alignment, keeps its storage stationary, rejects reentry
  and drops once. Callers serialize the lifetime, including shutdown.
  A compiler profile selects available code. The requested session mode
  further restricts [accepted events](../rust/app/ffi/src/lib.rs).
  DEVICE is the usual controller. DOCUMENTS is a separate draft or
  rehearsal. DEMO handles restricted simulated input. TRIAL handles the
  bounded receiver step.
* A batch contains **one tagged operation**. For a turn, the sender
  supplies detents, half-dB levels, timestamps, identity and capacity
  inline. The reply holds a ticket, effect, reason, operand and attempt
  number. See [volume](../modules/live_room/volume_control.cpp). A page
  or document uses the same envelope with typed input and output data.
  A single operation can carry many rows or choices.
* The generated C++ helpers pass borrowed buffers for the duration of
  the call. Both sides check layouts. The caller owns memory validity
  and lifetime. The Rust boundary checks lengths, tags, alignment and
  overlap. Copy anything needed by an asynchronous worker. The receiver
  query handles up to 64 options and has no session parameter.
* A frame request reads one published revision. The caller supplies
  output storage. On insufficient capacity use the required counts,
  resize within the supported bounds and retry the same publication.
  The presenter retains the source while using it. See [drawing and
  revisions](../rust/README.md#drawing-and-revisions).

## Extractable components

| Independent crate | What a consumer supplies | What stays in the app |
| --- | --- | --- |
| [confirmed-volume](../rust/libs/confirmed-volume) | Quantized volume and mute, clock, observation and receipt | Receiver identity, approved ceiling, transport and status text |
| [guarded-sequence](../rust/libs/guarded-sequence) | Goals, timed facts and bounded operations | Room roles, scene ordering, device mapping and authorization |
| [touch-regions](../rust/libs/touch-regions) | Integer points, shapes, clipping and geometry | Page identity, current input owner, touch capture, LVGL and artwork |
| [bounded-json](../rust/libs/bounded-json) | Bytes and bounded storage | Wheel vocabulary, validation policy, actions and file approvals |

Each crate owns its manifest and tests. Run `python -B rust/check.py` to
exercise isolated source and package builds. These are local components.
The policy crate, generated binding vocabulary, board adapters and display
plans are product-specific. Keep publication disabled until the intended
license, names and attribution have been reviewed.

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
| `sequence.h`, `scene_run.h`, `scene_preview.h` | Pure native sequence library remains independently usable. The plan command owns an isolated rehearsal and synthetic equipment. The live scene uses Rust. No planning command can open equipment. | Sequence variations, 356 CLI runs and peer scenes |
| `media.h`, `playback_json.h`, `signal_json.h`, `signal_text.h` | Native receiver and player adapters decode the already parsed JSON and format typed signal and clock facts for the display and offline recordings. The live Cast display uses only the measured position. Rust decides freshness, route and which pages show the information. Synthetic playback alone can toggle a mock player. | Cast, recordings, missing signal, simulator and page traces |
| `denon/avr.h`, `denon/controls.h` | Native library still defines the command vocabulary, optional capabilities, final comparisons and XML. The generated batch query reuses those rules. No general C++ callback table. | Receiver mapping, invalid options, source and codec changes, loss and reconnect |
| `remote_panel.h`, `image_remote.h`, `schema.h` | C++ owns file review, rendered surfaces and leases. The map, viewer state and current hit are interpreted in Rust. Old surface ownership ends after the last render. | Map, contact, artwork, repair and reopening |
| `scene_tiles.h`, `ui/content.h`, `ui/pages.h`, `ui/radial.h`, `ui/theme.h` | Native content holds validated page facts and maintenance styles. Rust plans geometry, text selection, colors and targets. Maintenance can render its own password card. | Page pictures, negative layouts and settings restore |
| `ui/presenter.h`, `paint.h`, `dial_vectors.h` | LVGL fitting, font measurement, retained drawing, Webmin serialization and preview job delivery remain native. Both projections use the same published plan. | Frame bounds, revision, row and vector checks |
| `home_actions.h`, `page_config.h`, `private_ir.h`, `shortcut_json.h` | Rust validates the public document and action vocabulary. Tooling resolves private IR names locally. Native code expands typed display data and persists confirmed editor results. | Action corpus, invalid IR links, duplicate keys and failed export |
| `scene_config.h`, `scene_properties.h`, `local_document.h`, `dial_defaults.h` | CLI, account setup and storage use an isolated document owner. The native model maps the validated public data to typed library objects or compiled defaults. Local connection files are independent of the public wheel. | Configuration round trip, factory comparison and rejected documents |
| `setup_layout.h`, `switch_config.h`, `switch_plan.h` | Setup and HA enrollment map public roles to locally protected accounts. Rust checks forms, ordered dependencies and control rules. Pairing, device I/O and irreversible approval stay native. | Setup layouts, invalid assignments, delayed approval and account replacement |
| `button_editor.h`, `wheel_files.h`, `display_store.h` | Public file composition and change sets come from Rust. The host owns the synchronized edit, version, approved bank, readback, recovery and USB mirror. | Publication, bank fault, stale editor and signed restore |
| `demo_dial.h`, `mock_equipment.h`, `room_console.h` | Demo and HID run a restricted owner. Their console parses fixture instructions and their mock devices respond independently. The board demo and Windows trace can disagree, so the tests compare both. | Board, simulated keys and CLI decisions |
| `ui_volume/volume.h` | Removed from application includes and link inputs. Its C++ package is an independent example and test consumer only. Product, simulator and demo turn logic use confirmed-volume. | Crate extraction, native package tests and volume replay |

The largest intentional difference from the proposed inventory is
keeping already typed native library facts in their existing owners.
Re-serializing each observation into a second JSON document on the UI
path, or giving Rust a mirror of all of Face and Settings, would add
work and couple both sides to unrelated fields. The native presentation
adapter may display a partial reading. It cannot use that reading as
permission to write. Revisit this split if profile data shows conversion
costs or if a second caller starts implementing policy independently.

### What the firmware still links

Repeat the [original inventory](rust-results.md#reference-and-first-switch)
with the [final link maps](benchmarks/qualification.json). Count each
selected first-party C or C++ translation unit once, using the source
template for generated factory and settings units. Count nonblank lines
including comments. Exclude headers, generated bindings, Rust, SDK and
third-party source. Keep the proposed file groups fixed for comparison.

| Native implementation | Original release files / lines | Current release files / lines |
| --- | ---: | ---: |
| Application candidates | 59 / 8,651 | 46 / 6,805 |
| Mixed room code | 5 / 1,308 | 5 / 1,900 |
| Native room integration | 11 / 1,597 | 11 / 1,923 |
| Device and transport | 20 / 2,601 | 20 / 2,616 |
| Rendering and assets | 7 / 1,091 | 7 / 1,173 |
| Platform and storage | 32 / 2,967 | 31 / 3,183 |
| **Board total** | **134 / 18,215** | **120 / 17,600** |
| **ESP-EMU total** | **118 / 16,684** | **104 / 16,122** |

The first five rows also apply to ESP-EMU. Its platform and storage
group went from 16 files and 1,436 lines to 15 and 1,705. In this
classification the application group shrank 21.3% and native release
source shrank 3.4%. The new room adapters, storage and instrumentation
offset much of the removed C++ volume, scene and page implementation.
Some mixed files kept their names but now pass decisions through the
controller. Counting whole translation units includes functions that
the linker can discard.

The earlier 86% figure was a proposal about a much smaller set of
sources. **We moved policy and planning, and still maintain substantial
C++ code.** Counting all Rust tests and comparing that number to only
the selected native implementation would overstate the Rust share.
Use the [maintenance counts](#measured-maintenance-surface) to estimate
review effort and the [actual linked sizes](rust-results.md#final-link-comparison)
to estimate flash and RAM cost.

## Maintenance review

The interface is substantially larger than the study's estimate. It is
small at the linker and broad at the source level. An unchanged
`pk_step` prototype can still hide a change to a field, a deadline
or a rejection rule. The [contract](../rust/bindings/contract.py)
currently has 34 event tags. Change its rules revision for a shared
semantic change, even when both layouts stay the same.

### Measured maintenance surface

Counts at the integrated checkpoint include comments. The first two
columns are files and nonblank lines. The last column identifies the
actual items to review.

| Files | Lines | Responsibility |
| ---: | ---: | --- |
| 9 | 1,816 | Four independent library `src` trees |
| 43 | 10,387 | Product policy `src`, including inline tests |
| 23 | 3,567 | [Rust boundary](../rust/app/ffi/src), including checked borrowing, conversion, state and inline tests |
| 17 | 1,306 | Other Rust, including build scripts, examples and external tests |
| 6 | 2,150 | Contract, controls, documents, JSON vocabulary, handsets and pages under `rust/bindings`. These include native mapping emitters. |
| 9 | 1,094 | Handwritten native templates under `rust/bindings`, including the region helper embedded in the session |
| 1 | 433 | Shared generator, including validation and emission |
| 1 | 93 | Contract tests |
| 41 | 5,574 | Migration harness including the continuous motion trial, counting C, C++, headers, JS modules and Python. Excludes recordings and standalone peers. |

The 92 Rust files contain 17,632 physical lines, 17,076 nonblank.
Generated output is separate. The manifest reports 1,867 C header lines,
2,043 Rust lines and 2,940 native adapter lines, including assertions
and blank lines. Templates expand into these outputs. Counting both
as separately maintained implementation would double-count work.
No generated file needs a parallel manual patch.

Across `src`, `modules`, `desktop`, `adapters` and `hardware/main`,
excluding test and example directories, 47 files directly include a
generated file at 56 sites. Four include `puck_abi.h` directly.
The other sites use narrower generated adapters. A separate search
for `Pk` followed by a capital, `PK_`, `pk_` and `puck::abi` finds
617 matching lines in 71 files. These lines give a search starting
point for manual hooks. They miss unqualified calls and include types,
so they cannot measure a complete conversion function.

Using the same roots and file types (`.c`, `.cpp`, `.cc`, `.h`,
`.hpp`, `.inc`), the original 402 files had 35,575 nonblank native
lines. The current 409 have 36,386. Nineteen files disappeared,
including the individual page renderers, widgets, old desktop receiver
path and old scene reader. Twenty-six files were added, including the
presenter, live worker adapters, storage and measurement code. This
repository-wide count includes tools and independent libraries. It
does not give the composition of a firmware image. **The migration
increased total source to maintain.** The gains are shared behavior,
independent tests, isolation of unsafe access and removal of alternate
decision paths. Use the [release and timing results](rust-results.md)
to judge the product separately.

### Ten changes during migration

These are observed changes during the switch. They include the one-time
cost of introducing a capability. For sizes below read RV32 first and
Windows x64 second. A single size applies to both. These are final record
sizes, excluding data borrowed for one call.

| Change and users | Shared edit and native responsibility | How to check |
| --- | --- | --- |
| Volume in the live room | A ticket and monotonic observation replaced the previous level decision. The worker still matches the receiver and reads back after delivery. The observation is 32 bytes. | Replay, blocked level, lost reply and one peer write |
| Scene sequencing for live and plan | `PkScene` is 296 / 392 bytes with borrowed arrays. The generated enum checks and native planner changed. No new per-switch function. | Replacement, late samples, optional switch and CLI comparisons |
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
| Add a receiver sample rate used by policy | Layout and units | A borrowed string grows `PkReceiver` from 72 to 80 / 112 to 128. `PkEvaluation` embeds two, growing from 152 to 168 / 240 to 272. Update typed conversion, missing readings and comparison. |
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
