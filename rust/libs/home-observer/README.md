# home-observer

A read-only Home Assistant state interpreter and per-entity polling
schedule. This crate needs only Rust core. Copy this directory and run
`cargo test --offline` and `cargo run --offline --example poll`.

Implement `Object` on the JSON value type you already use. Decode the
entire response, rejecting ambiguous keys and a non-object root.
`object` distinguishes a missing child from a malformed one. Call
`decode` with the exact requested ID, HTTP status and a closure that
parses the body. State text borrows the document and is truncated on
a UTF-8 boundary. Use `sanitize` on display copies to replace controls.
Retain milliseconds and the optional update timestamp independently.
Zero volume, false mute and absent data have distinct meanings.

Keep one `Schedule` per entity with a single outstanding read. Supply
monotonic milliseconds. A reading expires twelve seconds after the
request began. Transient errors back off independently. Stop the whole
session for a rejected credential or redirect. Retry exhausted entities
only after a deliberate user request. A service acknowledgement cannot
substitute for a fresh read. Host selection, token storage, service
writes, timers, text ownership and HTTP are entirely the consumer's.
