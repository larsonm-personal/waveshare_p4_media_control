# Guarded sequence

Safe `no_std` building blocks for a caller with one command in flight, a monotonic
millisecond clock and separately observed dependencies. No allocation, transport,
timer interrupts, threads or global state. Pass a stable intent ID and one `Budget`
per independent resource. The caller decides which dependency comes first, what a
fresh observation means for that resource and whether to skip a failed action.

- `Sample` separates read start from the receipt that began a stable interval.
  `hold` requires a new read after a stability interval. Old data cannot open a gate.
- `Window` bounds the whole sequence. On replacement it reserves a separate
  interval for an accepted operation. `cancel` never claims to undo a write.
- `Budget::advance` emits a single write, waits for readback, requests a fresh
  observation before retry or reports exhaustion. `Window::wait` only waits.
  Use one attempt for a one-shot command. Pass the same budget while
  waiting for its result. A timeout cannot tell you whether the action ran.
  Tag requests and replies in the application so cancellation or a new run
  cannot reuse old evidence.

Run `cargo test --offline`, `cargo run --offline --example pump` and
`cargo run --offline --example interlock` from this directory.
