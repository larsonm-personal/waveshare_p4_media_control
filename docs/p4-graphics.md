# ESP32-P4 display trials

## What the puck builds

Trace the pinned sources before changing a setting. The
[Waveshare helper](../hardware/CMakeLists.txt) receives a null configuration
in [lib.rs](../rust/app/product/src/lib.rs). Its `knob_board_display_start`
chooses zero rotation and triple partial refresh. The generated board table
sets RGB565, 466 x 466, three MIPI-DSI frame buffers and `use_dma2d`. Board
Manager calls the [IDF 6.1 DMA2D bitmap copy hook](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/peripherals/lcd/dsi_lcd.html).
In partial mode there is also a separate copy path inside the adapter.
The adapter can use DMA2D or copy rows on the CPU. Repairing the stale
parts of a back buffer adds traffic beyond the areas LVGL invalidated.

The [pinned adapter](https://components.espressif.com/components/espressif/esp_lvgl_adapter/versions/0.7.3/readme)
sets a 50-row MIPI default. Although the board helper requests PSRAM,
`display_manager_setup_tear_buffers` in `src/display/display_manager.c`
allocates one **internal** draw buffer for triple partial mode. The three
panel buffers are separate. Each is 434,312 bytes before alignment. The
16 MHz pixel clock and 534 x 500 total timing imply 59.93 scans per second,
about 16.69 ms between scans. This is an estimate from configured timing.
An unchanged image can scan forever without a new LVGL frame.

| Trial | LVGL destination | Bytes in one active region | Bands per full repaint |
| --- | --- | ---: | ---: |
| 50 | Internal partial | 46,600 | 10 |
| 96 | Internal partial | 89,472 | 5 |
| 128 | Internal partial | 119,296 | 4 |
| direct | Two panel buffers, changed regions | 434,312 | Depends on damage |
| full | Two panel buffers, whole frame | 434,312 | 1 |

The direct and full trials keep the same board table. They select two of
the panel buffers for LVGL. Do not count the third as reclaimed memory.
A larger internal draw buffer competes with networking, stacks and DMA
allocations. Check the largest internal allocation throughout the run.

## Which work can move

* The [P4 pixel accelerator](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/peripherals/ppa.html)
  supports pixel fills, blends and scale, rotation or mirroring of existing
  pixels. ThorVG still rasterizes SVG paths. Text layout, input, dirty-region
  decisions and SVG serialization in Webmin remain separate costs.
* The display adapter's `lvgl_ppa_accel_v9.c` can register a custom software
  blend handler. Its RGB565 path rejects blocks of 100 pixels or fewer,
  unsupported masks, incompatible source formats and strides and unaligned
  destinations. Opaque fills and compatible RGB565 images are candidates.
  It synchronizes caches and calls blocking PPA operations. A small masked
  glyph and an opaque cached strip can behave very differently.
* The separate [LVGL PPA draw unit](https://lvgl.io/docs/open/integration/chip_vendors/espressif/hardware_accelerator_ppa)
  is experimental. Its guidance favors full-size double buffers over
  partial rendering for bandwidth reasons. Both accelerators are disabled
  in the normal image. The trials here select only the adapter implementation.
  LVGL's STM32 DMA2D flag is unrelated to [Espressif's DMA2D path](https://lvgl.io/docs/open/integration/chip_vendors/espressif/hardware_accelerator_dma2d).
* The P4 build has 64-byte L2 cache lines. One RGB565 row spans 932 bytes.
  A whole 50-row region is 8 bytes past a multiple of 64, while the 96-
  and 128-row totals divide evenly. This alone does not establish eligibility.
  Base, block offset, length, stride, allocation class and cache ownership
  all matter. The adapter's extra MSPI window checks depend on the actual
  buffer and memory protection settings. Do not pad the 466-pixel panel by
  changing a reported resolution. Never reuse a submitted buffer early.

## Comparing builds

Use the usual [board release procedure](../hardware/release/README.md)
with a test version and a test destination. Append `--graphics 50` to
instrument the reference, then `--graphics 96` or `--graphics 128`.
Compare each with its own `-ppa` variant, for example `--graphics 96-ppa`.
Use `direct` and `full` with and without `-ppa` to separate copying from
redrawing. The usual signing and review requirements remain in effect.
Trial outputs go to `hardware/build-release/graphics-<variant>`. Running
the normal build without the option explicitly sets `PUCK_GRAPHICS=off`.
The CMake option is rejected in ESP-EMU. The emulator cannot establish
physical PPA or DMA throughput.

[The C adapter](../hardware/main/physical/graphics.c) intercepts
the public registration call using the linker's wrap option. All four
signatures are checked against the SDK headers. It does not edit installed
libraries. The [Rust collector](../rust/app/product/src/device/graphics.rs)
accumulates complete refreshes. A low-priority task snapshots the totals,
then queries heap use and prints a line every five seconds of activity.
The board build selects the `panel-stats` feature only for these trials.
Check the startup line for `reporting=1`. Exclude boot, setup and idle time.
Compare identical user interactions and repeat with zero, one and two
Webmin viewers.

| Serial field | Interpretation |
| --- | --- |
| us, frames, bands, px | Window duration, nonempty refreshes, flush callbacks and summed callback areas. |
| refresh, max | Sum and maximum elapsed microseconds per nonempty refresh, including scheduling. |
| over60, over30 | Refreshes longer than 16,666 us and 33,333 us, respectively. Each threshold is counted independently. |
| flush, wait | Time inside flush callbacks and LVGL flush waits. Intervals can overlap the refresh duration. |
| dma, fill, blend | Successful public driver submissions / requested pixels. DMA counts the IDF color-convert path, including adapter repair copies. |
| errors | Rejected calls through the three monitored entry points. |
| internal, psram | Largest free blocks at sample time, in bytes. |

Accumulate over a sustained run. Independent counters can straddle a reporting
boundary. A submission is not completion or glass latency. A zero counter
can mean the operation was ineligible or the path was bypassed. Verify
changed frames, touch-to-first-feedback, scanout and tearing separately.
Check ordinary Home updates, a fixed-speed Settings swipe, rapid reversal,
cold and warm artwork, a held key and a sideways pan. Reject corruption,
missing contacts, late feedback or heap pressure even when average FPS rises.

## Build check on 28 December 2026

With the installed RV32 toolchain and pinned components, the release
image linked in 96-ppa, direct-ppa, full, 128 and 50 modes. Each ELF
contained the display registration, DMA, fill and blend wrappers.
Changing the same output directory back to off removed all four. To
repeat the inspection, run `riscv32-esp-elf-nm -S media_puck.elf` in the
build directory and check for the four `__wrap_` names declared in
[graphics.c](../hardware/main/physical/graphics.c). This checks that
the probes are present. It does not show which calls the board will make.
Keep the normal release on the original settings until physical tests.

## Rust collector check on 29 December 2026

A 96-ppa build linked all four wrappers and five generated `media_gfx_*`
callbacks. Reconfiguring the same build directory to `off` removed all nine
symbols. Tests covered empty refreshes, multiple bands per frame, threshold
rounding, rejected submissions and taking successive samples. The thresholds
refer to elapsed LVGL refresh time. Neither count measures panel scanout,
queueing before a refresh or touch latency.

## Subsequent experiments

The release snapshot uses a 400 MHz CPU, 200 MHz PSRAM, 128 KiB L2, one
software draw unit and a 1 kHz RTOS tick. The adapter guide also discusses
256 KiB L2, 128-byte lines, PSRAM instruction fetch and two draw units.
Test these separately after measuring memory traffic. Recheck internal
RAM availability, the cost of cache maintenance, worker stack use,
background network progress and flash operations after each change.
For pan-heavy screens first try avoiding SVG work. Reusing already
rasterized pixels can remove work even when every hardware operation
would fall back to software.
