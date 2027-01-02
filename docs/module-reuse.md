# Reusing the puck's components in other remotes

The application, portable libraries, equipment clients and rendering code
live in one [Cargo workspace](../rust/README.md). Keep library candidates
private in this repository. A future split should copy an existing crate,
its declared dependencies and examples. The application can then change
a dependency location without changing its behavior.

## ESP-IDF clients outside the checkout

From a shell with ESP-IDF 6.1, the [Rust toolchains](../rust/README.md)
and ESP-EMU available, pick a new path outside the repository.

~~~powershell
python -B tests/module_reuse/device.py C:\local\puck-kiosk --emu "$env:ESP_EMU_DIR"
~~~

[The exporter](../tests/module_reuse/device.py) writes the
[kiosk](../tests/module_reuse/device/rust/kiosk/src/lib.rs) project, the
player client and its transitive local dependencies, the lockfile, build
pins, generated interface recipe and the streaming identity adapter. It
refuses to overwrite an unrelated project. Omit `--emu` to build only.
The example omits HTTP, the room configuration, graphics and LVGL.
Use the same `puck_link_rust` and `puck_sdk_headers(players)` calls in
[the sample IDF component](../tests/module_reuse/device/main/CMakeLists.txt).
The device takes responsibility for routing, authorization, pairing, task
lifetimes, credentials, clocks and the network interface.

## What worked outside the checkout

| Unit | Dependencies and boundary | Check |
| --- | --- | --- |
| [Ten leaf libraries](../rust/libs/) | Safe Rust, no std, no SDK, no product include or build script | `python -B rust/check.py` |
| [Network clients](../rust/clients/) and [HID](../rust/hid/) | Explicit local crates and registry dependencies. Host and P4 transports are selected by target. | `python -B tests/module_reuse/export.py` |
| [Independent applications](#independent-applications) | A zone display, a HEOS indicator and a round photo booth timer. Each has its own Cargo root. | `python -B tests/module_reuse/export.py --app booth` and the two checks below |
| [Dial](../rust/app/dial/) and [panel](../rust/app/panel/) | Dial, touch regions, panel and `itoa`. The optional graphics feature uses external LVGL. | `python -B tests/module_reuse/export.py --face` |
| [Read-only receiver monitor](../rust/app/monitor/) | Dial, touch regions and receiver values. The example needs no equipment or configuration. | `cargo run --manifest-path rust/Cargo.toml --locked -p puck-monitor --example observer` |
| [Desktop views](../rust/desktop/) | Panel, configuration, simulator, receiver monitor, public defaults and host adapters. No live controller, product or SDK build. | `python -B tests/module_reuse/export.py --desktop` |
| [Device services](rust-modules.md#saved-settings-and-firmware) | Host flash, directory and client fixtures plus factory inputs. No controller, panel, simulator, firmware, Webmin bundle or SDK. | `python -B tests/module_reuse/export.py --services` |
| [P4 kiosk](../tests/module_reuse/device/) | IDF, Rust std, client graph, two C adapters | Build and optional boot above |
| [Raw IR search](../rust/libs/ir-match/README.md) | Safe Rust with an allocator, ir-records, crc32fast and an optional picker filter | [Pinned replay](../rust/libs/ir-match/README.md#replay) and [P4 measurements](../modules/closet_ir/tests/direct/README.md#measure-raw-matching) |
| [IR picker](../rust/libs/ir-picker/) | Separate host crate, optional CXX bindings and external Beamhound | `python -B rust/check.py --beamhound` and `ir_picker` in the desktop suite |

The packaging test builds each leaf as a copied directory, runs examples,
builds a bare-metal RISC-V library, creates a local Cargo package, unpacks
it and repeats the checks. The host exports run from temporary projects.
The graphics example requires CMake, a native compiler and the LVGL source.
The first run can download pinned dependencies. No step publishes a crate.

## Small independent libraries

Use one crate directory as the extraction unit. Copy its manifest,
README, source, examples and tests if present. Keep the IR picker's
build script and bridge headers with its source. No other local crate,
workspace manifest, product layout, network credentials or hardware
configuration is required for these eleven. The nine core libraries do
not need an allocator in their default configurations. The optional
`avr-control/alloc` feature adds owned receiver readings and volume
receipts. The room and protocol client pass those types directly.
The IR filter and handset artwork use `alloc`. The P4 product uses `std`.

| Crate and runnable example | What the caller supplies | What the library does |
| --- | --- | --- |
| [avr-control](../rust/libs/avr-control/examples/confirm.rs) | Parsed receiver fields and an intended command | Check the source and whether readback confirms the change |
| [bounded-json](../rust/libs/bounded-json/examples/read.rs) | JSON or JSONC bytes, byte storage and token slots | Parse within fixed caller limits |
| [confirmed-volume](../rust/libs/confirmed-volume/examples/knob.rs) | Limits, dial steps and observed levels | Choose a bounded change and track its confirmation |
| [guarded-sequence](../rust/libs/guarded-sequence/examples/pump.rs) | Samples, gate duration and retry budget | Decide when another action is allowed |
| [handset-artwork](../rust/libs/handset-artwork/examples/compact.rs) | A local SVG, button spans and visibility | Remove hidden keys, fit rows and return matching polygon shifts |
| [home-observer](../rust/libs/home-observer/examples/poll.rs) | Per-entity poll results and time | Schedule the next observation independently |
| [ir-records](../rust/libs/ir-records/examples/capture.rs) | Borrowed signed pulses, length and source evidence | Validate a press, separate explicit gaps and keep exact button references |
| [media-keys](../rust/libs/media-keys/examples/clicker.rs) | HID events and device identity | Match presses, releases and navigation keys |
| [player-wire](../rust/libs/player-wire/examples/player.rs) | Packet data and caller-owned buffers | Frame or read player messages |
| [touch-regions](../rust/libs/touch-regions/examples/machine.rs) | Polygons, view geometry and a point | Project the point and identify a hit |
| [ir-picker](../rust/libs/ir-picker/examples/filter.rs) | Ranked candidate sets and known keys | Filter candidates and identify useful follow-up buttons |

To try a local dependency in a different Cargo application, copy
`rust/libs/touch-regions` to a sibling directory and use

~~~toml
[dependencies]
touch-regions = { path = "../touch-regions" }
~~~

Use the same layout with the selected crate name. Run its examples from
inside the copied crate. The [package check](../rust/check.py) repeats
the host tests and examples after unpacking a local `.crate` and builds
each library for `riscv32imafc-unknown-none-elf`. This checks compilation.
A firmware consumer supplies the runtime and any allocator.

For [handset artwork](../rust/libs/handset-artwork/) the default library
reads SVG with `roxmltree`. Give it the upper and lower limit of each
button in drawing coordinates. The optional `map` feature adds
`serde_json` for editing the image and polygons together. Both builds
are checked before and after packaging. The caller owns visibility
choices, metadata checks, storage and rendering.

The [IR picker](../rust/libs/ir-picker/README.md) resolves optional CXX
packages through Cargo. The default filter compiles without C++ or
Beamhound. To verify the desktop matcher too, set `BEAMHOUND_SOURCE` to
the pinned external checkout, open a C++17 build shell and run

~~~powershell
python -B rust/check.py --beamhound
~~~

This also runs the picker tests and README example against the unpacked
package. The external matcher source and IR database stay outside it.
The crates remain private. These checks do not publish packages or
decide their distribution terms.

[json-values](../rust/libs/json-values/) belongs to the larger graph. It
converts a bounded token view to an owned `serde_json::Value` and shares
the common field readers. Copy `bounded-json` alongside it. The caller
sets the input limits. The network buffer policy stays with the clients.
The [dependency map](rust-modules.md) describes which parts of the
application can be built without any transport or SDK.

## How to compose a remote

### Denon receiver

Use [avr-control](../rust/libs/avr-control/) for commands, settings, main
zone checks and readback. [denon-client](../rust/clients/denon/src/lib.rs)
adds HTTP, XML parsing, diagnostics and guards. Read status freely. Before
sending a write, check the expected zone, cancellation and deadline.
A lost response is uncertain. Read back the result before deciding what
to do next.

For a display with its own transport use the
[read-only example](../rust/app/monitor/examples/observer.rs). Supply an
initial dial face and one clock in milliseconds. Begin a read when you
dispatch it. Finish with a receiver reading or a failure and advance the
clock while idle. Only enable `step` if the application runs the separate
guarded trial. To take just the observer copy `app/monitor`, `app/dial`,
`libs/avr-control` and `libs/touch-regions` with their paths intact.
For an observer-only split, omit the step module, its dial adapter,
feature declaration and two optional dependencies together. To take
the package unchanged include the trial's dependency folders as well.
Cargo resolves optional paths even when the code is not compiled.

### LG webOS

The [webOS client](../rust/clients/players/src/webos.rs) shares the
[LAN transport](../rust/clients/players/src/). Keep the TV credential, address,
generation, pairing prompts and foreground policy in the consumer. Reconnect
to observe the current state. Never resend a key automatically.

### Android TV and player data

[Android TV](../rust/clients/players/src/android.rs), [HEOS](../rust/clients/players/src/heos.rs)
and [Cast](../rust/clients/players/src/cast.rs) share the transport. [player-wire](../rust/libs/player-wire/)
owns the portable packet rules. The application selects the player based on
the actual receiver input and TV port, and drops commands when authority
changes.

### Home Assistant

[home-observer](../rust/libs/home-observer/) handles observations. The
[client](../rust/clients/assistant/src/lib.rs) supplies the network operations.
Entity assignment, credentials and permission to write remain explicit
consumer decisions. The puck's [equipment task](../rust/app/equipment/src/drivers/assistant.rs)
is one example. Other devices keep working while HA is offline.

### IR and Bluetooth

Use [media-keys](../rust/libs/media-keys/) and [hid-input](../rust/hid/)
without the simulator. Keep device selection and radio-specific setup in
the application. The optional [IR picker](../rust/libs/ir-picker/) is a
host-side tool. Packaged IR commands and illustrated remote profiles are
separate from that tool.

### Scenes, buttons and the screen

[confirmed-volume](../rust/libs/confirmed-volume/) and
[guarded-sequence](../rust/libs/guarded-sequence/) advance from explicit
time and observations. The consumer executes any requested operation once
and hands back its receipt. [bounded-json](../rust/libs/bounded-json/)
and [touch-regions](../rust/libs/touch-regions/) require no filesystem.
For a dial, copy [the model](../rust/app/dial/) and
[touch regions](../rust/libs/touch-regions/). Add [the panel](../rust/app/panel/)
and `itoa` for page drawing and hit testing. [The input example](../rust/app/panel/examples/input.rs)
uses no native libraries. With the `graphics` feature, [the panel example](../rust/app/panel/examples/press_release.rs)
also exercises LVGL drawing, invalidation and release handling. Keep the
files named in `PANEL` in [the export script](../tests/module_reuse/export.py)
for that build. The [embedding guide](../src/README.md) shows how to supply
a display, feed contacts and implement the dial interface.

### Pairing, firmware and host services

The [Webmin package](../rust/app/webmin/) needs just the policy and
JSON values packages and their dependencies. The [request tests](../rust/app/webmin/tests/requests.rs)
use a small mock credential verifier and a clock supplied by the caller.
The session and cooldown code requires no SDK, TLS or graphics.
The [network policy](../rust/app/policy/src/network.rs) validates local
addresses separately so a device can use it without Webmin.
The routes and response formats are specific to this application.
Keep the browser bundle and credentials in the host application.

The [update package](../rust/app/update/) has no local dependencies.
Its release format and USB protocol are specific to the puck. An external
owner supplies a target and incremental digest operations. The host
[example target](../rust/app/update/tests/update.rs) uses an in-memory
slot, and the board [adapter](../rust/app/product/src/device/update/esp.rs)
owns ESP-IDF calls. The [integration guide](../modules/firmware_update/README.md)
covers handoff, interruption and local approval.

The product's [board integration](../rust/app/product/src/board/) and
[device services](../rust/app/product/src/device/) include the puck's
policy and flash layout. A reusable library must not depend on either.
Keep test fixtures in explicit features. Use a synthetic peer to reproduce
disconnection and late replies without physical equipment.

## Recommended order

1. Start with an independent consumer and the smallest applicable leaf.
2. Add a shared client or panel only when its APIs and dependencies fit.
3. Keep credentials, approvals and storage in the consuming product.
4. Exercise the detached build, packaging, dependency check and the full
   puck consumers before considering a split. Review the upstream licenses,
   name and public API before any release.

## Independent applications

Run one example from the repository root. The default export also runs
all three. Use the pinned [Rust toolchain](../rust/rust-toolchain.toml)
and a populated Cargo cache. Rust 1.99.1 and Python 3.11 were used on
Windows. These are edition 2024 applications and consume the local 0.1.0
crates. The examples need no room setup or credentials.

~~~powershell
python -B tests/module_reuse/export.py --app zone
python -B tests/module_reuse/export.py --app progress
python -B tests/module_reuse/export.py --app booth
~~~

Each [application](../tests/module_reuse/apps/) has its own Cargo root.
The [exporter](../tests/module_reuse/export.py) follows the local paths
in its manifest and copies that source set to a temporary directory
outside the checkout. The copy contains no parent Cargo workspace, product
crates, SDK or room settings. Cargo prunes a copy of the project lockfile
offline. The program runs with `--locked`. The commands leave the original
lockfile and the user's equipment alone.

### A receiver display

[Zone display](../tests/module_reuse/apps/zone/src/main.rs) uses
`denon_client::Receiver::new(host, expected_model, port)` and
`read_zone()`. It reads an active input at -43 dB, loses a reply partway
through the body, rejects an unexpected model and reads standby after
the intended receiver returns. Clear the display on `None`. Only a valid
zone can report standby. A model match cannot distinguish two units of
the same model.

The example uses WinHTTP and an ephemeral IPv4 loopback port. Its server
accepts only an identity read and the read-only zone POST. It checks every
request in order. WinHTTP cannot guarantee reuse of a physical connection,
so the client identifies the receiver again on every sample. Enable the
`fixtures` feature for this synthetic server. An ESP-IDF application uses
the HTTP adapter and supplies its own approved receiver address.

### A playback indicator

[Playback indicator](../tests/module_reuse/apps/progress/src/main.rs)
passes a recorded `Read + Write` stream to
`player_clients::heos::Observer::connected`. It checks the exact discovery,
subscription and read requests. The receiver is the second entry in the
list. The first session ends mid-line. A new observer discovers a different
player ID at the same address, with no inherited position or duration.

On ESP-IDF use `Observer::open` to connect to port 1255. On other hosts
provide a fresh connected stream with short, bounded I/O. The caller
chooses the address, cancellation rule and retry schedule. Call `poll`
periodically. `Ok(None)` means no complete update, including idle or
fragmented input. `Ok(Some(progress))` is a report. An error ends the
session. Clear the indicator, drop the observer and reconnect only if
observation is still wanted. Discovery and initial state have separate
five-second deadlines. A quiet subscription checks the state after eight
seconds. No playback commands are sent.

### A round photo booth timer

[Photo booth](../tests/module_reuse/apps/booth/src/main.rs) combines
`touch_regions::controls` and `guarded_sequence`. The application picks
the sector labels, clockwise angles, center-relative pixels, contact
policy and monotonic milliseconds. Touch and release must hit the same
button. The center cancels a pending countdown. A new shot has a new
ticket, so stale focus and file events cannot complete it.

The booth requires two or five seconds of stable focus and a sample
started at or after the end of that interval. `hold` checks the interval,
`Window` bounds the operation and `Budget` allows one exposure. Missing
file confirmation never causes another exposure. No display library,
transport, allocator feature or room model is needed by the two crates.
The intended input, focus state and file receipt belong to the booth.
AV routes and equipment policy stay in the puck.

### Before a separate release

Keep these packages private here. Preserve the source history and
authorship of each crate. Decide its license and attribution with the
owners. Review any copied fixtures, protocol references, adapters and
third-party notices with the exact dependency versions selected for the
release. Use synthetic examples and exclude household data, vendor artwork,
credentials and local build output. Test the packaged sources in the puck
and the independent application after replacing local paths.

## Headless examples

From `rust/` run these examples with no equipment or network access.

~~~powershell
cargo run --locked -p denon-client --example remote
cargo run --locked -p assistant-client --example switch
cargo run --locked -p hid-input --example gatt_press
~~~

The [receiver](../rust/clients/denon/examples/remote.rs) builds a command
and parses an XML reply. The [switch](../rust/clients/assistant/examples/switch.rs)
checks the two states separately. The [HID example](../rust/hid/examples/gatt_press.rs)
replays a repeated notification and checks for one press and one release.
The [host export](../tests/module_reuse/export.py) stages each in its
own directory. It also tests the [kiosk](../tests/module_reuse/device/rust/kiosk/src/lib.rs)
with an offline transport. Compiling the same example for ESP-IDF
checks the generated header, C adapter and real transport together.

### Dependencies to take with each client

| Consumer | Local packages alongside the client | Platform |
| --- | --- | --- |
| `denon-client` | `avr-control` and `media-transport` with `http` | [Request adapter](../rust/bridge/http.c) on ESP-IDF or WinHTTP on Windows |
| `disc-client` | `player-wire` and `media-transport` with `http` | Same request adapter. Read-only Panasonic status, with a separate [loopback check](../rust/clients/disc/src/tests.rs). |
| `assistant-client` | `home-observer`, `json-values` with `packet`, `bounded-json` and `media-transport` with `http` | Same request adapter. The application supplies the trusted server and token. |
| `player-clients` | `player-wire`, `json-values` with `packet`, `bounded-json` and `media-transport` | [Stream and identity adapter](../rust/bridge/identity.c) on ESP-IDF or recorded replies for host tests |

Cargo selects the registry dependencies from each manifest. The receiver
uses `roxmltree` and `httparse` and has no JSON dependency. A `player-clients`
build has no WinHTTP or ESP HTTP adapter. The three HTTP clients can
share `puck_sdk_headers(http)`. Use `puck_sdk_headers(players)` with only
the streaming adapter. Use `product` for the full puck.

Keep one lockfile when testing several candidates. Preserve relative
paths for an in-tree checkout. A later split can replace the local
paths with released versions. There is no umbrella client to fork or
compatibility layer to maintain.
