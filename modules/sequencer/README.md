# Receiver and subwoofer sequencer

This C++17 library decides when to change the power or input of a receiver, a TV and two separately observed subwoofer switches. It takes time and device readings from its caller. It has no protocol, platform, JSON or display dependencies.

## Build and test

From this directory, run the following with CMake 3.24 or later.

```sh
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

To embed the library, add this directory with CMake and link the `av_sequence` target, or compile `sequence.cpp` with the header. See `test.cpp` for complete fake timelines.

## One shutdown decision

```cpp
#include "sequence.h"
#include <cassert>

int main() {
    av::State seen;
    seen.receiver.record(av::Power::on,  1000, 1000);
    seen.tv.record(av::Power::on,        1000, 1000);
    seen.subA.record(av::Power::off,     1000, 1000);
    seen.subB.record(av::Power::off,     1500, 2000);

    av::Sequence sequence;
    sequence.start({av::Goal::off, av::Goal::off, "", false}, 2000);
    auto wait = sequence.poll(seen, 2000);
    assert(wait.phase == av::Phase::lead && wait.remaining == 3000);

    seen.receiver.record(av::Power::on, 5000, 5000);
    seen.subA.record(av::Power::off,    5000, 5000);
    seen.subB.record(av::Power::off,    5000, 5000);
    auto next = sequence.poll(seen, 5000);
    assert(next.phase == av::Phase::send);
    assert(next.command.device == av::Device::receiver);
    assert(next.command.power == av::Power::off);
}
```

## Running the worker

Call `start(target, now)` when a scene is selected. Feed the latest observations to `poll(seen, now)` on a timer or whenever feedback arrives. The worker compares those observations with the desired room state and returns at most one command. The caller supplies the timer and all I/O.

- Dispatch only a `Phase::send` returned by `poll`. Use `command.power`, `command.input` or `command.setting`. Never send a toggle or a relative step through this worker.
- For optional receiver settings, pass the first unresolved setting name to `poll(seen, now, name)`. A `Device::audio` command is eligible only when the target requests receiver power on and the other conditions are met. The caller maps the name to its own desired value and checks feedback. Leave the name empty when done. The worker has no device-specific list of settings.
- `Timing::maxAttempts` defaults to 3, including the first try. `Timing::timeout` defaults to 4000 ms. A missing reading gets another chance to arrive. A known mismatch gets another explicit command. If new feedback at the deadline already matches, the worker moves on.
- `Decision::attempt` counts attempts for the current device or setting. A different one starts at 1. For a scene with audio preferences, pass the number of settings to `start(target, now, settingCount)` so each gets time to finish. The count defaults to zero. The worker stops on success or failure. Call `start` again for a manual retry or a different scene. Cancel any queued work for the old scene.
- Pass `record(value, readStarted, received)` a single monotonic clock in milliseconds. Request start orders the samples. Receipt starts the power delays. Use the same timestamp twice for immediate observations. Give each plug its own reading.

A separate deadline stops the whole scene if observations keep alternating. The worker allows the configured on and off delays plus one full retry budget per possible change. It counts receiver power, TV power, input, two plugs and the supplied number of settings. If sound is requested, it also allows both plugs to turn off before turning back on. An individual device still stops at its own attempt limit. A final matching observation at the deadline succeeds. A whole-scene timeout reports `Phase::failed` with `Device::none`.

## Power rules

- Before receiver wake, verify both plugs are off. Confirm the receiver and selected route, then wait until the default 3 seconds from confirmed power have elapsed. Sample receiver power and route again at the deadline. Keep both plugs on across ordinary active input changes.
- Before standby, switch off each live plug. Count 3 seconds from the later off confirmation, then require **new reads of both plugs** at or after the deadline. An unknown reading, a return to on, or a gap of at least 5 seconds breaks continuity. Turn the TV off after receiver standby is confirmed.
- Set `Timing::linkedTv` when a TV power command can also change receiver power. The same plug checks then apply to TV commands. Recheck receiver state afterward. The default models independent devices. Confirm actual HDMI-CEC behavior, outlet mapping and suitable delays before connecting a transport.
