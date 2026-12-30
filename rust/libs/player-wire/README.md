# Player wire protocols

Allocation-free framing, Android TV Remote v2 negotiation and Cast status
requests. Requires only core. A client supplies the byte buffers, trusted
connection and timeouts. This crate has no network or device access. It
does not generate identities, perform pairing cryptography or retry writes.

Use `frame` with `Prefix::Varint` for Android TV and `Prefix::Network32` for
Cast. A complete range names the payload. Discard through the end of the
range only after handling it. Keep incomplete input for the next read and
discard the connection on a framing error. Limit pending data to one maximum
packet (65,536 bytes plus prefix) and a transport read. Writers return a
complete framed byte count. Do not send any output on an error.

See [the independent example](examples/player.rs) for key availability
and sending. Run `cargo test --offline` and `cargo run --offline --example player`.
