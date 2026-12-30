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
The bare-metal target in that file is for the eight independently packaged
libraries. The puck application uses `std`, including threads, reference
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
| [libs](libs/) | Eight safe, dependency-free libraries and the optional host IR picker. The picker uses a generated CXX bridge to external Beamhound. |
| [hid](hid/) | HID descriptors, keyboard and media input. |
| [runtime](runtime/) | Receiver, webOS, Android TV, Cast, HEOS, Home Assistant and network clients. |
| [app/policy](app/policy/src/) | Room decisions, delivery permissions, input, layout, pages, documents and scene policy. |
| [app/panel](app/panel/src/) | Touch, damage tracking, display lists and the optional LVGL widget. |
| [app/product](app/product/src/) | Configuration, equipment queue, live dial, simulator, device services, Webmin and P4 entry points. |
| [desktop](desktop/src/) | Windows simulator, CLI clients, offline input and visual checks. |
| [checks](checks/src/) and [probes](probes/src/) | Host benchmarks, example programs and standalone P4 integration probes. |
| [bridge](bridge/) | Header generation, CMake integration and the narrow C calls that need SDK types, inline functions, callbacks or macros. |

The product build script compiles the selected public configuration and
embeds public assets. User records and credentials are loaded on the device.
Keep reusable libraries independent of product settings, file locations and
the SDK. Do not include vendor source in this tree.

## Build and check

- From the repository root, `.\run.ps1 -Test` builds the complete native
  suite with graphics. CMake supplies the external libraries to Cargo.
  [Core and plan builds](../README.md#build-and-test) omit graphics.
- In this directory `cargo test --locked -p puck-product --test equipment`
  runs the device queue with real threads and synthetic drivers. The
  `contacts` and `routes` suites exercise the live dial without a display.
- `python -B check.py` validates the workspace boundaries, extracts each
  small library to a temporary project, exercises its examples, builds
  for RISC-V, packages it locally and repeats against the package contents.
  Nothing is published. [Independent exports](../docs/module-reuse.md)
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
