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
open a Bluetooth connection. See [Output](#output) for live routing.

## Input

Use [host::Host](src/host.rs) for a selected input. The Bluetooth owner
chooses a previously approved identity and supplies a fresh connection
token, resolved identity, central role, encryption and bond status. Only
open after pairing has finished. Forward current facts with each report.
Close on loss of trust, disconnection, entering setup, changing a binding
or Forget. Forward a returned release to the original output. A new
attachment needs its own token even when a handle is reused.

Wait for neutral on every attachment. A held pairing or setup key cannot
start a command. For a keyboard with separate report IDs, each keyboard
report must arrive at its declared length and the combined state must
show all keys and modifiers up. A consumer control report does not count.
If an ID stays silent, input stays disabled. The adapter can supply
current input reports read from the device or wait for notifications.
Never fill missing reports with zeroes or reuse reports from a prior link.

Some clickers may need one press and release before they send a neutral
report. Use `Mode::Learn` to consume one
media press. This returns `Event::Learned` and closes the input. After
local confirmation the owner can save the physical usage and chosen
action with the identity, then open `Mode::Clicker` with that binding.
Use `Mode::Keyboard` only for an explicitly selected keyboard. Dispatch
plain keys through the navigation map and shortcuts through the active
page. Volume, other report maps and out-of-range report IDs do not
produce clicker commands. See the [connection tests](src/host/tests.rs).

For lower-level decoding, keep a separate [Clicker or Keyboard](src/lib.rs) per peer and map index.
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
Use one [output::Server](src/output.rs) per output router. Supply distinct
value and configuration descriptor handles for media and, if supported,
navigation. Keep the server across reconnects and changes of player.
`Server::unselected` rejects connections while the choice is blank.
Use `select_media_only` for a phone and `select` for a player allowed to
use both reports. Call `retire` before changing players. It attempts one
neutral notification for each still-held key, clears the selection and
preserves the token counter.

1. Pass the local role and connection handle to `connect`. Capture the
   returned connection token when receiving each event. A delayed event
   must keep its original token even if the controller reuses a handle.
2. Report security and congestion changes, whole notification descriptor
   writes and disconnects. Reject prepared, partial and offset writes at
   the adapter. The security callback can precede or follow subscription.
3. Route to `server.media()` and `server.navigation()`. Each yields a
   fresh destination only after accepting a neutral report. Pass reports
   to `server.send()`. Drop pending input on route loss. Exhausting the
   16-bit token space stops new destinations. Clear every outstanding
   report before replacing the server and router.

The lower-level `player::Player` represents a single report destination.
Replace it with a fresh token after any interruption if managing the
subscriptions yourself. Send each report to its own link. Report 1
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
