# avr-control

A small, allocation-free Rust library for Denon receivers. It interprets
signed half-decibel levels, main zone fields and diagnostic settings,
constructs paths for a closed set of absolute commands and discrete
menu keys, and checks readback. The wire mapping follows an X3900H.
Validate mappings against the particular model and source in use.

Run `cargo test --offline` and `cargo run --offline --example confirm`.
Copy just this directory to use the crate independently. No SDK, C++
build, XML engine or network is required. See `examples/confirm.rs` for
the difference between a match, an observed mismatch and missing data.

The caller owns input lifetime, XML validation and delivery. Only use
unambiguous fields from the correct zone. Use the signed `volume` field,
never `dispvalue`. Associate diagnostics with the current input and
listening mode. A retained DRC value on an unsupported soundtrack
cannot confirm a change. Comparing snapshots does not establish identity
or permission. Check the intended device, freshness and the approved
volume ceiling before sending, and confirm through a fresh read. A lost
reply leaves the send uncertain. Never retry a key press implicitly.

With the `alloc` feature, `VolumeWrite::down_half` builds the one-step
trial request from an owned main-zone snapshot and a deadline. It accepts
an active input with mute explicitly off and a signed level from -79.5 to
-0.5 dB in half steps. The target is always 0.5 dB below that reading.
The transport must still check the deadline, cancellation and current
receiver state against `before()` immediately before dispatch.
