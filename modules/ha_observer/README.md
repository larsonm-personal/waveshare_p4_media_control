# Home Assistant state observer

Use [home-observer](../../rust/libs/home-observer/) for borrowed state
and polling. It is a standalone, dependency-free Rust crate. The
[assistant-client adapter](../../rust/clients/assistant/src/reading.rs)
parses a bounded response, owns the display fields and handles expiry.
The [desktop monitor](../../rust/desktop/src/observation.rs) chooses
which entities to read in its example room.

From the [Rust workspace](../../rust/) run these checks.

```sh
cargo test --offline -p home-observer -p assistant-client
cargo run --offline -p home-observer --example poll
cargo run --offline -p assistant-client --example switch
```

## One observation

```rust
use assistant_client::{Entity, decode};

let mut receiver = Entity::new("media_player.example");
assert!(receiver.timer.due(100));
let body = br#"{"entity_id":"media_player.example","state":"playing",
                "attributes":{"volume_level":0.4,"media_title":"Sample"}}"#;
let reading = decode(&receiver.id, 200, body);
receiver.record(reading, 100, 300);
assert_eq!(receiver.current(500).unwrap().title, "Sample");
assert_eq!(receiver.timer.next_poll(), 5300);
```

## Caller contract

The desktop response limit is 256 KiB. The board client stops at 32 KiB.
The [decoder](../../rust/libs/json-values/src/packet.rs) rejects repeated keys,
invalid UTF-8, excessive nesting and incomplete documents. Each returned
display field is at most 256 bytes and ends at a complete character.

- Keep one `Entity` per configured source. Use one outstanding read per entity. Call `record` on the owner thread when a response arrives. Times are milliseconds. Use the dispatch time for freshness and completion time for the next deadline.
- Use `decode` for an HTTP reply. `Session::read` also reports transport errors. `Session::write` returns a service outcome and cannot supply a reading. A mismatched ID or HTTP 404 stops that entity. A redirect, rejected credentials or other permanent HTTP error returns `Outcome::StopSession`. The caller must then stop the whole session. Never follow redirects.
- Successful reads become due again after five seconds. A transport error, invalid JSON, HTTP 408, 429 or server error clears this entity and allows another attempt after two seconds, then four. The third consecutive failure stops it. Only an explicit `retry()` reopens an exhausted budget. A successful read resets the count.
- Check `current(now)` on display ticks, including while awaiting a reply. Data expires 12 seconds after dispatch. It borrows the current state. A literal state such as `unavailable` is a valid report. The caller decides how to present it. Missing data gives no evidence of power state.
- `State` contains the reported state, source, sound mode, title, optional normalized level and optional mute. The title falls back to the app name. No conversion to dB is implied. The optional `media` field holds position and duration in milliseconds plus the reported update timestamp. Both numeric [media attributes](https://contributors.home-assistant.io/core/entities/media-player/#current-media) must be present and the position must fall within a positive duration. The host decides when to advance the clock and which player to show. Keep physical power interlocks independent of this display's expiry policy.
