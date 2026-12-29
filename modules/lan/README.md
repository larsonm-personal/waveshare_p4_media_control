# LAN transport component

An ESP-IDF C++20 component for synchronous TLS streams, text WebSockets
and selected length-delimited protobuf fields. It requires tcp_transport,
mbedTLS and lwIP. Enable exceptions, the WebSocket transport, the TLS
certificate bundle callback and retained peers. X.509 creation and
certificate writing support generation of an individual client identity.
See the consumer's SDK defaults for a tested example.

One task owns each connection from open through close. Supply an approved
host and an expected leaf fingerprint to `Peer`. Set `enroll` only during
a deliberate first connection. Persist the new fingerprint and any client
key at the application layer. A stream can also take an application-owned
`Identity`. Generate one with a caller-supplied common name. The client
must keep credentials alive for the connection. No file paths, user
records, application policy or credentials are built into the component.

`Read::idle` preserves partial input. `Read::disconnected` ends this
attempt. The caller owns any reconnect and decides whether an operation
can safely be attempted again. WebSocket messages are capped at 256 KiB.
Protocol clients impose their own frame limits for streams. Protobuf
fields borrow the input buffer. `tests/messages.h` exercises partial
lengths, malformed messages and unavailable sockets without a network.
