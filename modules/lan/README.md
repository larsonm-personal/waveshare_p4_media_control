# LAN clients

[player-clients](../../rust/clients/players/src/) owns synchronous TLS,
WebSocket message assembly and player packets. Its [ESP-IDF adapter](../../rust/clients/players/src/sdk.rs)
uses [the SDK bridge](../../rust/bridge/) and the project's
[SDK defaults](../../hardware/sdkconfig.defaults). The [offline transport](../../rust/clients/players/src/offline.rs)
uses synthetic responses for host tests. The reusable
[player-wire](../../rust/libs/player-wire/) crate handles frame boundaries
and protocol payloads without opening sockets.

One task owns each connection through close. Use `Peer::pinned` for a
known host and leaf fingerprint. Reserve `Peer::enrolling` for a deliberate
first connection. Store credentials and the confirmed fingerprint in the
application. A client identity belongs to the caller.

A read returning `Ok(None)` keeps incomplete input for the next poll.
An error ends the attempt. The equipment owner decides when to reconnect
and whether a command is safe to repeat. WebSocket messages are capped at
256 KiB. Each stream protocol has its own frame limit.

From [rust](../../rust/) run `cargo test --offline -p player-clients -p player-wire`.
The [LAN tests](../../rust/clients/players/src/tests.rs) exercise packet
assembly and delivery using offline connections.
