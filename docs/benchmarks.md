# Quick before and after benchmarks

From the repository root, use a configured full native Release build. [Native setup](../README.md) uses `.\run.ps1 -Test`. The benchmark command builds just the opt-in `puck_bench` target and its dependencies. It needs Python 3.11+, the normal C++ toolchain, [Rust](../rust/README.md) and the existing pinned desktop dependencies. It starts no emulator, device connection or web service.

```powershell
python tools/bench.py --save build/before.json
# Make the change. Rebuild the same P4 profiles if comparing firmware size.
python tools/bench.py --compare build/before.json --save build/after.json
```

Use `--build PATH` for a separate configured CMake tree. Run without arguments for a quick reading. Save to a new filename each time. The [comparison tool](../tools/bench.py) prints absolute numbers and percentage changes. **CHECK** means a median grew by more than 15% or code or image bytes grew by more than 2%. A flag returns status 1. A failed build, bad snapshot or mismatched cases also exits nonzero with an error. The normal build and tests have no timing gate.

## What runs

[The native runner](../tests/desktop/bench.cpp) uses the production dial, factory settings, synthetic receiver data and a 466 x 466 RGB565 LVGL display in RAM. Each result is the median of nine batch averages after one warmup batch. Desktop wall time is in microseconds per operation. Keep the machine, power mode, compiler, dependencies and workload the same. Close heavy builds and repeat a flagged result twice before investigating it as a regression.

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

## Matched migration comparison

For a future comparison use [the current snapshot](benchmarks/after-rust.json)
on the same host with both P4 builds present. If the machine, workload
or set of profiles changes, take a fresh local baseline with the commands
above. The [original snapshot](../tests/migration/before.json) and
[original input manifest](../tests/migration/reference.json) identify the
actual C++ control for this migration. The older study below used other
builds.

```powershell
python tools/bench.py --compare docs/benchmarks/after-rust.json --save build/check.json
```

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

The [fixture](../tests/migration/trace.cpp) replays 19 ordered cases in
11 pairs, alternating between an instrumented run and a plain run. It
checks the page, tick, effect, full reply and final pixel checksums, and
counts pixels that actually changed. The saved comparison permits changes
in work done to achieve that result. Review the submitted area, number of
bands and allocation counts alongside time. The screen uses 32-line
partial refresh. Owner time includes the public exchange. First and last
band times start at the same input. Zero means there was no flush. End to
end includes synchronous LVGL refresh. The file reports median and p95 in
host microseconds and both sequence medians to show counter overhead.
Ordinary C++ new/new[] requests exclude C allocation, aligned allocation
and LVGL's own heap. Byte sums measure requests, not peak memory.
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
swipe must retain its final 17 px displacement and consume the release.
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
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $tracedImage --timing
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $normalImage --combined
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $tracedImage --combined --timing --dial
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
* `--timing` alone runs level, discovery, assistant, room, scenes and
  Shield tests. Compare `level` records from regular images for total
  latency. Use `device` records for the firmware phase breakdown.
  Each warm group has eight samples. Keep the cold, denied, lost and
  replaced-target samples. An intentional duplicate can count as an
  input, never as another approved dispatch.
* `--combined` runs only the four-client test. Both browsers use the full
  state endpoint for a paired comparison with the original firmware.
  Add `--dial` to measure the dedicated viewer instead. `--timing` adds
  stack, memory and owner spans. Alternate image order over three pairs.
  Keep the network fixture, viewer mode and CPU load comparable.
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
successive input socket replacements, independent of when each drop
was injected. `bytes` counts the JSON of drawing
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
