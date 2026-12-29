# Puck controller

Rust owns deterministic decisions. The physical board and ESP-EMU link the same
archive. ESP-IDF starts the app, C++ owns the serialized room and its device
workers, and LVGL owns display resources. Python here runs only during builds
and tests. No process on a PC is required to operate the board.

## Prepare once

Use the Windows MSVC x64 toolchain, Python 3.11+ and the existing native or P4
build environment. Install rustup, then run these from the repo root.

```powershell
rustup toolchain install 1.99.1 --profile minimal --component rustfmt,clippy --target riscv32imafc-unknown-none-elf
Set-Location rust
cargo fmt --all --check
cargo test --workspace --locked --offline
cargo clippy --workspace --locked --offline --all-targets -- -D warnings
cargo build --workspace --locked --offline --release --target riscv32imafc-unknown-none-elf
python -B bindings/test_contract.py
python -B check.py
```

The workspace needs no registry packages. The pin is local to this tree. Keep
rustup's bin directory on PATH in the shell launching CMake or the emulator.
The headless worker tests in core-only, the plan-only tools, the independently
embedded face and the P4 demos use the display profile. It supports dry
planning and public documents without a reverse call or equipment dispatch.
The full build links the device profile once per consuming executable.
Build the display profile alone with `cargo build -p puck-ffi --release --no-default-features --locked --offline`.
The standalone C++ leaf libraries still build independently.
The standalone display header `puck_transport.hpp` needs no protocol or
JSON library. The generated `puck_session.hpp` adds product-specific
mappings for device callers. With an existing native build,
return to the repo root and run

```powershell
cmake --build build --config Release --target worker_order session_tests receiver_adapter level_replay live_display sequence_compare sequence_variations room_compare regions_compare session_reentry handset_contacts picture_compare frame_contract page_compare gesture_compare face_example
ctest --test-dir build -C Release -R "worker_order|controller_session|receiver_adapter|level_replay|live_display|sequence_compare|sequence_variations|room_compare|regions_compare|session_reentry|handset_contacts|picture_compare|frame_contract|page_compare|gesture_compare|face_press_release" --output-on-failure
python -B tests/migration/drift.py
python -B tests/migration/incremental.py
node tests/migration/watch.mjs
build/Release/receiver_adapter.exe --timing
```

Run `python -B tests/migration/drift.py --p4` from the SDK environment.
For the reverse-call diagnostic, pass `-D PUCK_CHECK_ADAPTERS=ON` alongside
`-D PUCK_LIVE_ROOM=ON` to idf.py for an isolated live image. Boot the image
against the test peers. `Receiver adapter self-test 0` precedes Webmin startup.
Return the option to OFF for measurements. The board release excludes this
diagnostic. See [the test client](../tests/migration/receiver.cpp).

After building both firmware profiles in the SDK shell,
`python -B tests/migration/firmware.py` checks the final links and both slot
budgets. `python -B tests/migration/footprint.py` reports compiled P4 worker
sizes. Pass `--source` to measure an earlier checkout's header. Use `desktop/firmware/build.ps1 -LiveRoom -Check` with the usual
environment for the isolated equipment and Webmin checks. The linked release
and a successfully emulated device are separate results from a physical trial.

## Ownership and extraction

- `libs/` holds independent packages. Each has its own root manifest, tests,
  instructions and example applications. No application IDs, dynamic dispatch
  into the device, foreign records, hidden workspace dependencies or private
  fixtures. The library receives time, validated facts and intent as values.
  Keep application routing, policy and effects in `app/`.
- `check.py` enforces the dependency graph, copies only declared contents into
  a fresh temporary directory, rejects injected violations, builds examples and
  tests both the exported tree and a local Cargo package. Distribution is
  disabled. These modules derive from this project's implementations. Review
  authorship, licensing, names, documentation and data rights separately
  before any split or distribution.
- `app/ffi` is the only Rust crate allowed to touch foreign storage. The
  release static library uses core with abort on panic, no allocator and
  no runtime plugins. Host test binaries use the Rust test runtime. Native
  clients include no generated Rust headers.
- `bindings/contract.py` describes fields, units, producers, tags and the
  allowed native mappings. Edit the contract, not a generated file. Increment
  the rules revision for a change in shared interpretation. A choice of
  volume ceiling, batching window or label is application policy. It does
  not need a contract change.
- Cargo generates the paired sources into its own output directory.
  `compile.py` selects that exact build's archive and headers. The CMake
  output directory is `<build>/controller/<target>/<config>`. See `abi.json`
  there for every field offset, units, owner, signature and fingerprint.
  The manifest distinguishes ILP32 and LLP64 layouts for borrowed spans.
  The CMake target verifies file digests before a consumer builds. Delete
  a corrupted controller build directory and rebuild it from source.
  No generated sources or build outputs belong in version control.

## Policy boundaries

- [Confirmed volume](libs/confirmed-volume/README.md) owns half-dB and mute
  reconciliation. The session assigns operation IDs and absolute deadlines.
  [Guarded sequence](libs/guarded-sequence/README.md) separates an observation
  stamp from a stability interval and budgets an independent resource without
  knowing anything about the room.
- [Scene policy](app/policy/src/scene.rs) borrows one resolved plan and
  decides entry, linked power, off lead, input readiness, settling, conditional
  audio, replacement, retry and cancellation. Role slots are public indices.
  Each distinct switch in the existing 8192-byte file requires over 32 bytes
  before any groups. The limit of 256 includes every representable slot.
  The C++ loader owns the immutable plan and public labels. The common
  [scene adapter](../modules/room_sim/scenes/scene_planner.cpp) borrows
  the device session in live builds. A rehearsal owns its own DOCUMENTS
  session. Both use the same sequence, with time supplied by the caller.
  The Denon library compares the already typed observation with each
  requested option. Rust receives its three-way verdict, property, branch
  and setting slot, and chooses the next action.
- [Touch regions](libs/touch-regions/README.md) validates prepared integer
  shapes and projects them into caller-owned storage. The installed profile
  owns the mapping from nonzero slot to stable key ID. Artwork selection,
  footer fitting and SVG rendering stay with image_remote. Capture down,
  motion and release in the display callback. The room consumes those
  events under its own lock and checks the installed role and permissions
  again before sending a key.
- A pure reverse call, `pk_avr_eval`, batches at most 64 choices. The native
  library owns aliases, matches, eligibility and static string literals.
  Its generated adapter commits results after all conversions succeed. The
  Rust entry point checks UTF-8, discriminants, spans and buffer overlap.
  No verdict authorizes delivery. No library receives a session pointer.
- Switch samples carry a connection generation, slot, start and receipt.
  A new feed has a separate bounded result per observation. No delayed
  switch can complete a receiver operation. The task tracking a route checks
  the original generations both after preflight and before dispatch.

## Drawing and revisions

Each display owner sends a PLAN, with one active set of [generated
columns](bindings/pages.py). A controls-only pass can resolve new targets
before paint. The same [Rust planner](app/policy/src/pages.rs) emits the
operations for every view, including demos, update rehearsals and
private draft owners. See [how to add a view](../src/README.md#add-a-page).
The `pk_frame` projector owns validation, list
visibility, packing and remapping label offsets. Native LVGL owns font
metrics, damage rectangles, raster lifetime and panel submission. The web
command sink consumes the complete list, measured from the same raw inputs.

The six factories, dispatch calls and allowed Montserrat sizes come from
`PAINT` in [the contract](bindings/contract.py). An operation contains
eight initialized 32-bit words. The first stores the tag and a temporary
one-based row, removed on projection. The next two are signed x and y.
The generated operands name the remaining five. In TEXT the length is the
low half of the font word. Alignment and signed letter spacing occupy one
byte each. The upper half identifies an earlier label in the same row or
ungrouped run. A value of 65535 means independent positioning. Use the
host's raw width before substitution or fitting for relative positions.

1. Record into bounded staging storage. Submit SNAPSHOT with zero serial and
   surface and the loaded artwork's nonzero identity, or zero without art.
   A malformed source publishes nothing. The returned serial is session
   local. An immutable revision must use exactly that source. The session
   stores no native addresses.
2. Supply that serial and a PANEL or WEB surface. Provide disjoint, aligned
   live input and output arrays. All span lengths are **bytes**, including
   output capacities. Use null with zero length. On CAPACITY only `required`
   is written, in records except for text bytes. Resize within generated
   bounds and retry the same projection. Neither retry nor web projection
   applies a new input. No partially copied stream is presentable.
3. Resolve fonts and labels once per change. Only swap a completed picture.
   Keep text and the matching drawing callback alive through the last band.
   Finish any active viewer copy before reusing its memory. Each preview has
   its own session and scratch storage. The private login card is a separate
   local widget. No capture of arbitrary display layers goes to Webmin.

See [measurements](../docs/rust-results.md#recorded-presenter) and the
[negative boundary probes](../tests/migration/frame_contract.cpp).

## Caller modes

The generated owner also supports a restricted demonstration controller
and an isolated single-step receiver trial. Device mode refuses trial,
demo encoder and document requests. An editor or planner has its own
document session. A demo cannot issue a live level write. A trial can
only arm, dispatch and observe one fixed downward step. Neither permits
an external caller to install a credential. See the
[caller review](../docs/rust-ownership.md#caller-review) for the retained
native adapters and [interface counts](../docs/rust-ownership.md#size-of-the-interface).

## Session invariants

An owner checks the fingerprint, initializes a zeroed, aligned buffer,
submits ordered events under one lock, then destroys the same buffer once.
C++ pins the session. All inputs are immutable and all outputs are disjoint.
Both are valid until the call returns. No C++ object or borrowed reference
enters a deferred job. An invalid batch changes neither output nor pending
state. One effect is available per level event. A revoke has dedicated
capacity even if normal output is full. Zero means no operation. IDs increase
within a session and survive a wheel reset. Reconfiguration invalidates old
work. On shutdown, stop event producers and discard or drain all old jobs
before reusing storage. Do not reuse a C++ owner across processes.

The native worker binds the request to its device version and immutable
displayed facts. Poll start, reply receipt and current time are on the same
local monotonic clock. The post-write observation travels with that ticket.
A newer dashboard poll cannot confirm an older command. The last deadline
and cancellation check is inside the native receiver after preflight.
A lost response never resends a write. No wire or saved format contains
these private records. For measured results see [the migration record](../docs/rust-results.md).
