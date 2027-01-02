# Media puck Rust workspace

The same Rust application starts at `app_main` on the Waveshare P4 and the
live ESP-EMU target. It owns pairing, saved state, protocol clients, the
room task, Webmin, input and drawing decisions. ESP-IDF starts the chip and
links the final executable. LVGL draws into the display buffers. Windows
supplies optional development tools and a host for the virtual board.
The physical puck needs no PC.

## Prepare once

Use rustup in the build shell. On Windows install the x64 MSVC build tools,
CMake 3.24+ and Python 3.11+ first. From the repository root run

~~~powershell
rustup toolchain install 1.99.1 --profile minimal --component rustfmt,clippy --target riscv32imafc-unknown-none-elf
rustup toolchain install nightly-2026-07-01 --profile minimal --component rust-src
Set-Location rust
cargo fetch --locked
cargo fmt --all --check
cargo test --workspace --locked
python -B check.py
~~~

The [toolchain file](rust-toolchain.toml) pins the host compiler.
The bare-metal target in that file covers the nine core libraries,
handset artwork and the independent IR filter. The puck application uses `std`, including threads, reference
counting and collections. [The firmware build](bridge/cargo.cmake) uses the
nightly pin from [versions.json](../third_party/versions.json) to build
`std` for `riscv32imafc-esp-espidf`. Keep rustup on PATH in the activated
ESP-IDF shell. The first P4 build also needs the compiler's standard library
sources and build dependencies. The build selects the ESP-IDF libc ABI,
including the picolibc file flags, for the whole Cargo build.

The workspace [lockfile](Cargo.lock) pins registry crates. Keep it in Git.
Cargo caches downloaded sources outside this checkout. Once populated,
use `--offline` or set `CARGO_NET_OFFLINE=true`. Building from an unrelated
folder with `--manifest-path` can select the wrong rustup toolchain. Run
Cargo in this directory or specify `+1.99.1` explicitly.

## Where to change code

| Directory | Role |
| --- | --- |
| [libs](libs/) | Nine core libraries including [IR records](libs/ir-records/), the [raw infrared matcher](libs/ir-match/), the shared JSON conversion crate, [handset artwork](libs/handset-artwork/) and an IR filter. The filter's optional desktop matcher uses a generated CXX bridge to external Beamhound. |
| [hid](hid/) | HID descriptors, keyboard and media input. |
| [clients](clients/) | Separate Denon, Home Assistant and player packages. Only Denon and Home Assistant enable HTTP in the shared transport. |
| [app/policy](app/policy/src/) | Room decisions, delivery permissions, gesture commands, documents and scene policy. |
| [app/dial](app/dial/) | Face, keys, geometry, navigation, physical contacts and keyboard input. |
| [app/panel](app/panel/src/) | Page plans, touch targets, damage tracking, display lists and the optional LVGL widget. |
| [app/config](app/config/src/) | Public files, validation, factory layouts, handset binding and edits. |
| [app/room](app/room/src/) | Room decisions, worker commands, readings and optional public reports. |
| [app/controller](app/controller/src/) | Live dial, Webmin view, handset state and optional room replay. |
| [app/monitor](app/monitor/src/) | Read-only receiver polling, player attachment and an optional guarded trial. |
| [app/sim](app/sim/src/) | Synthetic equipment, input and rehearsal. |
| [tools](tools/src/) | Offline validation, plan inspection and scene simulation commands. |
| [app/profiles](app/profiles/src/) | Saved device profiles, credentials, private enrollment and typed subscriptions. |
| [app/equipment](app/equipment/src/) | Worker queues, device drivers, observations, pairing replies and cancellation. |
| [app/storage](app/storage/src/) | Document transactions, handset banks, removable drive import and recovery. |
| [app/update](app/update/src/) | Firmware identity, transfers, USB framing, approval and boot policy. |
| [app/webmin](app/webmin/src/) | Login, session expiry, typed routes, dial tags and setup window rules. |
| [app/product](app/product/src/) | Device assembly, SDK handles, task lifetimes, HTTPS, firmware trials and P4 entry points. |
| [desktop](desktop/src/) | Windows simulator, CLI clients, offline input and visual checks. |
| [checks](checks/src/) and [probes](probes/src/) | Host benchmarks, example programs and standalone P4 integration probes. |
| [bridge](bridge/) | Header generation, CMake integration and the narrow C calls that need SDK types, inline functions, callbacks or macros. |

See [the dependency map](../docs/rust-modules.md) for change examples.
The configuration build script embeds public wheel files and compiles
setup layouts. The storage build script packs the factory handset pairs.
The product build script packs the target's Webmin assets.
User records and credentials are loaded on the device.
Keep reusable libraries independent of product settings, file locations and
the SDK. Do not include vendor source in this tree.

## Build and check

- From the repository root, `.\run.ps1 -Test` builds the complete native
  suite with graphics. CMake supplies the external libraries to Cargo.
  [Core and plan builds](../README.md#build-and-test) omit graphics.
- In this directory `cargo test --locked -p puck-equipment --test equipment`
  runs the device queue with real threads and synthetic drivers. The
  live dial tests run with
  `cargo test --locked -p puck-controller --features recording --test contacts --test routes`.
- `cargo test --locked -p puck-policy --lib network::` runs the lease
  checks and [simulated Wi-Fi outages](../docs/network-recovery.md#repeating-the-checks).
- `cargo test --locked -p puck-webmin` checks session handoff, input limits
  and request ordering. Run `cargo test --locked -p puck-controller --lib view::readers`
  for delayed readers and public history.
- `cargo test --locked -p puck-storage -p puck-update` runs the flash,
  directory and firmware transfer tests with no P4 driver. To test the five
  service packages outside the source tree, run
  `python -B ../tests/module_reuse/export.py --services`.
- `python -B check.py --graph-only` checks manifests and resolved package
  dependencies without compiling examples. The native suite runs it as
  `rust_boundaries`.
- `python -B check.py --individual` checks the same graph, then runs
  Clippy for the default targets and tests of each package separately.
  It needs the host Clippy component and cached dependencies. This finds
  tests that happen to rely on a feature enabled by a different package
  in a workspace build. For instance, the dial tests use the optional
  simulator dashboard. The command-line tools leave that feature off.
- `python -B check.py` validates the workspace boundaries, extracts each
  small library to a temporary project, exercises its examples, builds
  for RISC-V, packages it locally and repeats against the package contents.
  Use `--beamhound` with `BEAMHOUND_SOURCE` and a C++17 compiler to run
  the packaged matcher as well. Nothing is published. [Independent exports](../docs/module-reuse.md)
  cover larger dependency groups and the panel.
- `python -B ../tests/migration/drift.py` checks that C declarations are
  generated once per signature for each scope. Unsupported signatures and
  inconsistent declarations must fail. Change the Rust SDK declarations
  and [generator](bridge/generate.py) together. The adapters include the
  generated header. C compilation checks the definitions.
- Use the [firmware instructions](../hardware/README.md) for the target
  profiles. From an activated ESP-IDF shell run
  `python -B tests/migration/firmware.py` from the repository root after
  building both ordinary live and unsigned release images. This checks
  application ownership, link profiles, target ABI, header equality and
  update-slot capacity.
- Run [the quick benchmarks](../docs/benchmarks.md) on a quiet host.
  Physical display, Wi-Fi, USB cable and timing qualification remain
  separate from emulation.
