# Quick before and after benchmarks

From the repository root, use a configured full native Release build. [Native setup](../README.md) uses `.\run.ps1 -Test`. The benchmark command builds just the opt-in `puck_bench` target and its dependencies. It needs Python 3.11+, the normal C++ toolchain, [Rust](../rust/README.md) and the existing pinned desktop dependencies. It starts no emulator, device connection or web service.

```powershell
python tools/bench.py --save build/before.json
# Make the change. Rebuild the same P4 profiles if comparing firmware size.
python tools/bench.py --compare build/before.json --save build/after.json
```

Use `--build PATH` for a separate configured CMake tree. Run without arguments for a quick reading. Save to a new filename each time. The [comparison tool](../tools/bench.py) prints absolute numbers and percentage changes. **CHECK** means a median grew by more than 15% or code or image bytes grew by more than 2%. A flag returns status 1. A failed build, bad snapshot or mismatched cases also exits nonzero with an error. The normal build and tests have no timing gate.

The [handset lookup comparison](rust-review.md#handset-touch-lookup)
is a separate release-mode test of the original and indexed algorithms
on all six stock profiles. It checks agreement before timing.

## What runs

[The native runner](../rust/checks/src/bin/puck_bench.rs) uses the production dial, factory settings, synthetic receiver data and a 466 x 466 RGB565 LVGL display in RAM. Each result is the median of nine batch averages after one warmup batch. Desktop wall time is in microseconds per operation. Keep the machine, power mode, compiler, dependencies and workload the same. Close heavy builds and repeat a flagged result twice before investigating it as a regression.

| Case | Timed work | Guard against timing less work |
| --- | --- | --- |
| `level_roundtrip` | 4,000 decisions per batch. Turn down from -40 dB with a -30 dB ceiling, then process the matching synthetic receipt and level 50 logical ms later. Includes envelope construction and the existing log formatting. | Demand one -40.5 dB intent and no further action or error. No network wait. |
| `idle_exchange` | 100 unchanged Home polls per batch, including command production. | No pixel change or flush. |
| `home_exchange` and `home_render` | 100 changes alternating -40 and -40.5 dB. | Each change must flush. The reference pair changes pixels and returns to the starting frame. |
| `settings_exchange` and `settings_render` | 100 alternating 80 px Settings swipes. | Same frame and flush checks as Home. |

`exchange` includes input, state, drawing commands and current viewer preparation. `render` times the subsequent synchronous LVGL refresh. This separates the cost of planning from rasterizing. These numbers cannot predict physical frame rate, touch-to-light delay, network latency or Webmin presentation. Use [PERF-07 and PERF-13](backlog.md#display-and-viewer-trials) for those.

**Size comes from existing P4 artifacts.** Before each size comparison build the same `hardware/build-live` and/or `hardware/build-release` profiles using the project's normal process. The command reads those directories without modifying them, prints image dates and calls out identical image hashes. It rejects a mismatched profile, an ELF newer than its image, a live timing or adapter probe, and a release graphics trial. It cannot determine whether source edits were built. With neither image, only timings run. A profile present on just one side prevents a comparison. Keep OTA demo, signed output and merged flash images separate.

- Code bytes sum allocated executable program-data sections in the linked RV32 ELF, including code in RAM. Debug symbols, web assets and read-only tables are excluded.
- Image bytes are the length of `media_puck.bin`, including embedded resources and padding. Use the packaging checks for actual slot fit.

## Original C++ through Rust cleanup

The [32-run record](benchmarks/cleanup-comparison.json) puts four retained
Windows x64 Release builds on the same machine. Start with C++, the
[second Rust pass](#second-rust-pass), the [application cutover](#complete-application-port)
and the [control review](rust-review.md). Run forward and backward, rotate
the starting point by one, and repeat until each build has gone first.
Each cell is the median of eight run medians in microseconds per operation.
[ESP-EMU motion and Webmin measurements](rust-review.md#firmware-motion-and-webmin)
cover the same devices with zero, one and two readers.
The [single-run snapshot](benchmarks/after-controls.json) uses version 2
and the same review executable.

| Work | C++ | Partial port | Rust cutover | Review | Review vs C++ | Review vs cutover |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Volume decision and receipt | 2.064 | 0.677 | 0.584 | 0.535 | -74.1% | -8.5% |
| Idle exchange | 84.72 | 19.28 | 7.20 | 6.92 | -91.8% | -3.9% |
| Home exchange | 113.44 | 40.91 | 23.91 | 23.89 | -78.9% | -0.1% |
| Settings exchange | 72.09 | 25.54 | 15.73 | 16.45 | -77.2% | +4.6% |
| Home render | 2,973.44 | 3,039.75 | 3,064.27 | 2,989.42 | +0.5% | -2.4% |
| Settings render | 293.87 | 282.55 | 292.38 | 287.40 | -2.2% | -1.7% |

Most of the reduction in application time was already present at the
cutover. The full Home draw still takes about 3 ms on this PC. All four
Home render ranges overlap, as do the four Settings render ranges.
The separate quick run flagged the idle exchange at 7.63 us against
6.48 us in the saved cutover run. Across eight runs on each build the
direction reversed. Keep the warning threshold, and compare on the same
machine before attributing a small difference to a change.

The older runners use version 1. The fixture inputs, expected actions,
pixel and flush checks, LVGL configuration, batch sizes and timing
boundaries agree. The implementations changed, including command
representation, serialization and the handling of volume receipts.
The original and partial builds have the simulator IR matcher off. The Rust runners
come from the full desktop configuration with the option on. No case
uses the matcher. Treat these as measurements of the builds as shipped
to the test runner. They cannot isolate a language or compiler effect.
The normal comparison tool still rejects mixing the two versions.

In a separate [partial refresh replay](#optional-frame-trace) all 19
steps matched the cutover on actions, pixels, invalidated and submitted
areas and band counts, with and without Webmin. Full results also matched
the saved C++ fixture. The review requested 111 fewer allocations and
11,656 fewer bytes with the viewer, 108 fewer allocations and 11,543
fewer bytes without it, relative to the cutover. These are totals over
the replay, excluding LVGL.

### Why the images end up almost the same size

These are the exact [original](../tests/migration/before.json) and
[review](benchmarks/after-controls.json) application binaries. Each
column adds up independently. The [record](benchmarks/cleanup-comparison.json)
contains the image, ELF, linker map and SDK configuration hashes along
with the stored segment lengths. The live application excludes the
bootloader and partition table. The board application includes signing
alignment and excludes the 4,096 byte signature sector.

| Bytes | C++ live | Rust live | Live change | C++ board | Rust board | Board change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Executable ELF sections | 2,192,746 | 2,548,286 | +355,540 | 2,524,962 | 2,918,942 | +393,980 |
| Unwind records, `.eh_frame` | 207,000 | 0 | -207,000 | 223,656 | 0 | -223,656 |
| Exception tables with fill | 66,293 | 103 | -66,190 | 68,412 | 103 | -68,309 |
| Remaining `.flash.rodata` | 1,397,827 | 1,316,049 | -81,778 | 1,442,864 | 1,377,013 | -65,851 |
| Other read-only flash | 588 | 612 | +24 | 776 | 740 | -36 |
| Initialized DRAM, stored | 16,284 | 15,852 | -432 | 24,548 | 23,076 | -1,472 |
| Signing alignment payload | 0 | 0 | 0 | 39,944 | 5,292 | -34,652 |
| Headers, trailer and remaining bytes | 190 | 202 | +12 | 214 | 210 | -4 |
| **Application** | **3,880,928** | **3,881,104** | **+176** | **4,325,376** | **4,325,376** | **0** |

The live result is a coincidence. The original firmware enabled C++
exceptions. Both [live](../hardware/sdkconfig.live) and
[signed](../hardware/sdkconfig.signed) configurations now disable them.
[Rust](../rust/bridge/cargo.cmake) uses abort on panic. The unwind and
exception records together fell by 273,190 bytes live and 291,965 bytes
on the board. Other data also changed. The board payload before signing
alignment grew 34,652 bytes, using exactly that much more of the same
64 KiB block. A further 5,292 bytes of padding remain at this checkpoint.
Future growth can move the file up by a full block. Track both executable
size and slot use even when the file length holds steady.

To audit the split, use `riscv32-esp-elf-size -A media_puck.elf` and
the benchmark's `code_bytes`. Inside `.flash.rodata` take the linked
`.gcc_except_table` input span including its alignment fill up to
`.gnu.linkonce.e.*` in the map. Count it only once. Subtract
`.flash.rodata` and `.eh_frame` from the first flash segment for
the other read-only bytes. Read stored lengths after the 24-byte ESP
header from the 8-byte address and length pairs preceding each segment.
The zero-address segment on the release contains padding. Verify the
trailing digest and use the remaining file bytes for the last row.
The [std study](std-footprint.md) varies library features on a more
tightly controlled build.

## Complete application port

Use the [version 2 snapshot](benchmarks/after-cutover.json) on the
recorded host with both ordinary P4 profiles built. Version 2 records
the Rust compiler, workspace release profile and both native graphics
compiler flag sets. Earlier snapshots document measurements with the
previous implementations. Save a new baseline on any other machine.

~~~powershell
python tools/bench.py --compare docs/benchmarks/after-cutover.json --save build/check.json
~~~

The [architecture and size table](rust-cutover.md#measurements) uses
the same release settings. For each comparison below the previous and
new executables ran four A-B-B-A cycles. Each cell is the median of
eight runs, in host microseconds per operation, each with nine batches.
The two pairs were measured separately. Compare values within a pair.

| Work | Before second pass | Rust port | Change | After second pass | Rust port | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Level round trip | 2.554 | 0.566 | -77.8% | 0.718 | 0.646 | -10.1% |
| Idle exchange | 25.944 | 6.561 | -74.7% | 20.565 | 7.076 | -65.6% |
| Home exchange | 51.818 | 21.816 | -57.9% | 45.680 | 25.828 | -43.5% |
| Settings exchange | 49.090 | 16.298 | -66.8% | 27.178 | 17.158 | -36.9% |
| Home render | 3729.156 | 3797.597 | +1.8% | 3745.801 | 3764.661 | +0.5% |
| Settings render | 345.716 | 337.216 | -2.5% | 318.380 | 349.072 | +9.6% |

Settings rendering ranged from 299 to 370 us previously and 279 to
409 us on the new executable in the second comparison. Both render
cases had overlapping run ranges. Keep checking them alongside
the shorter exchanges. None of these host times establish a hardware
frame rate. Use the partial refresh trace and the combined emulator
workload separately.

## Second Rust pass

The [before snapshot](benchmarks/before-consolidation.json) starts at
`b48cb1a1`. The [second snapshot](benchmarks/after-consolidation.json)
includes RUST-30 through RUST-34. Both use version 1 of the six quick
cases. Keep these historical references with the first measurements.

See the [build fingerprints and measurements](benchmarks/consolidation.json),
[ownership](rust-ownership.md), [replay and allocation results](rust-consolidation.md#calls-and-allocations)
and [controller work under load](rust-consolidation.md#final-checks).
The [firmware timing workloads](#optional-firmware-timing) stay separate
from the normal six cases.

### Native timing


Use x64 Visual Studio 2022 Release with the pinned libraries and
`PUCK_BEAMHOUND=OFF`. Alternate the two executables in A-B-B-A order
four times with the other runs stopped. The saved files contain the
first run for each executable with all nine samples. The paired columns
use the median of the eight run medians for each executable. The last
column compares those paired values. All times are microseconds.

| Work | Saved before | Saved after | Paired before | Paired after | Paired change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Unchanged Home | 49.50 | 31.85 | 42.02 | 32.46 | -22.7% |
| Home exchange | 74.34 | 61.57 | 81.95 | 64.31 | -21.5% |
| Home render | 4,890.70 | 5,233.60 | 5,715.90 | 5,415.56 | -5.3% |
| Settings exchange | 66.07 | 39.91 | 67.16 | 41.83 | -37.7% |
| Settings render | 457.84 | 486.05 | 490.66 | 510.89 | +4.1% |
| Volume decision and receipt | 3.780 | 1.042 | 3.764 | 1.158 | -69.2% |

The saved comparison raised no flags. In the paired runs, Settings render
took 20.23 us longer. Both render ranges overlapped. Home render even
changed direction between the first run and the paired comparison.
Treat both as noisy. The larger, repeated savings came from the volume
operation and controller exchanges. Neither native timer measures a
finished scan on the panel.

### P4 sizes

Both builds use the same SDK configuration, dependency locks, version,
graphics setting, factory inputs and 6 MiB slots. Use the [input digest
method](rust-results.md#reference-and-first-switch), omitting `docs/` and
`*.md`. For the release builds the test stamp is fixed to 2026-12-28
00:00 UTC and the note is `Migration test`. The ordinary live builds
have timing and adapter checks disabled. Compare unsigned application
images. The separate signing checks use disposable keys.

| Bytes | Live before | Live after | Release before | Release after |
| --- | ---: | ---: | ---: | ---: |
| All executable sections | 2,614,026 | 2,631,522 | 2,930,810 | 2,947,164 |
| Image | 4,371,504 | 4,383,968 | 4,784,128 | 4,784,128 |
| IRAM text | 69,148 | 69,148 | 72,374 | 72,374 |
| Flash text | 2,544,316 | 2,561,812 | 2,857,874 | 2,874,228 |
| Flash read-only data | 1,521,028 | 1,517,600 | 1,564,500 | 1,560,920 |
| DRAM data | 16,138 | 16,130 | 24,482 | 24,418 |
| DRAM BSS | 35,432 | 36,024 | 50,728 | 51,312 |

Executable bytes grew 0.67% in live and 0.56% in release. Release
padding absorbed the increase. Allowing for 4,096 signature bytes
leaves 1,503,232 bytes in each board app slot. The table includes
selected data sections for context. Code totals include another 562
executable bytes in smaller sections on both builds. Static data
excludes heap buffers and task stacks.

| Executable bytes by link input | Live before | Live after | Release before | Release after |
| --- | ---: | ---: | ---: | ---: |
| Rust archive including helpers | 242,156 | 294,454 | 242,156 | 294,454 |
| Project native objects | 796,238 | 762,078 | 856,440 | 821,336 |
| Other archives | 1,575,566 | 1,574,924 | 1,832,148 | 1,831,308 |
| Outside the archive entries | 66 | 66 | 66 | 66 |

Sum nonempty, non-overlapping archive contributions within executable
ELF ranges in the linker map. Identify native projects by the components
and members in the [source inventory](rust-ownership.md#what-the-firmware-still-links).
Ignore discarded inputs. This counts included and inlined work where
it ends up after link optimization. A member is not a source-level
attribution of every instruction. For instance a template specialization
may move between objects.

In the Rust archive, objects bearing the policy crate name grew by
32,930 bytes and the FFI crate by 19,414. Other members changed by a
net -46 bytes. The larger ABI includes validation, conversion and generated
dispatch. These figures are useful alongside the
[handwritten line counts](rust-consolidation.md#how-much-moved).

One trial unexpectedly selected Rust compiler helpers for LVGL's math
and SDK memory functions. On identical live objects the archive included
18,240 bytes from the compiler support library, compared with 288 after
passing the SDK runtime libraries directly to the linker before the Rust
archive. Some code moved back to native libraries. The net saving was
10,814 live executable bytes and 10,716 release bytes. Both earlier
maps fail the new [cross-reference check](../tests/migration/firmware.py).
Rust can still use its own helpers internally. Keep that check when
changing the [link rule](../rust/bridge/cargo.cmake) or compiler.

## Matched migration comparison

The [first migration snapshot](benchmarks/after-rust.json) records the
earlier switch to Rust. The [original snapshot](../tests/migration/before.json)
and [input manifest](../tests/migration/reference.json) identify the C++
control. Use [version 2](#complete-application-port) for future comparisons.

### Windows

Use the same pinned libraries, x64 Visual Studio 2022 Release and
`PUCK_BEAMHOUND=OFF`. Only the construction of the volume controller
changed in the timed program. The new session is created before the
timer starts. The first two numeric columns are the medians in the
saved files. For the last three columns run the retained original and
current `Release/puck_bench.exe` in A-B-B-A order twice. Take the median
of each executable's four run medians. Units are microseconds. The
paired change is the better guide to costs on the same machine.

| Work | Saved C++ | Saved current | Paired C++ | Paired current | Paired change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Unchanged Home | 75.62 | 21.66 | 74.86 | 20.93 | -72.0% |
| Home exchange | 97.26 | 37.59 | 90.00 | 33.37 | -62.9% |
| Home render | 2,690.78 | 2,671.39 | 2,661.47 | 2,564.61 | -3.6% |
| Settings exchange | 62.24 | 33.60 | 60.14 | 33.17 | -44.8% |
| Settings render | 260.65 | 241.38 | 253.91 | 241.63 | -4.8% |
| Volume decision and receipt | 1.879 | 1.951 | 1.883 | 1.940 | +3.0% |

Most of the host gain came before drawing. The two volume ranges
overlap. The added median cost is about 0.06 us for the complete
decision and receipt. Compare [P4 command delivery](rust-results.md#delivery-to-equipment-on-the-final-build)
separately. Desktop rendering, emulated panel updates and light on
the puck measure different work.

A first pass during the last motion trial flagged both render
times and volume. Two immediate repeats cleared those timing flags.
After the other test jobs finished, three further runs cleared all
timing flags. The saved file is the second run, also the median run
for five cases. The largest relative range was Home exchange,
32.56-38.98 us. This is enough to
trip a 15% warning if one uses the fastest reading as a baseline.
Investigate repeatable changes, especially if the original executable
stays stable during alternating runs.

### P4 firmware

| Metric in bytes | Original | Current | Change |
| --- | ---: | ---: | ---: |
| ESP-EMU code | 2,192,746 | 2,614,026 | +19.2% |
| ESP-EMU application | 3,880,928 | 4,371,504 | +12.6% |
| Board code | 2,524,962 | 2,930,810 | +16.1% |
| Board application | 4,325,376 | 4,784,128 | +10.6% |

All four size warnings are real. These builds include the controller,
new live behavior, generated adapters and a [faster LVGL build](rust-results.md#sustained-motion-and-preview-scheduling).
The virtual image also includes the changed UART driver. The board
application grew by 448 KiB. After its 4 KiB signature sector there
are 1,503,232 bytes left in a 6 MiB slot. Keep the original warning
threshold for future comparisons against the new build. See [linked
sections and memory](rust-results.md#final-link-comparison) for where
the growth landed, plus [sustained panel and viewer results](rust-results.md#final-motion-comparison).

## First C++ reference

[Saved run](benchmarks/before-rust.json) from 28 December 2026 UTC, Windows x64, Visual Studio 2022 Release, working tree at `75631b1` with local edits. The native comparison used a separate build with `PUCK_BEAMHOUND=OFF`. The two cached P4 images were built at different times. See the saved hashes and dates. This earlier reference is retained for the study. Use the [matched comparison](#matched-migration-comparison) for the migration.

| Host work | First run, us | Range of four run medians, us |
| --- | ---: | ---: |
| Volume decision and receipt | 1.91 | 1.88-1.94 |
| Unchanged Home | 75.91 | 75.91-77.80 |
| Home exchange | 97.24 | 95.98-101.59 |
| Home render | 2,665.43 | 2,640.36-2,736.58 |
| Settings exchange | 62.70 | 62.31-65.45 |
| Settings render | 257.17 | 257.17-264.36 |

| Existing image | Code bytes | Image bytes |
| --- | ---: | ---: |
| Live | 2,615,216 | 4,311,968 |
| Board release | 2,998,830 | 4,784,128 |

The four repeats measure run-to-run variation on unchanged code. Their largest time difference from the first run was about 4.5%. The thresholds are initial review triggers. Record explained changes alongside the result. Keep the inputs, units, time boundaries and outcome checks fixed across the Rust port. If a fixture or timing boundary must change, bump the snapshot version and measure both implementations again with the revised case.

## Optional frame trace

Keep this separate from the quick suite. Use an x64 Release build with the
same fonts, configuration and 466 by 466 RGB565 display. From the root run

```powershell
cmake --build build --config Release --target puck_trace
python -B tests/migration/trace.py --build build --save build/trace.json --compare tests/migration/pre-frame.json
```

The [fixture](../rust/app/controller/src/bin/puck_trace.rs) replays 19 ordered cases in
11 pairs, alternating between an instrumented run and a plain run. It
checks the page, tick, effect, full reply and final pixel checksums, and
counts pixels that actually changed. The saved comparison permits changes
in work done to achieve that result. Review the submitted area, number of
bands and allocation counts alongside time. The screen uses 32-line
partial refresh. Owner time includes the public exchange. First and last
band times start at the same input. Zero means there was no flush. End to
end includes synchronous LVGL refresh. The file reports median and p95 in
host microseconds and both sequence medians to show counter overhead.
The Rust trace counts allocation and reallocation requests on the replay
thread. C and LVGL allocations are excluded. The historical trace counted
ordinary C++ allocations. Neither byte sum measures peak memory.
The synthetic handset uses a fixed map and solid fill. Use the firmware
tests for SVG loads, physical equipment for target timing, and the
browser for actual presentation. Re-record the reference explicitly if
the fixture or accepted public response intentionally changes.

Use `--local` with the same trace command to omit Webmin at the firmware
call site. This path also asserts that no live viewer was prepared, that
a requested frame is reused and that a slow reader's copy remains intact.
Cross-mode comparisons skip the reply hash except for draft preview, while
still checking all pixels and actions. Compare like modes to check full
reply hashes. The quick six metrics always include the user's public
exchange and force full LVGL refresh. Keep both approaches separate.

`ctest --test-dir build -C Release -V -R picture_compare` adds the
differential test. Output times in order are a full native draw, native
using the known changed rectangle, full replay, band-culled replay and
replay with calculated damage. The oracle's pixel scan is outside the
timed section. These individual samples help diagnose work per frame.
Use the repeated trace for timing. See [measured results](rust-results.md#recorded-presenter).

## Optional firmware timing

Use an isolated live ESP-EMU build and temporary flash. Reuse the command
that normally configures that build, adding `-DPUCK_TIMING=ON` to CMake.
Build and merge the image as usual. The diagnostic is compiled only for
the live emulator. Keep the six quick benchmarks on ordinary binaries.

```powershell
node tests/migration/timing.mjs $env:ESP_EMU_DIR $tracedImage --require-taps
node tests/migration/timing.mjs $env:ESP_EMU_DIR $normalImage --plain --require-taps
```

Drop `--require-taps` to characterize the older 33 ms reader, which can
miss short contacts. The script generates its own room, sessions and
files. Each `sample` line is machine-readable. Summary times are guest
microseconds. A duration array contains count, median, p95 and max hold,
then median, p95 and max wait. The last three are zero when the event
doesn't acquire a lock. `tick` and `api` include their respective waits
for the same room owner. `display` covers the separate LVGL acquisition.
`editor` is elapsed work outside the owner, `publish` the final recheck.
`dirty` is requested area before LVGL merging. `bands` counts actual
flush submissions. An injected contact, captured release, last driver
callback, observed DSI pixels and physical glass are separate points.

The 466 x 466 RGB565 fixture offers 20 and 96 ms physical reports at
nine phases, with an unread report deliberately replaceable. The UI
emulator normally latches reports for 50 ms or longer. Check both tests.
The Home shortcut is at (307, 75). `first` counts the first changed DSI
pixels, including a local press cue. The separate `center` timestamp
counts the first change on row 233, well clear of the cue. Subtract
the last injection time from `center` for release to the new page.
With `--require-taps` the center must change after release. The 17-report
swipe must read every report, retain its final 17 px displacement and
consume the release. The `overwritten` array gives the guest microsecond
offset of each displaced report. A null entry means an unread report
predated the trace. See the [two viewer trial](rust-review.md#a-new-webmin-viewer-during-a-swipe).
A list reversal has 17 reports spaced 40 ms apart. Zero, one or two
viewers request conditional pictures. The maximum draft is the same
valid page document padded with JSON whitespace to 16 KiB. It tests
the input-size limit, independently of the number of possible commands.
A stale write must leave the live view intact. The 1,024-entry trace
ring stores only counts, fixed tags and times, rejects a dropped record
in the reader and prints after each sample. The read to drain the ring
is excluded from that sample. No session secrets or request contents
are emitted. See [the trials](rust-results.md#input-and-ownership).

### Equipment and contention

These longer checks stay separate from the six quick metrics. Run them
from the project root with the ESP-IDF environment, the [standalone
test dependencies](../desktop/firmware/README.md) and the two merged
images above. The runner creates new test keys and virtual storage for
each invocation. It routes only to the in-process equipment fixtures.

```powershell
node tests/migration/timing.mjs $env:ESP_EMU_DIR $tracedImage --load --require-taps
node tests/migration/motion.mjs $env:ESP_EMU_DIR $normalImage
node tests/migration/motion.mjs $env:ESP_EMU_DIR $normalImage --separate
node tests/migration/motion.mjs $env:ESP_EMU_DIR $normalImage --separate --stall
node tests/migration/viewers.mjs $env:ESP_EMU_DIR $normalImage --state
node tests/migration/viewers.mjs $env:ESP_EMU_DIR $normalImage --stall
node tests/migration/viewers.mjs $env:ESP_EMU_DIR $tracedImage --timing
node tests/migration/artwork.mjs $env:ESP_EMU_DIR $tracedImage denon-rc1262 --short
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $tracedImage --timing
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $normalImage --case cutover
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $normalImage --combined
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $tracedImage --combined --timing --dial
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $normalImage --combined --dial --viewer-sockets 6
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $tracedImage --combined --timing --dial --viewer-sockets 6
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $tracedImage --combined --timing --dial --viewer-sockets 1
```

* `--load` overlaps the largest accepted page draft with another
  browser and fixed-time contacts. It also tests a local save, a stale
  apply, logout, denial and recovery. Three additional 20 ms taps begin
  103, 151 and 199 ms into the upload. The earlier taps can finish
  before draft processing begins. `--plain` omits firmware traces.
* [Continuous motion](../tests/migration/motion.mjs) uses the normal image.
  It submits 240 positions at 60 Hz and releases at 4 seconds. It runs
  the Settings list alone, with an active reader every 80 ms and with a
  second 240 ms reader. Use `--state` on both images to compare the full
  dashboard. The default uses the conditional dial read. Use a normal
  image to avoid filling the diagnostic ring.
  The original test shares Node's HTTPS connection pool. Add `--separate`
  to give the slower viewer an independent pool from login onward.
  `readers[].newConnections` counts requests that did not reuse a socket
  during the four seconds, excluding login. Keep the same mode on both
  sides of a comparison. See the [paired results](rust-review.md#two-viewers-with-their-own-connections)
  for the difference between a reconnect and a second warm device.
  In separate dial mode a reconnect, an overwritten report, fewer than
  55 changed panel frames/s or fewer than 10 active viewer updates/s
  prints a warning. Repeat on three fresh boots to investigate. See
  [the list repaint comparison](rust-review.md#scroll-damage-and-touch-latency).
* Add `--stall` for two more drags, first with a partial HTTPS request
  alone and then with an active reader alongside it. The test opens
  a separate TLS connection 800 ms into each drag. The
  [fixture](../tests/standalone/trial/leases.mjs) sends part of a GET
  header and waits 80 ms. The measured interval starts then and ends
  when the socket closes. The test requires continued local changes,
  all touch reports consumed, and a changed reply on the active reader
  before the hold and again after closure while still moving.
  `stall.panel` covers just the observed hold. `panel` always covers
  the usual middle three seconds. Both count the first changed RGB565
  band per frame. `span` counts DSI frame numbers from the first to
  last change inclusive. `consecutive` is the longest intervening run
  of frame numbers without a change. `silence` includes gaps at both
  edges of the window as well as the longest gap between changes.
  All times here are guest microseconds. Compare the active reader's
  `worst` gap between distinct responses with `requestMax` over the
  whole drag. `resume` measures from observed closure to the next
  changed reply. These counters exclude phone rendering. See the
  [stalled request results](combined-load.md#motion-during-a-stalled-request).
* Add `--taps` to collect the [contact sweep](../tests/migration/taps.mjs)
  after the three swipes. Use `--separate --require-taps` on a current
  normal image for the regression run. It injects 54 contacts in
  ESP-EMU, with zero, one and two concurrent readers at the same 80 and
  240 ms cadences. The slower reader is a test client. Real Webmin
  [backs off](../modules/local_admin/room/dial_feed.js) from 80 to 240 ms
  after 1.2 seconds without a new dial serial. See the
  [first-change measurements](rust-review.md#first-change-after-an-idle-webmin-view).
  Each contact must survive the next register write, show a local cue,
  open Handsets on release, change the center scanline and reach every
  viewer. Use `--taps` alone to count failures on an older build.
  Each `tap` row reports guest microseconds to the first changed band
  from touch down (`cue`), and to the changed center line (`release`)
  and each viewer's first Handsets response (`viewers`) from lift.
  The nine offsets in 5 ms steps and the 20 and 96 ms press durations
  use guest time. `connections` lists socket starts, TLS completion
  and response completion relative to the trial start. Split out cold
  connections before comparing steady-state latency. The client stops
  starting new reads 350 ms after lift, allowing an in-flight response
  to finish. A missing observation is `null`. The measurements end
  before browser rendering or physical scanout.
* `--timing` alone runs level, discovery, assistant, room, scenes and
  Shield tests. Compare `level` records from regular images for total
  latency. Use `device` records for the firmware phase breakdown.
  Each warm group has eight samples. Keep the cold, denied, lost and
  replaced-target samples. An intentional duplicate can count as an
  input, never as another approved dispatch.
* The [six-viewer test](../tests/migration/viewers.mjs) signs in six times
  over a shared connection, expands to six simultaneous reads and
  reuses the warm pool. It then closes the pool, opens a new connection,
  changes the page and verifies it from a different login. Use `--state`
  for the full dashboard or omit it for the dial. Add `--timing` for
  heap and stack on a current instrumented image. The [combined results](combined-load.md)
  include the older C++ image and identify the harness used for each comparison.
  On the current image, `--stall` also checks [an unfinished header and
  two abandoned uploads](network-recovery.md#a-phone-stops-halfway-through-a-request)
  against a fresh local swipe and a second signed-in reader.
* `--case cutover` boots the ordinary image twice with disposable
  storage. After setup it closes Webmin. On the second boot only
  panel touches start and cancel Blu-ray and press LG Up with Home
  Assistant offline. The test then signs in to check the saved
  settings and the [scene result](rust-results.md#local-control-after-restart).
* `--combined` runs only the four-client test. Both browsers use the full
  state endpoint for a paired comparison with the original firmware.
  Add `--dial` to measure the dedicated viewer instead. `--timing` adds
  stack, memory and owner spans. Alternate image order over three pairs.
  Keep the network fixture, viewer mode and CPU load comparable.
* `--combined --viewer-sockets 6` selects a [reconnect test](../tests/migration/viewer_cycles.mjs)
  in place of the held HA read and TV disconnects. It keeps all four
  simulated peers and six signed-in sessions. Each of six local swipes
  overlaps one reused connection and five new ones. All six must then
  reuse their sockets and see the same scroll position. Five close
  before a fresh LG key. Each cycle also requires a Shield heartbeat
  reply on the original connection. The test checks background polling,
  logout, denial of the old cookie, another session and a final Shield key.
  Use `--viewer-sockets 1` for the control. It sends the six requests
  serially on the main connection and pads the first batch to two guest
  seconds outside the measured request time to approximate TLS setup.
  Omit `--dial` to fetch full state instead of the dial.
  Each `pool` line records guest microseconds. `open` and `warm` cover
  the entire batch through the last parsed response. `first` and
  `center` locate the first changed band and center line relative to
  swipe start. `sent` and `receipt` time the LG key at the peer and the
  Webmin response. Add `--timing` for heap and stack snapshots.
  In timing runs, the [retention check](../tests/standalone/trial/retention.mjs)
  rejects growth in internal block count with falling free bytes at
  every transition across four consecutive post-key samples.
  Compare [matching screens and socket counts](combined-load.md#viewer-reconnects-with-four-peers).
* With no options the full standalone suite runs without timing probes.

The three clocks have different origins. `phase` and `packets` use
firmware microseconds relative to a captured turn, down or API input.
`packets` lists time and TCP payload size for the destination port
during the worker window. TLS fragments and optional polling can add
packets. Count actual effects at the peer. `peer` gives the peer event,
elapsed ESP-EMU microseconds and elapsed host milliseconds since test
submission. `combined.sent` is the guest interval to a parsed LG key,
`reconnect` to a replacement key socket and `scroll.first` to changed
DSI pixels from the swipe start. `interval` measures the time between
successive input socket replacements, including work before the next drop.
The current harness records `control` from drop to a new control WebSocket
and `registration` from there to the next request for an input socket.
When control stays up both are absent. `retryWait` runs from the drop to
that request. `setup` runs from the request to the peer accepting the
input socket. `requestGap` is the interval between requests. All five
are guest microseconds.
`bytes` counts the JSON of drawing
commands across four reads before compression. `missed` counts unread
reports overwritten at injection. It can include intermediate motion.

Memory values are bytes. `byte` covers all 8-bit-capable heaps, including
internal RAM. Never add `internal` to it. `min` is an allocator low-water
mark since boot and `largest` is the largest available contiguous block
at sampling. `blockDelta` measures the change in outstanding allocated
blocks between two snapshots. It cannot tell how many temporary
allocations occurred. Stack values are minimum headroom. Keep trial
results with the [equipment measurements](rust-results.md#equipment-and-packet-timing).

For `motion`, divide `panel.changed` and each reader's `changed` by
three to get changes per guest second during the middle three seconds.
Count each DSI frame with a changed RGB565 band once. Count a viewer
update only if the drawing commands or row position differ. A 304
does not count. The `p95` and `worst` figures are microseconds between
changes. `requestP95` measures guest time for the HTTPS request through
response receipt. Reader `bytes` counts uncompressed JSON bodies over
the full run. `late` is the largest injection delay. Register reads can
repeat. `missed` counts overwritten reports and the test separately
requires the final release to be read. Measure browser paint and
physical scanout separately.
