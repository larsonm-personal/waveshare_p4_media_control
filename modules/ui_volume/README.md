# UI volume dial

A dependency-free C++17 controller for a stepped volume knob and mute key. It keeps an observed level, a requested level and at most one command awaiting confirmation. The caller supplies the clock, observations, bounds and transport. The controller has no device name, networking, display or operating-system dependencies.

The puck uses the [Rust volume dial](../../rust/libs/confirmed-volume/README.md). This standalone C++ implementation remains available to independent consumers and the examples below.

## Run the tests by themselves

From this directory, with CMake 3.24 or later and a C++17 compiler, run

```powershell
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

A parent CMake project can use `add_subdirectory(modules/ui_volume)` and link `volume_dial`. Alternatively, compile `volume.cpp` and include `volume.h`.

## Minimal example

```cpp
#include "volume.h"
#include <cassert>

int main() {
    volume::Dial dial({-80.0, -30.0, 0.5}); // Example floor, ceiling and step in dB.
    dial.observe({-45.0, false}, 0, 0);
    dial.turn(-1, 10);
    auto request = dial.next(85);
    assert(request && std::get<volume::SetVolume>(*request).db == -45.5);
    assert(dial.confirmed()->db == -45.0);
    dial.observe({-45.5, false}, 100, 115);
    assert(!dial.waiting() && dial.confirmed()->db == -45.5);
}
```

## First turn after screen off

If the display goes dark on a known active route, the host can suspend idle polling. On the first physical turn, call `wakeTurn(steps, now)` once. If it returns true, start a fresh read on that same route. Pass a timestamp strictly later than the wake event. Continue calling `next(now)` even when the read is delayed.

```cpp
volume::Dial dial({-80.0, -30.0});
dial.observe({-45.0, false}, 0, 0);
dial.wakeTurn(-1, 60000);
dial.observe({-45.0, false}, 59990, 60020); // Earlier poll, ignored.
dial.observe({-47.0, false}, 60025, 60300); // The handheld changed it.
auto request = dial.next(60300);           // SetVolume{-47.5}
```

- The dial discards the cached absolute level. While `refreshing()` is true, show `wakeDeltaDb()` as a relative adjustment. Additional `turn` calls combine or reverse it within the same 3 dB cap. No absolute target or mute request is available during the read.
- The complete reading must arrive within 1,200 ms of that first turn. More motion cannot extend the deadline. The new level determines the target and the normal volume limits still apply. An expired turn is discarded.
- Start only from an established, idle session. Always call `reset(now)` on a route change, missing level, disconnect or standby. Waking a blank display is separate from restarting the device. After a reboot start with an empty dial and require a new reading.

## Run on ESP32-P4

Add this directory to `EXTRA_COMPONENT_DIRS` and require `ui_volume` in an ESP-IDF application. The offline app runs the same `tests/volume_test.cpp` as the native build. In an ESP-IDF shell from `tests/esp_idf`, run

```sh
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o volume-merged.bin
```

Select ESP32-P4 in [ESP-EMU](https://espressif.github.io/esp-emulator/), load the merged binary and look for **Volume checks passed**. Tested with ESP-IDF 5.5.4 and ESP-EMU 1.5.0. The tests use synthetic levels and a simulated clock. Actual wake sources, battery use and network latency require a board.

## Caller contract

- Use a single owner and monotonic milliseconds. Call `observe(level, sampledAt, now)` only for a complete reading from the active receiver. Use the time the read began as `sampledAt`. Call `reset(now)` on standby, missing fields, disconnect or a route change. A read that began before or at reset cannot restore the session.
- Use `turn(signedSteps, now)` for encoder pulses and `setMuted(desired, now)` for an explicit mute state. A displayed toggle can derive its next state from `target()`. Check that the optional state exists first.
- Call `next(now)` regularly, including while waiting. `pending()` stays true through wake reads, turn collection, queued changes and commands awaiting confirmation. `waiting()` only describes an outstanding command. Each result is a single absolute command. Apply it once and read the device again. A successful send alone never confirms the level. A transport failure calls for a reset and fresh observation. The module never resends on its own.
- By default, `next(now)` collects turns for 75 ms. When the input driver already delivers a complete gesture, `next(now, volume::Batch::complete)` skips that wait. Each request can move by at most 3 dB. Extra motion beyond the cap is discarded. Keep at most one further bounded target during a round trip. Mute takes priority. A requested unmute waits for any pending level change to be confirmed.
- Use finite limits on a 0.5 dB grid. The step must be between 0.5 and 3 dB. A missing or invalid ceiling disables commands. An observed level above the ceiling blocks turns and unmute while still allowing explicit mute with valid limits. It does not force a sudden correction.
- Ignore delayed readings that predate a command. An unchanged sample while waiting leaves the request pending. A different reported level or mute that conflicts with the request replaces the local target. An identical reading cannot identify who sent it.
- A pending request expires after 1,200 ms. A reading expires after 3,000 ms. Expiration clears outstanding and queued changes. Take a fresh sample before accepting input. After an idle gap, the first fresh observation restores the level. A late reply to expired work cannot revive it.

The limits in this example belong to a simulation. A real installation needs its own calibrated ceiling and a separate decision to enable writes.
