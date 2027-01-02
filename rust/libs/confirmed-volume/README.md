# Confirmed volume

A safe, allocation-free Rust controller for a volume control that needs readback.
No external crates or product headers. Levels and step sizes use signed half-dB
units, so -81 means -40.5 dB. Times are monotonic milliseconds.

Use one Dial for one powered source. Validate external representations before
constructing Level. Reject missing or non-grid data. Reset on disconnect, source
change, standby or missing fields. Only observe complete levels. Timestamp a
sample when its read starts. Poll next after inputs and at the returned
deadline. A command remains pending until confirmed or superseded. The caller
retains transport, authorization and policy for ambiguous delivery.

After `wake_turn`, request a fresh level. Use `observe_wake_reply` only
when the host has matched the reply to that specific request and source.
A read started in the same millisecond as the turn is valid in this case.
Use `observe` for ordinary polls, which must start later than the turn.
Keep the original wake deadline across the read and the write.

Run `cargo test --offline`, `cargo run --offline --example terminal` and
`cargo run --offline --example knob`. The latter shows raw turns, a different
step and a wake read. Check a freestanding library build with `cargo build
--offline --lib --target riscv32imafc-unknown-none-elf` after installing the
target. The package is private. Review licensing and attribution before any
distribution.
