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
the public registration call using the linker's wrap option. All five
signatures are checked against the SDK headers. It does not edit installed
libraries. The [Rust collector](../rust/app/product/src/device/graphics.rs)
accumulates complete refreshes. A low-priority task snapshots the totals,
then queries heap use and prints a line every five seconds of activity.
The board build selects the `panel-stats` feature and a separate generated
`sdkconfig.graphics` only for these trials. The ordinary build keeps
`sdkconfig.board` so that switching back removes runtime accounting.
Local menu choices, including [USB IDs](../hardware/release/README.md#physical-usb-configuration),
are independent. Match them before comparing runs.
Check the startup line for `reporting=1`. Exclude boot, setup and idle time.
Compare identical user interactions and repeat with zero, one and two
Webmin viewers.

| Serial field | Interpretation |
| --- | --- |
| us, frames, bands, px | Window duration, nonempty refreshes, flush callbacks and summed callback areas. |
| refresh, max | Sum and maximum elapsed microseconds per nonempty refresh, including scheduling. |
| median, p95 | Per-window refresh time in us. The median rounds down to whole microseconds. The 95th percentile uses the nearest rank, rounding the sample index up. Both are absent for empty or over-capacity windows. |
| over60, over30 | Refreshes longer than 16,666 us and 33,333 us, respectively. Each threshold is counted independently. |
| flush, wait | Time inside flush callbacks and LVGL flush waits. Intervals can overlap the refresh duration. |
| dma, fill, blend | Successful public driver submissions / requested pixels. DMA counts the IDF color-convert path, including adapter repair copies. |
| errors | Rejected calls through the three monitored entry points. |
| internal, psram | Largest free blocks at sample time, in bytes. |
| free, psfree | Total free internal and external bytes at the same snapshots. |
| locks, lock_wait, lock_held | Completed application display guards and their summed wait and hold times in us. Includes nested acquisitions and release time. |
| max_wait, max_held | Longest individual lock wait and hold in us. Neither is LVGL's flush wait. |
| cpu0, cpu1 | Non-idle microseconds / elapsed microseconds for each core. A missing or inconsistent interval prints `0/0`. |
| manager0, manager1 | Nonempty refreshes that finished in the LVGL manager on each core. |
| draw0, draw1 | Software drawing tasks that finished on each core during the sampled window. |

Accumulate over a sustained run. Independent counters can straddle a reporting
boundary. A submission is not completion or glass latency. A zero counter
can mean the operation was ineligible or the path was bypassed. Verify
changed frames, touch-to-first-feedback, scanout and tearing separately.
Check ordinary Home updates, a fixed-speed Settings swipe, rapid reversal,
cold and warm artwork, a held key and a sideways pan. Reject corruption,
missing contacts, late feedback or heap pressure even when average FPS rises.

## Comparing a panel capture

Save the startup line and the complete five-second reports for one repeat of
one gesture. Omit boot and unrelated activity. Treat the whole serial capture
as private. Run `python tools/panel_report.py path/to/trial.log` on that
excerpt. The [offline reader](../tools/panel_report.py) prints only numeric
trial fields and fixed labels. It rejects multiple boots, incomplete records
and missing or failed startup. Exit 1 means review the reported problems.
Exit 2 means the capture could not be read. A missing whole line cannot be
detected. Keep recording through the end of each press.

The refresh rate divides total nonempty refreshes by elapsed time across
the reported graphics windows. Quiet windows are silent. This is neither
a continuous wall-clock rate nor proof that each refresh changed pixels.
Compare window medians and p95s separately. Do not average percentiles.
The display callback records at most 512 durations per window. A buffer swap
moves sorting to the low-priority task. The trial reserves two 2 KiB frame
arrays at startup and increases that task's stack by 2 KiB. Allocation or
task startup failure produces `reporting=0`. Totals and maxima still cover
all events on a sample overflow, with a dash for both percentiles.

### Comparing two captures

Collect one private log per run. Repeat the same gesture with the same
room, artwork, viewer count and other settings. First compare two runs
of the same build to see the normal variation. Then change only the
layout or only the PPA setting.

```text
python tools/panel_report.py 50-a.log --compare 50-b.log
python tools/panel_report.py 50-a.log --compare 96.log
python tools/panel_report.py 96.log --compare 96-ppa.log
```

The reader checks the startup mode against the pinned adapter and
[trial definitions](../hardware/main/CMakeLists.txt). Triple partial
(mode 4) accepts 50, 96 or 128 rows. Double direct (3) and double full
(1) both report 466. The PPA flag records a request. If the run has no
successful fills or blends, the report says so. DMA copies alone cannot
show that PPA accelerated drawing. The counters cannot tell how often
the software fallback ran.

Read each delta as candidate minus reference. Changes in percentages
are percentage points. Compare bands, callback pixels, flush and wait
time and driver traffic per nonempty refresh. For example, fewer bands
with higher wait time can still leave a slower refresh. Submission and
pixel counters can cross a window boundary, so use complete runs.
The highest window p95 identifies a slow interval. Use the single-log
report to see each interval. Neither reader computes a pooled p95.

The reader rejects a simultaneous layout and PPA change. It withholds
deltas for missing refreshes, mismatched press or input edge counts,
incomplete timing or CPU samples, dropped input or driver errors. A
movement can cancel a stationary press even in a complete capture. In
that case the reader keeps the graphics comparison, omits press timing
and exits 1 for review. Repeat stationary taps separately. The counters
cannot verify that two gestures, radio load or viewer activity matched.
Check the panel for tearing and compare emitted light separately.

### Per-core load

Each graphics line carries two independent samples. The [board adapter](../hardware/main/physical/graphics.c)
reads the 64-bit FreeRTOS idle task counters on the ESP timer clock. At each
boundary the reporting task makes a short blocking IPC call to each core
after releasing the display and collector locks. Running the callback on
that core makes FreeRTOS account for an idle task that has been running
since before the last sample. The two calls finish at slightly different
times, so each core has its own elapsed time. Quiet windows advance both
baselines but do not contribute to the printed totals.

The reader divides total non-idle time by total sampled time for each
core. For example, `cpu0=1250000/5000000` means 25% non-idle. A failed
read invalidates the intervals on both sides. A dash and a check flag
replace that core's aggregate if any reported window is invalid. Repeat
the capture. Use the matching reader and firmware for this format.

Compare the same gesture with Wi-Fi quiet and busy. If queue time rises
while a core stays busy, check task placement and scheduling. If refresh
time rises with flush waits, inspect the display path first. These counters
include other tasks and the observer. They cannot attribute work to a
specific task or separate interrupt time. Compare an ordinary build with
the instrumented 50-row reference using the same external timing setup
to estimate the cost of context-switch accounting, IPC and logging.

### Where LVGL runs

PERF-06. Start with `--graphics 50` and the matching report reader.
The board configuration has two 400 MHz cores, 200 MHz PSRAM, main on
core 0 and one LVGL software draw unit. The Waveshare helper uses the
adapter default of no affinity for its `lvgl` manager. LVGL 9.5.0
creates a separate `swdraw` task with FreeRTOS `xTaskCreate`. Setting
the manager's affinity alone leaves the worker free to run on either
core.

The [trial adapter](../hardware/main/physical/graphics.c) samples the
current core at two points. At refresh ready it identifies the manager
by its task name. A nonempty refresh from another context stays in
the frame count and appears under `other refreshes`. The worker calls
`lv_draw_dispatch_request` after completing a drawing task. The linker
wrapper counts that call only from `swdraw`, then forwards it. This
excludes requests from the canvas and other callers. The
[Rust counters](../rust/app/product/src/device/graphics.rs) use a
separate atomic per core for the worker. The hook takes no display
lock and does no allocation or serial output.

The single-log report shows counts in core 0 / core 1 order for each
window and the capture. For example, `lvgl=0/200` and `swdraw=600/300`
would mean all 200 manager refreshes finished on core 1 while two
thirds of the observed drawing tasks finished on core 0. The comparison
reports manager completions as a percentage of all nonempty refreshes
and worker completions per refresh for each core.

These are completion counts. A task can move mid-operation and a single
refresh can require many drawing tasks. Counts give neither CPU time
nor a migration rate. The reporter samples worker counters separately
from refreshes. Work across a boundary can land in different windows.
Only active graphics windows appear, so use sustained motion. If one
role has no samples throughout a busy run, check the pinned task names
and linked calls before drawing conclusions.

1. Record the same warm swipe and stationary taps on the board with
   quiet Wi-Fi, then during equipment reads and a timeout. Check the
   input counts, both CPU samples and the press, lock and flush times.
2. If input waits while a core stays busy, compare a single placement
   change with a repeat of the baseline. Confirm where each role
   actually finishes work. Keep viewer load and artwork fixed.
3. Verify the board still services network work, releases and every
   deliberate detent. Repeat without probes to estimate their cost.
   Graphics and Bluetooth currently use separate board build profiles.
   A graphics-only run cannot qualify concurrent Bluetooth use.

### Stationary presses

For stationary taps, `PUCK-PRESS` measures the interval from a queued local
Down callback through publication of a damaged region to the end of the next
nonempty LVGL refresh. It records no control, coordinate or network data.
`down`, `paired` and `skipped` can land in different reports. A move, release,
lost contact, replacement, unchanged first publication or delay over five
seconds leaves a press unpaired. Review skips against the gesture before
interpreting the times. Use deliberate stationary taps for this comparison.

| Press field | Meaning in microseconds |
| --- | --- |
| queue | Sum from Down to acquiring the display for the accepted controller pass. Includes scheduling and contention. |
| prepare | Sum from acquisition to publishing the damage. |
| refresh | Sum from publication to LVGL refresh ready, including scheduling and drawing. |
| median, p95, max | Distribution of the complete paired intervals. A maximum of 32 intervals per window contribute to the percentiles. On overflow both are suppressed. |

An invalidation can coincide with other screen changes. The controller
does not measure sensor polling before Down, physical scanout or emitted
light. Check those separately using the [board protocol](rust-migration.md#board-protocol).
Repeat the camera test without instrumentation to estimate observer cost.

## Measuring knob and power inputs

After [board recovery is verified](../hardware/bring-up.md), use the
`--graphics 50` reference trial with room equipment disconnected. Keep the
normal board release free of the trial collectors. Packaging checks the requested
variant against CMake, the physical adapter and the Rust features before
signing. The test adds a 2 KiB sample array and a timer read per falling edge.
Do not compare its free memory directly with an uninstrumented build.

The [Rust input collector](../rust/app/product/src/device/input_stats.rs)
reports `PUCK-INPUT` on the same five-second task as `PUCK-GFX`, including
input during a window with no redraw. Empty input windows are silent.
The interrupt only timestamps and queues samples. It does not print,
filter turns or change the room's input handling.

| Serial field | Meaning |
| --- | --- |
| `us` | Reporting interval in microseconds. |
| `cw`, `ccw`, `pwr` | Falling edges delivered to each configured input, before opposing turns cancel or repeated power presses merge. |
| `cw_close`, `ccw_close`, `pwr_close` | Same-channel gaps strictly under 2,000 us. This is a comparison with the vendor settling interval, not a debounce policy. |
| `cw_min_us`, `ccw_min_us`, `pwr_min_us` | Shortest same-channel gap ending in this window. A dash means no pair. Consecutive windows share the previous sample until the channel is idle for a full window. |
| `dropped` | Edges lost from the 512-sample diagnostic queue. Discard the run if nonzero. |

1. Confirm `reporting=1` and leave the dial still for two report intervals
   between trials. Mark the starting position. Count physical detents for one
   slow clockwise revolution. Sum the counts over all lines for the turn.
2. Repeat counterclockwise, then faster each way. Check polarity against
   the configured channel names. Reverse by one detent in each direction
   within one window and check both counts even if the net turn is zero.
3. Test the PWR key separately with the display awake and blank. Compare
   the count with the observed action. This probe cannot see rising edges,
   press duration, or movement that never reached the interrupt handler.
4. Compare with the vendor switch diagnostic and an independent raw trace
   before changing filtering. Short gaps alone cannot distinguish contact
   bounce from deliberate fast movement. Preserve measured detent counts,
   screen behavior and logs in the private board worksheet.

## Checking a press at the scroll limit

Use the factory layout with equipment disconnected. Open Settings and
scroll to the top. Note the **Screen off** value. Hold that row until the
highlight appears, then turn one detent toward the top of the list.
Check that the list stays still and the highlight clears while your finger
is still down. Lift your finger. The timer must retain its original value.

Repeat with the press and turn as close together as possible. A highlight
may never appear. Check that a fresh tap changes the timer once and
return it to the original value. Record the direction, input counts and
any unexpected change alongside the [emulator result](../tests/standalone/check_editor.mjs).

## Checking display settings across restarts

Run the [display case](../tests/standalone/check_display.mjs) with the
[ordinary live image](../desktop/firmware/README.md#run-one-affected-check)
and disposable flash. From the project root, use the SDK shell.

```powershell
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-live/board-merged.bin --case display
```

The guest changes **Screen off** from 1 to 2 minutes and **Deep sleep**
from 4 to 8 hours using local touches. Removing the virtual USB copy of
`display.jsonc` before restarting tests whether the saved settings alone
can restore both dial labels and the file. The test then confirms
**Restore defaults** and refuses the USB write. Webmin must report the
failure. The next boot must replace the stale file, clear the warning
and show 1 minute and 4 hours again. Each restart checks the Webmin
login, certificate fingerprint and a new authenticated read from a
simulated Home Assistant outlet. No scene or switch write is expected.

For the board trial use a test setup. [Restore defaults](live-room.md#layouts-and-defaults)
also resets public settings such as the volume ceiling, scenes and stock
remote files. Record the two initial values, change them on the dial,
power-cycle and check both on the dial again. Confirm Restore defaults
and check both values after the board restarts. Check the login and
a fresh equipment reading without issuing a command. Verify that no
scene started. Record any warning. The physical board applies the reset
at boot and prepares USB files at handoff. The simulated write failure
only tests the virtual drive.

## Build check on 28 December 2026

With the installed RV32 toolchain and pinned components, the release
image linked in 96-ppa, direct-ppa, full, 128 and 50 modes. Each ELF
contained the display registration, DMA, fill and blend wrappers.
Changing the same output directory back to off removed all four. To
repeat the inspection, run `riscv32-esp-elf-nm -S media_puck.elf` in the
build directory and check for the current `__wrap_` names declared in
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

## Checking the worker probe

The unsigned 50-row trial linked all five wrappers. Inspect the worker
and the callback in the build directory with the RV32 toolchain.

```text
riscv32-esp-elf-objdump -d --disassemble=render_thread_cb media_puck.elf
riscv32-esp-elf-objdump -d --disassemble=__wrap_lv_draw_dispatch_request media_puck.elf
riscv32-esp-elf-objdump -d --disassemble=watch media_puck.elf
```

The worker called the wrapper, which checked the task name, conditionally
called `media_gfx_draw` and forwarded to `lv_draw_dispatch_request`.
The refresh observer called `media_gfx_frame`. In the existing separate
dual-role BLE build the worker called the original dispatcher directly
and the graphics probes were absent. This verifies linkage only. The
core distribution and observer cost still require a physical trace.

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
