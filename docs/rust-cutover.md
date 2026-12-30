# Rust application cutover

The Waveshare P4 runs the room. A phone connects directly to Webmin.
Pairing, credentials, scenes, equipment protocols and update approval
work on the device. The optional Windows simulator and development
host can be removed from the household. An actual board and room still
need the [physical qualification](backlog.md#cutover-and-maintenance).

## Before

The [second pass](rust-consolidation.md) left C++ in charge of the
application and a generated interface to a Rust controller. This diagram
describes that measured baseline, preceding the final application port.

~~~mermaid
flowchart TD
    Phone[Phone and browser] --> Live[C++ Webmin and live room]
    Controls[Encoder and touch] --> Live
    Live --> Native[C++ device workers and protocols]
    Native --> SDK[ESP-IDF, lwIP, TLS and FreeRTOS]
    Live --> Config[C++ configuration, JSON and TinyXML-2]
    Live --> Ui[C++ presenter and handset drawing]
    Ui --> LV[LVGL and ThorVG]
    LV --> BSP[Waveshare drivers and panel]
    Live --> ABI[Generated session interface]
    Config --> ABI
    Ui --> ABI
    ABI --> Policy[Rust scenes, authorization, pages and parser]
    Policy --> Small[Rust libraries without std]
    Desktop[Windows simulator and tools in C++] --> ABI
    Desktop --> Ui
    Desktop --> Config
    Host[ESP-EMU host and network relay] --> SDK
~~~

## After

This diagram shows the cutover checkpoint. See [the current package
map](rust-modules.md) for the subsequent split. The desktop and firmware
now depend independently on the controller and room packages.

~~~mermaid
flowchart TD
    Browser[Webmin and puck view] --> Admin[Rust HTTPS handlers and projection]
    Input[Encoder and touch] --> Ports[C SDK adapters]
    Ports --> Board[Rust board startup and task ownership]
    Admin --> Board
    Board --> Product[Rust live dial, scenes, settings and updates]
    Product --> Queue[Rust device queues and cancellation]
    Queue --> Clients[Rust receiver, TV, Shield, Cast, HEOS and HA clients]
    Clients --> SDK[ESP-IDF, lwIP, TLS, FreeRTOS and TinyUSB]
    Board --> Ports
    Ports --> SDK
    Product --> Policy[Rust policy, layout, documents and gestures]
    Policy --> Leaves[Eight portable Rust libraries]
    Product --> Panel[Rust panel, touch and damage tracking]
    Panel --> Draw[Generated C declarations and LVGL adapter]
    Draw --> LV[External LVGL and ThorVG]
    LV --> BSP[Waveshare drivers and panel]
    Product --> Std[Rust std, serde_json, roxmltree, flate2 and hidparser]
    Desktop[Rust Windows tools and headless checks] --> Product
    Desktop --> Catalog[Rust IR picker and external Beamhound via CXX]
    Emu[ESP-EMU host, virtual flash and byte relay] --> Board
~~~

The physical release uses the hardware adapters. ESP-EMU substitutes
peripherals and a network relay. Both link `libpuck_product.a`, with
`app_main` in Rust, and use the same client and room implementations.
The browser JavaScript remains a client. Python setup tools, loopback
peers, data preparation and independent PC clients stay outside the
firmware. A household does not run any of those to control the puck.

## What changes when adding a feature

- A new scene condition, handset action, equipment readback or page normally
  changes Rust types and tests in [policy](../rust/app/policy/src/) and
  [product](../rust/app/product/src/). The old session event numbers, C++
  mirror types, packed control records and shared application arena are gone.
- Add a protocol to [the clients](../rust/clients/) and its live driver to
  [equipment drivers](../rust/app/equipment/src/drivers/). Client state
  belongs to that task. [The queue](../rust/app/equipment/src/)
  passes observations, cancellation and receipts. A blocked device does
  not hold the controller or display lock.
- New drawing that composes existing operations uses Rust pages and panel
  code. Only a new SDK operation needs a declaration and potentially C
  code. Keep callbacks, inline-only operations and vendor structure layout
  in [the adapters](../rust/bridge/). Rust declarations generate checked C
  prototypes, grouped by client, panel, HID probe and product. Run the
  [negative and repeat-generation checks](../tests/migration/drift.py).
- The Windows picker has an optional [CXX adapter](../rust/libs/ir-picker/src/bridge.hpp)
  to external Beamhound. [ESPHome history](../modules/closet_ir/esphome/iotorero_history/history.h)
  and its [host test](../modules/closet_ir/tests/ring.cpp) target the
  separate closet accessory. Neither component enters the puck firmware.
  No vendor source is checked in. The [pin catalog](../third_party/README.md)
  and Cargo lockfile describe the external inputs.
- Keep library candidates here with their own manifests, examples and
  fixtures. [Extraction](../rust/check.py) verifies eight small crates
  both as independent directories and as Cargo packages. The
  [separate consumers](../tests/module_reuse/) cover larger bundles.

The [post-translation review](rust-review.md) covers the Rust module
boundaries, checks and remaining native dependencies after this checkpoint.

## Measurements

For the later [four-build measurements](benchmarks.md#original-c-through-rust-cleanup)
and [byte accounting](benchmarks.md#why-the-images-end-up-almost-the-same-size)
see the control review. The figures below freeze the application port.

These are checkpoints for the complete application port, with the ordinary
live image and physical release configuration. Code counts allocated
executable ELF sections. The release file includes secure padding. Each
6 MiB slot must also fit one 4096-byte signing sector.

| Bytes | [Previous pass](benchmarks/after-consolidation.json) | Application port | Change |
| --- | ---: | ---: | ---: |
| Live executable | 2,631,522 | 2,552,510 | -79,012 |
| Live image | 4,383,968 | 3,888,048 | -495,920 |
| Release executable | 2,947,164 | 2,922,000 | -25,164 |
| Release before signing | 4,784,128 | 4,390,912 | -393,216 |
| Signed release | 4,788,224 | 4,395,008 | -393,216 |
| Free per signed slot | 1,503,232 | 1,896,448 | +393,216 |

This includes work on storage, application features, dependencies and
SDK configuration. [The separate size study](std-footprint.md) controls
more of those variables. A language change alone does not account for
the image delta.

| Tokei code lines | Before this port | Application port |
| --- | ---: | ---: |
| Rust | 29,509 | 89,408 |
| C++ implementation | 42,442 | 46 |
| C++ headers | 64 | 110 |
| C implementation | 194 | 1,484 |
| C headers (including C++ stored as .h) | 9,065 | 204 |

Run `tokei --exclude build` on clean source trees. Rust is 98.0% of the
combined code lines in these five rows at the cutover. Counts include
tools, tests, feature variants and formatting. They exclude downloaded
sources and build outputs. They do not measure flash usage or runtime.

## Verification

- Full Windows CMake and CTest run with graphics, Beamhound and optional
  client environments. All 47 entries passed, including the Cargo suite.
  The 68 original simulator captures matched exactly. Ten picker captures
  extend the set. The panel tests also compare whole and partial LVGL
  draws at 50, 96, 128 and 466 rows.
- The original scene trajectories matched 12,989 decisions. The live
  player matrix covers 18,432 route combinations. Handset tests cover
  672 delivery combinations, cancellation, loss and map invalidation.
  The host worker tests use two independently stalled device drivers.
- Both RAM display fixtures ran in ESP-EMU. The standalone checks use
  synthetic equipment and disposable flash. The combined workload ran
  four clients, a delayed HA response, two viewers, a local gesture and
  three TV reconnects. A first attempt timed out at HTTPS setup while
  simultaneous builds were active. It passed unchanged on a quiet host.
- The signed update rehearsal covers both slots, a truncated transfer,
  a damaged signature, approval, rollback, recovery and a full 6 MiB
  transfer. The pinned USB uploader passed cancellation, timeout and
  lost-reply checks. Test keys belong only in the isolated emulator.
- The [link check](../tests/migration/firmware.py) verifies the target
  ABI, the Rust entry point, selected C adapters and slot capacity.
  [Build instructions](../rust/README.md) and [benchmarks](benchmarks.md)
  describe how to repeat the checks. Virtual time cannot establish
  physical frame rate, touch latency, electrical behavior or Wi-Fi
  performance. Never flash an emulator image on a real board.
