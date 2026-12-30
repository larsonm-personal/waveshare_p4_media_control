# Player wire protocols

Allocation-free framing, Android TV Remote v2 negotiation and Cast status
requests, plus webOS events and HEOS progress. Requires only core. A client
supplies the byte buffers, trusted connection and timeouts.
This crate has no network or device access. It
does not generate identities, perform pairing cryptography or retry writes.

Use `frame` with `Prefix::Varint` for Android TV and `Prefix::Network32` for
Cast. A complete range names the payload. Discard through the end of the
range only after handling it. Keep incomplete input for the next read and
discard the connection on a framing error. Limit pending data to one maximum
packet (65,536 bytes plus prefix) and a transport read. Writers return a
complete framed byte count. Do not send any output on an error.

See [the independent example](examples/player.rs) for key availability
and sending. Run `cargo test --offline` and `cargo run --offline --example player`.

## webOS and HEOS

Implement the read-only `Json` trait on a borrowed view from your parser.
Text and original decimal tokens must live through the call and any use of
the returned event. A missing field returns `None`. The transport owns
packet size and nesting limits, identity checks, deadlines and storage.

For webOS, write `Query::Hello` and pass incoming packets to
`Stage::Hello.accept`. On `Registration::Register`, send the registration
request and switch to `Stage::Pair` or `Stage::Resume`. The callback
receives the returned client key on a registered reply. An empty key can
reuse a previously accepted key on resume. Require a nonempty key before
subscribing. Erase registration scratch after each packet.

After registration use `Context::accept` with the current peer and source.
Handle `Event::Inputs` through its per-input callback. `Event::Source`
reports power and foreground separately, including whether that particular
field changed. Picture replies distinguish a missing setting, text,
integer and boolean. The pointer path is relative to the paired host.
The caller establishes the second socket and routes key writes.

For HEOS, keep partial lines between reads, split complete replies and
feed them to `HeosPlayer`. Follow its `Change` result for discovery,
subscription and refresh. `progress` reports whether a single player
matched the requested address. It omits titles and library data.
