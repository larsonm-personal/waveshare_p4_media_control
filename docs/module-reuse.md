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
client crates and their transitive local dependencies, the lockfile, build
pins, generated interface recipe and small HTTP and identity adapters. It
refuses to overwrite an unrelated project. Omit `--emu` to build only.
The standalone example needs neither the room's configuration nor LVGL.
Use the same `puck_link_rust` and `puck_sdk_headers(clients)` calls in
[the sample IDF component](../tests/module_reuse/device/main/CMakeLists.txt).
The device takes responsibility for routing, authorization, pairing, task
lifetimes, credentials, clocks and the network interface.

## What worked outside the checkout

| Unit | Dependencies and boundary | Check |
| --- | --- | --- |
| [Eight leaf libraries](../rust/libs/) | Safe Rust, no std, no SDK, no product include or build script | `python -B rust/check.py` |
| [Network clients](../rust/runtime/) and [HID](../rust/hid/) | Explicit local crates and registry dependencies. Host and P4 transports are selected by target. | `python -B tests/module_reuse/export.py` |
| [Policy](../rust/app/policy/) and [panel](../rust/app/panel/) | Policy and its leaves, panel and optional graphics feature, external LVGL | `python -B tests/module_reuse/export.py --face` |
| [P4 kiosk](../tests/module_reuse/device/) | IDF, Rust std, client graph, two C adapters | Build and optional boot above |
| [IR picker](../rust/libs/ir-picker/) | Separate host crate, optional CXX bindings and external Beamhound | `ir_picker` in the desktop suite |

The packaging test builds each leaf as a copied directory, runs examples,
builds a bare-metal RISC-V library, creates a local Cargo package, unpacks
it and repeats the checks. The host exports run from temporary projects.
The panel requires a CMake C and C++ environment and the LVGL source.
The first run can download pinned dependencies. No step publishes a crate.

## How to compose a remote

### Denon receiver

Use [avr-control](../rust/libs/avr-control/) for commands, settings, main
zone checks and readback. [media-clients](../rust/runtime/src/denon.rs)
adds HTTP, XML parsing, diagnostics and guards. Read status freely. Before
sending a write, check the expected zone, cancellation and deadline.
A lost response is uncertain. Read back the result before deciding what
to do next.

### LG webOS

The [webOS client](../rust/runtime/src/lan/webos.rs) shares the
[LAN transport](../rust/runtime/src/lan/). Keep the TV credential, address,
generation, pairing prompts and foreground policy in the consumer. Reconnect
to observe the current state. Never resend a key automatically.

### Android TV and player data

[Android TV](../rust/runtime/src/lan/android.rs), [HEOS](../rust/runtime/src/lan/heos.rs)
and [Cast](../rust/runtime/src/lan/cast.rs) share the transport. [player-wire](../rust/libs/player-wire/)
owns the portable packet rules. The application selects the player based on
the actual receiver input and TV port, and drops commands when authority
changes.

### Home Assistant

[home-observer](../rust/libs/home-observer/) handles observations. The
[client](../rust/runtime/src/assistant.rs) supplies the network operations.
Entity assignment, credentials and permission to write remain explicit
consumer decisions. The puck's [equipment task](../rust/app/product/src/board/equipment/assistant.rs)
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
Use [the panel example](../rust/app/panel/examples/press_release.rs) to
exercise drawing, invalidation and release handling in an unrelated host.

### Pairing, firmware and host services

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

## Headless receiver example

[This Rust example](../rust/runtime/examples/remote.rs) builds and checks
a Denon path, parses a fixture and evaluates Home Assistant state. It
does not open a socket. From `rust/` run

~~~powershell
cargo run --locked -p media-clients --example remote
~~~

The [host export](../tests/module_reuse/export.py) runs the same example
after copying only the selected graph. Use it to detect accidental product
imports and files read from outside the crate.
