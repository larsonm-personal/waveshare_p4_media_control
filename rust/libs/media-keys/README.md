# media-keys

This private, dependency-free Rust crate handles media controls, timed navigation and keyboard press edges. Copy this directory to use it with no other project sources. Run `cargo test --offline` and the [keyboard](examples/keyboard.rs) and [clicker](examples/clicker.rs) examples with `cargo run --offline --example keyboard` or `cargo run --offline --example clicker`.

The caller owns discovery, pairing, descriptors and notifications. Feed `Clicker` the three mapped consumer bits for Play/Pause, Next and Previous. Pass `keyboard` a 256-bit Keyboard/Keypad page in increasing usage order, then give the result to `Matcher`. Reset on reconnect or when leaving setup. It waits for all keys up. Ignore unrelated reports.

Assign a fresh `LinkId` to a trusted output. Calling `route(None)`
disconnects it. Deliver a returned release to the old link if available.
A transition returning `None` sends no report. A report containing the
usage `UP` releases a control on a live link. A tap returns both reports
together or nothing. Send `payload(report.usage)` for a media key or the
raw usage byte for navigation. Never replay a lost press.

Call `Navigation::tick` with monotonic milliseconds. The default pulse lasts 55 ms. A held arrow repeats after 500 ms, then at 180 ms intervals. A late tick emits at most one report. These defaults have been tested against synthetic peers.
