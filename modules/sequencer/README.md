# Receiver, TV and switch sequencer

The [room controller](../../rust/app/room/src/run.rs) turns a scene selection
and equipment readings into one decision at a time. A rehearsal and a live
room each have their own controller. They share the
[scene policy](../../rust/app/policy/src/scene.rs). Its reusable
[guard and retry library](../../rust/libs/guarded-sequence/) has no device,
JSON or display dependency.

## Build and test

From the repository root, use the [pinned Rust toolchain](../../rust/README.md).

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p puck-sim --example scene
cargo test --manifest-path rust/Cargo.toml --locked -p puck-room --test sequence --test room
```

The [example](../../rust/app/sim/examples/scene.rs) selects Off, Shield and
Off again. It advances a simulated clock, prints requests and confirmations
and checks each outcome. It needs no network or panel. The
[hand-written cases](../../rust/app/room/tests/sequence/main.rs) and
[seeded trials](../../rust/app/room/tests/sequence/trajectories.rs) use the
same room observations and decisions as the equipment worker.

The [trace](../../tests/migration/sequence-trace.txt) records 12,989
decisions from the C++ worker at `b48cb1a1`. Its first line gives the number
of distinct rows. Each row has phase, attempt, device, power, input, setting,
slot, required and group. The remaining pairs are the zero-based row number
and milliseconds remaining for each poll in the fixed-seed trial. Check the
original trajectory before accepting any intentional change.

## One shutdown decision

Given an installed `puck_room::Host`, the Off target and a borrowed receiver
reading, a caller with no pending write can take one step like this.

```rust
use puck_room::{Command, Phase};

if host.select(shutdown, now, row) {
    let audio = host.advance(receiver, Command::default(), false, now, None);
    let step = host.status();
    if step.phase == Phase::Send {
        // Hand step.command and host.progress().ticket to the transport.
        // Only an audio command has a value in audio.
    }
}
```

The caller supplies the timer, observations and I/O. See the
[simulated worker](../../rust/app/sim/src/lib.rs) for a complete loop and
the [feedback tests](../../rust/app/room/tests/sequence/feedback.rs)
for a lower-level example using `Lifecycle` directly.

## Running the worker

1. Create a `Host` with a shared configuration and the TV link mode.
   Call `select(target, now, row)` when the user chooses a scene. Discard
   unsent work for a replaced selection. Preserve any accepted write.
2. Update `host.seen` as readings arrive. Use one monotonic millisecond
   clock for `record(value, started, received)`. Request start orders
   samples. Receipt starts power delays. Use the same time twice for
   immediate observations. Give each outlet its own reading.
3. Call `advance` on feedback or a timer. Pass the current receiver
   reading, the outstanding command, any linked power change, the current
   time and optional link availability. Read `status()` for the decision
   and `progress()` for the ticket, overall outcome and next wake time.
4. Dispatch only `Phase::Send`. Commands specify an absolute power state,
   the installed `target.input`, an outlet slot or a typed audio setting.
   The return value of `advance` is the optional receiver audio command.
   A TV input requirement only checks fresh feedback. Record `tv_source`
   and `tv` from the same poll, including whether a foreground app is active.
5. After routing and outlet checks, signal-dependent audio uses the
   confirmed route and codec. Allow time for both observation and adjustment.
   Stop when `pending()` is false. Check `Status::Confirmed` or the reason
   for `Status::Blocked`. An explicit `retry(now)` starts a new attempt.

## Waiting for a write

Return the ticket with `host.delivery(receipt, now, ticket)`. The possible
receipts are `Sent`, `Uncertain`, `Unchanged` and `Refused`. An accepted or
uncertain write still needs a fresh observation. Keep passing its command,
including the slot, to `advance` while the adapter is busy. Once the slot
is clear, pass `Command::default()`. A late receipt for an old ticket cannot
confirm the new goal.

- `Config::max_attempts` defaults to three including the first try.
  `timeout` defaults to 4,000 ms. A missing reading gets another chance.
  Each switch has its own counter. An older mismatch leaves it in
  `Phase::Missing`. Only a reading started in the new interval can authorize
  another switch write. A match advances without a write.
- A busy adapter waits through the remaining confirmation intervals.
  `Decision::attempt` can tell a switch reader when to sample again.
  A missing prerequisite preserves the pending attempt count and deadline.
  An occupied slot at the end of the budget blocks the scene.
- A previous write still outstanding when the selection changes gets
  `Phase::Finishing` and one extra budget of `max_attempts * timeout`.
  The old command is never retried. The new goal's first correction starts
  at attempt one. Feedback at the deadline wins. Later feedback may update
  the display, but a blocked run needs a new selection or explicit retry.
- The scene deadline includes power, route, audio and outlet checks. The
  guard adds only slots without a required off request on entry. Overlapping
  receiver-on delays count once at the longest delay. A required timeout
  stops the scene. An optional outlet with no outstanding write can report
  `Phase::Skipped` once and allow an extra timeout for the next poll.
  A whole-scene timeout gives `Phase::Failed` with `Device::None`.

## Switches and power

- Load a [switch plan](../switch_plan/README.md) and preserve slot order
  throughout the session. Assign every reply to the slot that requested it.
  Use `command.slot` and `command.power` for `Device::Outlet`.
- The `before` list runs once on entry. An `after_route` target can
  deliberately reverse it after the input settles.
- Every protected slot must report off before a receiver power change.
  For possible standby, count the lead from the last off confirmation and
  require reads started at or after the deadline for every protected slot.
  An unknown reading, a return to on or a gap of at least five seconds
  breaks continuity. A room without a guard has no such wait.
- Delayed on requests require continuous receiver power and a fresh matching
  route. Routing time can overlap the power delay. Ordinary input changes
  leave satisfied switches alone.
- Set `linked_tv` when a TV command can change receiver power. Both directions
  use the same guard. On linked startup, try the TV first and check fresh
  receiver feedback before a fallback wake. Sample the route after both
  confirmations. The later one starts the on delay. `Phase::Lead` names the
  power command for the countdown. Wait for `Phase::Send` to dispatch it.
- Confirm actual HDMI-CEC behavior, outlet mapping and suitable delays before
  connecting a transport.
