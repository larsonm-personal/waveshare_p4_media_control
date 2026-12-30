# What std costs on the P4

The release profile with Rust std, host-side address decoding and both parser
exercises fits in **4,578,816 bytes**. That leaves **1,712,640 bytes** in one
6 MiB OTA slot. The older C++ implementations are still linked in this
experiment. It measures the incremental cost while both are present. Use the
normal firmware benchmark for the current product image.

## Controlled relink, December 28, 2026 (Pacific time)

The comparison reuses the same live emulator linker script, partition table,
SDK configuration and C/C++ objects. Only the Rust static library and optional
linker roots change. All images use ESP-IDF 6.1 with section garbage collection,
Cargo release at optimization level 3, one codegen unit, thin LTO and aborting
panics. The byte count is the standalone app .bin produced by esptool, including
segment alignment and image metadata. The merged flash file, ELF debug data
and Cargo archive sizes would give different answers.

| Linked variant | Image bytes | Delta vs ESP-IDF core | Slot bytes free |
|---|---:|---:|---:|
| Existing live image | 4,358,480 | -53,056 | 1,932,976 |
| ESP-IDF target, core only | 4,411,536 | 0 | 1,879,920 |
| Standard library with default build-std features | 4,622,544 | 211,008 | 1,668,912 |
| Default std plus string and formatting exercise | 4,623,904 | 212,368 | 1,667,552 |
| Default std plus receiver XML | 4,677,776 | 266,240 | 1,613,680 |
| Default std plus JSON read and write | 4,692,944 | 281,408 | 1,598,512 |
| Default std plus both | 4,748,000 | 336,464 | 1,543,456 |
| Trace-only std | 4,452,352 | 40,816 | 1,839,104 |
| Trace-only std plus both | 4,578,816 | 167,280 | 1,712,640 |
| Trace-only std, size-tuned library | 4,450,528 | 38,992 | 1,840,928 |
| Trace-only std, size-tuned library plus both | 4,576,896 | 165,360 | 1,714,560 |

The starting live image used the stable bare-metal target. Relinking the
unchanged archive reproduced all 4,358,480 bytes, including SHA-256
`0fbaf603743e74ea1e3912be7dbc5b0d1065867f8b9b238a4a2c70cf2890d32e`.
The other rows use `nightly-2026-07-01` and `riscv32imafc-esp-espidf`.
The compiler and target change accounts for 53,056 bytes before enabling std.

## What was retained

- The core variant builds `core,compiler_builtins` and uses the existing panic
  handler. The std variants build `std,panic_abort` and use the standard panic
  path. The application code, event data, and C++ sources are otherwise fixed.
- A separate string exercise copies an unknown byte slice via
  `String::from_utf8_lossy` and formats the string and length. Its result
  crosses an optimization barrier.
- The XML exercise retains model, main zone, signal, input list and HDMI
  assignment parsing with `roxmltree` 0.21.3. The JSON exercise parses into a
  `serde_json` 1.0.157 value and writes compact and pretty forms with float
  round-trip support. Inputs are runtime slices. A linker root keeps the
  exercise functions and their results reachable without invoking them on boot.
- The trace-only run sets `-Z build-std-features=backtrace-trace-only`.
  This selects the trace-only feature in place of Cargo's default backtrace
  and unwind features. Decode addresses on the build host with the matching
  ELF. The extra `optimize_for_size` feature saved just 1,920 bytes with both
  libraries. Keep speed optimization for product code.

## How to interpret the figures

Default std added 211,008 bytes over core. The trace-only build reduced this
to **40,816 bytes**. Both parser exercises together added another 126,464
bytes in that configuration. Code sharing and linker alignment make the
combined delta more useful than adding individual archive sizes.

The ESP-IDF core image used 69,148 bytes of IRAM text, 16,122 bytes of DRAM
data and 36,024 bytes of DRAM BSS. The trace-only image with both exercises
used 69,320, 16,154 and 36,088 bytes respectively. That is 172 bytes more
IRAM text and 96 bytes more static DRAM. These measurements cannot predict
peak heap, stack, device timing or the final saving from deleting old parsers.
The release board image also carries different drivers and needs a separate
size check.

## Dependency options

The live baseline above has a second build with identical application
sources, app optimization and P4 target. The changes are the widget and
codec selections in [sdkconfig.live](../hardware/sdkconfig.live). It
linked at **4,234,432 bytes**, down **124,048 bytes (121.1 KiB)** from
4,358,480. This independent comparison uses the original firmware. Do
not add its savings to a later Rust link without remeasuring that link.

- The retained LVGL objects shrank by about 79 KiB. The dial uses draw
  primitives. Buttons, images, labels and a canvas remain enabled. Keep
  the SVG and ThorVG backends, seven gradient stops and the existing draw
  stack for real handset artwork. Keep the default theme for setup.
- The codec archive went from 75,011 to 39,220 retained bytes. The
  Waveshare Board Manager device table selects the ES8389 DAC and ES7210
  ADC. Keep those two drivers. Recheck the chip list for a different BSP.
- Ten Montserrat sizes total 361,895 bytes of linked sections. The 48 px
  font alone is 96,729. These are upper bounds, not projected savings.
  The large volume field can display a user-selected mute label. Any
  subset must cover the allowed label characters, signs, numbers, units,
  fallback and icons for each size. Test kerning and fitted pixel output
  with the same assets on desktop and P4. [LVGL's converter](https://github.com/lvgl/lv_font_conv)
  already supports glyph selection. Prefer an offline build step over
  carrying patched library source. Keep font decoding off the touch path.
- Do not infer that a large object in a size report is optional. For
  example, the companion radio image is a separate firmware payload.
  Linker string merging can also charge unrelated messages to a single
  archive. Use full linked image deltas for decisions.

The trace-only parser probe was relinked four ways. Input functions,
libraries, application objects, compiler and optimization were fixed.

| XML source positions | JSON float_roundtrip | Image bytes | Saving |
| --- | --- | ---: | ---: |
| On | On | 4,578,816 | 0 |
| Off | On | 4,578,528 | 288 |
| On | Off | 4,553,616 | 25,200 |
| Off | Off | 4,553,312 | 25,504 |

The client disables source positions in [roxmltree](https://docs.rs/roxmltree/latest/roxmltree/)
and retains its std feature. Offset metadata is unnecessary for the
receiver and consumes memory per parsed node. Keep
[serde_json float_roundtrip](https://docs.rs/crate/serde_json/latest/features)
for value-preserving edits and comparisons. Changing number semantics
needs a separate reason. The host uses derived Serde models. Procedural
macro code runs at build time. HID parsing already has no default
features selected. The reusable core libraries do not require std.

No dependency fork is warranted by these numbers. The plausible upstream
experiment is a compile-time option to omit unused SVG elements or path
operations in LVGL if a future link still shows a large removable cost.
First define an accepted artwork corpus and reject unsupported documents
during import, then compare cold parse time, steady redraw time, memory
and pixels. Do not remove TLS verification, credential protection, the
second update slot or graphics acceleration to make the image smaller.
The reduced-feature baseline passed the standalone ESP-EMU room test
with synthetic endpoints, including a cold boot, changing a receiver
and restoring defaults. This exercises the old application with the
reduced dependency set. It is separate from the Rust application tests.
