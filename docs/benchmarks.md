# Quick before and after benchmarks

From the repository root, use a configured full native Release build. [Native setup](../README.md) uses `.\run.ps1 -Test`. The benchmark command builds just the opt-in `puck_bench` target and its dependencies. It needs Python 3.11+, the normal C++ toolchain and the existing pinned desktop dependencies. It starts no emulator, device connection or web service.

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

**Size comes from existing P4 artifacts.** Before each size comparison build the same `hardware/build-live` and/or `hardware/build-release` profiles using the project's normal process. The command reads those directories without modifying them, prints image dates and calls out identical image hashes. It rejects a mismatched profile or an ELF newer than its image. It cannot determine whether source edits were built. With neither image, only timings run. A profile present on just one side prevents a comparison. Keep OTA demo, signed output and merged flash images separate.

- Code bytes sum allocated executable program-data sections in the linked RV32 ELF, including code in RAM. Debug symbols, web assets and read-only tables are excluded.
- Image bytes are the length of `media_puck.bin`, including embedded resources and padding. Use the packaging checks for actual slot fit.

## First C++ reference

[Saved run](benchmarks/before-rust.json) from 28 December 2026 UTC, Windows x64, Visual Studio 2022 Release, working tree at `75631b1` with local edits. The native comparison used a separate build with `PUCK_BEAMHOUND=OFF`. The two cached P4 images were built at different times. See the saved hashes and dates. Use `python tools/bench.py --compare docs/benchmarks/before-rust.json` on a matching machine or save a fresh baseline before the next change.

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
