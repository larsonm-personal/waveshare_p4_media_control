# Receiver, TV and switch sequencer

This C++17 library decides when to change the power or input of a receiver, a TV and any configured switches. It takes time and device readings from its caller. It has no protocol, platform, JSON or display dependencies.

The puck uses the [Rust planner](../../rust/app/policy/src/scene.rs) for scenes. This standalone library still serves independent C++ consumers and the simulated accessory buttons. The live and release builds use the shared target types without compiling this sequencer.

## Build and test

From this directory, run the following with CMake 3.24 or later.

```sh
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

Use `add_subdirectory(modules/sequencer)` and link `av_sequence`. This directory is self-contained. For a manual build use `sequence.cpp`, `sequence.h` and [switch_targets.h](switch_targets.h). The header-only `av_switch_targets` target exposes just the resolved switch values to plan producers. The caller assigns slots, group IDs and their meanings. See [the small remote](../../tests/module_reuse/remote.cpp) and [complete fake timelines](tests/sequence_test.cpp).

## One shutdown decision

```cpp
#include "sequence.h"
#include <cassert>

int main() {
    av::State seen;
    seen.switches.resize(2);
    seen.receiver.record(av::Power::on,  1000, 1000);
    seen.tv.record(av::Power::on,        1000, 1000);
    seen.switches[0].record(av::Power::off,     1000, 1000);
    seen.switches[1].record(av::Power::off,     1500, 2000);

    // Both slots must be off. Three seconds after the last confirmation,
    // the caller must provide fresh readings for each.
    switch_plan::Targets guard{{0,false,true,0,0}, {1,false,true,0,0}};
    av::Sequence sequence({guard,3000});
    sequence.start({av::Goal::off,av::Goal::off,"",{guard,{}}},2000);
    auto wait = sequence.poll(seen, 2000);
    assert(wait.phase == av::Phase::lead && wait.remaining == 3000);

    seen.receiver.record(av::Power::on, 5000, 5000);
    seen.switches[0].record(av::Power::off,    5000, 5000);
    seen.switches[1].record(av::Power::off,    5000, 5000);
    auto next = sequence.poll(seen, 5000);
    assert(next.phase == av::Phase::send);
    assert(next.command.device == av::Device::receiver);
    assert(next.command.power == av::Power::off);
}
```

## Running the worker

Call `start(target, now)` when a scene is selected. Feed the latest observations to `poll(seen, now)` on a timer or whenever feedback arrives. The worker compares those observations with the desired room state and returns at most one command. The caller supplies the timer and all I/O.

- Dispatch only a `Phase::send` returned by `poll`. Use `command.power`, `command.input` or `command.setting`. Never send a toggle or a relative step through this worker.
- Set `Target::tvInput` to require a specific TV port after the receiver input settles. Record `State::tvSource` and `State::tv` from the same poll. Use an empty source for unknown feedback and set `app` for a foreground app without an external input. `Device::tvInput` only waits for reads within the normal retry budget. Leave the ID empty to skip the check.
- For optional receiver settings, pass the first unresolved setting name to `poll(seen, now, name)`. A `Device::audio` command is eligible only when the target requests receiver power on and the other conditions are met. The caller maps the name to its own desired value and checks feedback. Leave the name empty when done. The worker has no device-specific list of settings.
- `Policy::maxAttempts` defaults to 3, including the first try. `Policy::timeout` defaults to 4000 ms. A missing reading gets another chance to arrive. Before retrying a switch command, the worker needs a reading started in the new attempt. An older mismatch returns `Phase::missing` until fresh feedback arrives. A fresh mismatch can authorize one more command. A match moves on without another write.
- `Decision::attempt` counts attempts for the current device or setting. A different one starts at 1. For a scene with audio preferences, pass the number of settings to `start(target, now, settingCount)` so each gets time to finish. The count defaults to zero. The worker stops on success or failure. Call `start` again for a manual retry or a different scene. Discard unsent work for the old scene.
- Pass `record(value, readStarted, received)` a single monotonic clock in milliseconds. Request start orders the samples. Receipt starts the power delays. Use the same timestamp twice for immediate observations. Give each plug its own reading.

Each switch has an independent attempt counter. A required timeout stops the scene. An optional outlet with no outstanding write can time out with a visible warning. The worker reports `Phase::skipped` once, then continues on the next poll. An unaccounted write still blocks the shared write slot.

A separate scene deadline counts the requested power changes, route, audio settings and switch targets. The guard adds only slots without a required off request in the entry list. Receiver-on delays overlap, so only the longest contributes to the deadline. A skipped warning allows one extra timeout for the next poll. A final matching observation at the deadline succeeds. A whole-scene timeout reports `Phase::failed` with `Device::none`.

For a setting that depends on the confirmed route, use `pollWithAudio(seen, now, inFlight, check)`. The worker calls `check` only after power, routing and switch checks pass and no write is outstanding. Return `AudioStep{}` when satisfied or a setting name for a mismatch. `Status::missing` uses the normal read budget. `Status::waiting` reports the remaining time in a caller-managed observation window and `Status::failed` stops the scene. Reserve room for the observation and any resulting adjustment in the settings count passed to `start`.

## Waiting for a write

For an asynchronous adapter with one outstanding write, pass the accepted command as the fourth argument of `poll`. Keep reporting the same command, including its switch slot, until a fresh observation accounts for the change. A submission acknowledgement alone cannot do this. Synchronous callers can omit the argument.

While the adapter is busy, the worker waits before issuing another command or reporting success. The wait includes the remaining retry intervals. During this wait, `Decision::attempt` gives the current confirmation interval. A switch reader can use each interval for one read. An increase in this counter never authorizes a write. If the slot is still occupied when that budget expires, the worker stops. Once the slot clears, an observed mismatch can be retried within the original budget. A missing prerequisite such as receiver power during input selection preserves the pending command's attempt count and deadline.

```cpp
// A previous input request is still outstanding when the user changes scenes.
sequence.start(replacement, now);
auto waiting = sequence.poll(seen, now, {}, previousCommand);
// After recording a fresh input reading, plan against the replacement.
auto next = sequence.poll(seen, later);
```

If a write is already outstanding on the first poll after `start`, the worker returns `Phase::finishing` with its original command and remaining milliseconds. It allows one extra device budget (`maxAttempts * timeout`) for this wait and never retries the prior command. The first correction for the new goal gets attempt 1. Feedback at the deadline wins. If the earlier write is still outstanding at the deadline, the worker stops. A later observation can update the display, but only a new `start` can request further changes.

## Switches and power

- Use the [switch plan loader](../switch_plan/README.md) or construct the values directly. Keep the same slot order for the entire session. Record each reply only in the slot assigned to that request. Dispatch `Device::outlet` using `command.slot` and `command.power`.
- The worker checks the before list on entry. Once satisfied, that phase is complete. A later `afterRoute` target may deliberately reverse the earlier state. Audio settings follow the route and switch checks.
- Keep the receiver guard separate. Every protected slot must report off before a receiver power change. For possible standby, count the lead from the last off confirmation and require reads started at or after the deadline for every protected slot. An unknown reading, a return to on, or a gap of at least five seconds breaks continuity. A room without a guard has no such wait.
- A delayed on request waits for continuous receiver power and a fresh matching route. Its delay starts at power confirmation, so routing time can overlap it. An ordinary input change leaves already satisfied switches alone.
- Set `Policy::linkedTv` when a TV command can change receiver power. The same guard applies to that command in either direction. For a linked startup, try the TV first. Check fresh receiver feedback before issuing a fallback wake. Sample the route after both power confirmations. The later confirmation starts the on delay. The lead phase names the power command for the countdown. Only the send phase authorizes dispatch.
- Confirm actual HDMI-CEC behavior, outlet mapping and suitable delays before connecting a transport.
