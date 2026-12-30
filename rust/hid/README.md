# HID input and player connections

This crate connects a GATT report layout and a Bluetooth adapter to
[media-keys](../libs/media-keys/). The application supplies trusted
connection information, descriptors, notifications and a monotonic clock.
The host implementation needs Rust, [hidparser](Cargo.toml) and that one
sibling crate. The [ESP-IDF probe](../probes/src/hid/) is a consumer.

The [offline example](examples/gatt_press.rs) decodes the report
descriptor and routes a press and release despite a repeated
notification. Run `cargo run --locked --example gatt_press` from
this directory. It supplies a synthetic destination and does not
open a Bluetooth connection. For a real link use `player.ready()`.

## Input

Keep a separate [Clicker or Keyboard](src/lib.rs) per peer and map index.
Open it with the Report Map characteristic on connection. A failed open
clears old state. Supply the Report Reference ID separately from the
characteristic bytes, using ID 0 for unnumbered reports. Unknown IDs,
wrong lengths and unrelated usages cannot produce a new press.
A keyboard can have more than one report ID. The [decoder](src/descriptor.rs)
retains the other reports' down bits when processing a notification.

The descriptor is checked and compiled once per connection. Report
processing needs no allocation. Reset the keyboard matcher on a route
change and close the decoder on disconnect. If the input leaves with a
key down, forward the release to the surviving output.

## Output

Implement [player::Link](src/player.rs) on the Bluetooth owner. Check the
role, encryption, bond and saved identity for the actual connection.
Use a fresh nonzero `LinkId` on every connection, even after a controller
reuses a handle. Associate a separate `Player` with each characteristic.
Pass each subscription, resolution, encryption and disconnection event
to the corresponding player.

Route to `player.ready()`. This returns `Some(id)` only after a neutral
report has been accepted. Send each report to its own link. Report 1
uses `media` for Play/Pause, Next and Previous. Report 2 uses `navigation`
for arrows, Select, Back and Home. The characteristic determines the
report ID, leaving one payload byte. Stop on a failed notification,
discard the remainder of that press and clear the route. Never replay a
toggle. A notification alone cannot confirm a playback change.

## Check locally

From this directory run `cargo test --offline` and
`cargo run --offline --features fixtures --bin hid_maps`. The example
maps are gated by the `fixtures` feature or unit tests. A map read from
a local file can also be inspected with `-- REPORT_MAP.bin` after the
command. This reads no keypresses and opens no Bluetooth connection.
