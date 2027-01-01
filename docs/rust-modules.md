# Rust package map

Read each arrow as "uses". The diagram shows the main dependencies.
[Manifests](../rust/) and the [boundary test](../rust/check.py) list
every permitted local dependency. For the change from C++ to Rust and
the SDK boundary see [the cutover](rust-cutover.md).

## Immediately after the translation

~~~mermaid
flowchart TD
    P4[P4 and ESP-EMU] --> Product
    Host[Windows tools and checks] --> Product
    Plan[Offline plan reader] --> Product
    Product[Setup, simulation, room, dial, storage and board]
    Product --> Policy[Policy]
    Product --> Panel[Panel and optional LVGL]
    Product --> Net[Media clients and transports]
    Panel --> Policy
~~~

A change to private device services could break the configuration CLI.
The room used client types to interpret observations. The desktop needed
the firmware package for its dial and simulation. Cargo could not check
where those responsibilities belonged.

## Current consumers

~~~mermaid
flowchart TD
    Device[P4 and live ESP-EMU product] --> Live[Controller and Webmin view]
    Device --> Web[Webmin routes and sessions]
    Web --> Policy
    Device --> Workers[Equipment queues and drivers]
    Device --> Profiles[Profiles and enrollment]
    Workers --> Profiles
    Workers --> Room
    Workers --> Denon[Denon client]
    Workers --> Assistant[Assistant client]
    Workers --> Players[Player clients]
    Profiles --> Assistant
    Profiles --> Players
    Profiles --> Config[Public configuration]
    Device --> Storage[Storage and USB files]
    Storage --> Profiles
    Storage --> Config
    Storage --> Art[Handset artwork and optional map editor]
    Device --> Update[Update writer and protocol]
    Device --> Port[Board and SDK adapters]
    Desktop[Windows desktop] --> Monitor[Receiver and player monitor]
    Trials[P4 receiver demos] --> Monitor
    Monitor --> Dial
    Monitor --> Values
    Desktop --> Room
    Desktop --> Panel
    Desktop --> Sim[Simulation]
    Desktop --> Denon
    Desktop --> Assistant
    Tools[Offline tools] --> Sim
    Tools --> Config
    Live --> Panel[Panel]
    Panel --> Graphics[Optional LVGL]
    Live --> Room[Room]
    Sim --> Room
    Room --> Config
    Room --> Policy[Policy]
    Config --> Policy
    Policy --> Dial[Dial state and input]
    Panel --> Dial
    Dial --> Geometry[Touch regions]
    Policy --> Leaf[Portable decisions and parsers]
    Denon --> Requests[HTTP]
    Assistant --> Requests
    Players --> Streams[LAN streams]
    Denon --> Values[Receiver values and observer rules]
    Assistant --> Values
    Room --> Values
~~~

Some firmware trials opt into simulation. Neither live target enables
it. The offline tools build without the panel, platform, desktop or
network stack. The desktop builds without the product and live controller.
The optional step trial also uses room logging and trial policy.

### What the dial needs

The [model and input](../rust/app/dial/) depend on `touch-regions`.
The [panel](../rust/app/panel/) adds `itoa` for labels and can use LVGL
through its `graphics` feature. The same logical geometry defines the
document checks, drawing and hit testing. Changes to a receiver or TV
are handled by [the controller](../rust/app/controller/src/live/dial/input.rs).
It tells the panel when to invalidate a hold. The panel has no device
identity, credentials, scene sequencer or JSON parser.

[The simulator](../rust/app/sim/src/rehearsal.rs) supplies a synthetic
receiver. Its optional HID feature owns the Bluetooth rehearsal. Both
are absent from live builds. [Handset input](../rust/app/controller/src/live/panel/viewer.rs)
belongs to the controller that holds the current mapping and image.

### Receiver displays

The [monitor](../rust/app/monitor/src/lib.rs) needs the dial, touch regions
and receiver values. The caller supplies the initial display and settings.
A [poll](../rust/app/monitor/src/poll.rs) tracks the zone and signal
timestamps separately. A [player](../rust/app/monitor/src/player.rs) must
have observed the correct input for the whole read. The default package
has no network transport, renderer, configuration reader or file access.
The [step feature](../rust/app/monitor/src/step.rs) adds the guarded
downward trial. Its caller owns the connection and performs any write.

The desktop can also [record and replay](../rust/desktop/src/recording.rs)
a receiver session. The [recorder](../rust/app/room/src/device/recorder.rs)
assigns per-session aliases and the [reports](../rust/app/room/src/device/report.rs)
define the public signal fields. Playback of a complete recorded room
still belongs to the [controller](../rust/app/controller/src/recording.rs).
Both displays use the dial's [audio and HDMI labels](../rust/app/dial/src/model/signal.rs).

## Following a change

| If you are adding | Start here | Cross the boundary by |
| --- | --- | --- |
| A setting or handset option | [Policy documents](../rust/app/policy/src/documents/) and [configuration](../rust/app/config/src/) | Validate a public document and return the installed value. The build script reads the public defaults and compiles the setup pages. Only scene editing needs the original draft. |
| A room decision | [Room](../rust/app/room/src/) | Pass an observation and a timestamp. Return a request or a decision. Keep sockets, storage, task creation and display ownership outside the room. Exercise the decision directly. |
| A new receiver field | [Receiver values](../rust/libs/avr-control/src/owned.rs) and [client](../rust/clients/denon/src/lib.rs) | Parse in the client. The room and dial use the same reading. Borrowed protocol helpers still work without allocation. |
| A saved peer or enrollment field | [Profiles](../rust/app/profiles/src/) | Keep the stored representation and validation together. The board implements the store, checks addresses against the current station and rebinds the queue. |
| A device command | [Jobs](../rust/app/equipment/src/operation.rs) and [drivers](../rust/app/equipment/src/drivers/) | Keep the original authorization and generation through dispatch. Deliver a typed result. The driver owns its session and receives the store it needs. |
| A gesture or page | [Policy](../rust/app/policy/src/dial.rs), [dial](../rust/app/dial/), [panel](../rust/app/panel/src/) and [controller](../rust/app/controller/src/live/) | The panel reports the displayed target. The dial checks ownership on release and applies actions in order. The simulator also implements the small dial interface. |
| An illustrated handset | [Handset state](../rust/app/controller/src/live/) and [renderer](../rust/app/product/src/lvgl/artwork.rs) | Let the board prepare the artwork. Keep a handle with its revision for drawing. A failed preparation cannot make a button live. A stale handle cannot replace a current frame. |
| A Webmin field or command | [Routes](../rust/app/webmin/src/route.rs), [room handler](../rust/app/product/src/board/webmin.rs) and [view](../rust/app/controller/src/view/) | Select the authority the operation needs. Parse the wire request once. Return a public reply. A normal route needs no SDK change. |
| A replay or synthetic peer | [Controller recording](../rust/app/controller/src/recording.rs) or [simulator](../rust/app/sim/src/) | Replay recorded observations for the real dial. Use the simulator for invented state and controls. Keep fixture access explicit. |

### Setup and browser ownership

A Webmin cookie stops at the HTTPS task. Each login receives a separate
opaque `BrowserId`. The room and workers use it to compare owners. It is
never a sign-in credential. The [approval policy](../rust/app/policy/src/approval.rs)
owns the current window and its deadline. Starting setup again, even in
the same browser, invalidates the earlier generation.

| Source | Approval for an equipment operation | Destination for the result |
| --- | --- | --- |
| Physical dial | Local discovery or confirmation | Dial |
| Mirrored dial | Current window owned by that browser | Dial |
| Browser form | Current window, except read-only receiver inputs and TV picture queries | One-use poll by the original browser |
| USB enrollment | Local import only | Device settings or import warning |

[Equipment routing](../rust/app/equipment/src/setup.rs) keeps only a job's
purpose and approval number in a setup receipt. A pairing code stays
in the request. [Account requests](../rust/app/equipment/src/enrollment.rs)
use the same worker as switch reads. A preview returns selected states.
An assignment returns a change the room can apply once after checking the
original owner, generation and approval. A new login attempt has a new
session. Discovery results
retain the [original window](../rust/app/equipment/src/discovery.rs) and
settings generation until a selection consumes them. A local search can
outlive an unrelated browser. A configuration change invalidates either
search. The [volume editor](../rust/app/product/src/board/editor.rs)
checks the original window again after preparing the proposed change.

### Commands and observations

[The room](../rust/app/room/src/device.rs) owns the values exchanged by
the dial and equipment workers. A [request](../rust/app/room/src/device/order.rs)
says what to do once. The outcome distinguishes a refusal, a positive
receipt and an uncertain write. [Volume evidence](../rust/app/room/src/device/volume.rs)
identifies the source and period covered by a read. [Readings](../rust/app/room/src/device/readings.rs)
borrow the current receiver, TV, playback and key information. The caller can
retain a receiver snapshot for comparison until the operation completes.

The optional `reports` feature adds [the public JSON fields](../rust/app/room/src/device/report.rs)
used by the dashboard, traces and recordings. The controller and equipment
packages enable it. Offline simulation and settings inspection leave it
off. A change to public reporting cannot silently serialize an IR payload
through the order type. The report selects fields explicitly.

The [services export](../tests/module_reuse/export.py) omits the controller,
panel, simulator and product directories. The workspace also checks that
the normal Cargo dependency paths to the equipment workers cannot acquire
a controller or panel. It still includes the dial's value types through the
configuration and room dependencies.

### From a scene decision to a device request

The [scene command](../rust/app/policy/src/scene/command.rs) identifies
one action. `Observe` can describe missing or changed evidence. It has
no payload for a write. A power goal has a known direction, a switch
has a checked slot and group, and a receiver setting names one control.
The scene revision supplies the actual input name or setting value. A
settling delay belongs to the task, so it cannot accidentally change
the retry identity of a switch.

For a send, the [live controller](../rust/app/controller/src/live/scenes.rs)
resolves the selected role and turns the command into a device order.
The [simulator](../rust/app/sim/src/equipment/pending.rs) keeps the value
and deadline until delivery. A delayed switch operation follows the old
role on a layout change. If it no longer exists, the operation ends.
[Reports](../rust/app/room/src/run/report.rs) derive labels, observations
and group names from the decision. The browser and the saved configuration
do not use Rust enum encodings.

### From a pairing to a button press

1. [Discovery and approval](../rust/app/product/src/board/pairing.rs)
   establish the intended peer and the lifetime of the user's request.
   [Candidate labels](../rust/app/equipment/src/discovery.rs) give the local
   picker a name, one-use ticket and final IPv4 octet. The full candidate
   remains with the issuing generation and setup grant. Only the room
   applies a verified result.
2. [Devices](../rust/app/profiles/src/devices.rs) binds each saved key to
   its kind, host and pin. Webmin and TLS records stay private.
3. The board checks the current lease. The shared
   [subscription](../rust/app/profiles/src/subscription.rs) contains
   the applicable device fields. No driver indexes a saved JSON document.
   A missing key, pin or Shield certificate keeps that peer offline.
4. [The queue](../rust/app/equipment/src/queue.rs) replaces the
   subscription and cancels old jobs together. The driver drops its old
   session before opening credentials for the new peer. A reconfiguration
   during I/O discards the old result. The room keeps processing input.
5. [The board task](../rust/app/product/src/board/equipment/mod.rs)
   supplies notification and diagnostic hooks. The queue, drivers,
   generation checks and observation code run in normal host tests
   without the SDK or LVGL.

## Saved settings and firmware

A removable drive can hold both settings and a firmware image. The
[maintenance worker](../rust/app/product/src/device/maintenance/worker.rs)
owns the order of operations. It reviews file edits first. A settings
change cannot also approve an update. The adapters own the mounted FAT
volume and the SDK handles for their whole lifetime.

- [Storage](../rust/app/storage/src/) owns the document transaction,
  handset banks and power-loss recovery. The caller supplies a record
  store, a flash partition and a mounted filesystem. Handset loads return
  an installed profile and a reference to the current art. The board
  [adapts that selection](../rust/app/product/src/board/handsets.rs)
  to the live dial. A storage test needs no display or controller.
- [Handset artwork](../rust/libs/handset-artwork/) takes a drawing and
  the spans and visibility of its buttons. It computes placement without
  access to profiles, storage or the dial. Storage uses its `map` feature
  to update polygons with the SVG. Reading public settings, simulating a
  room and running offline tools do not pull in an XML parser.
- [Update](../rust/app/update/src/) owns the release format, upload state
  and boot policy. Its dependencies are registry crates. Each transfer
  has a single source. The [target](../rust/app/product/src/device/update/esp.rs)
  supplies hashing, verification, partition selection and abort. See the
  [integration contract](../modules/firmware_update/README.md).
- [The board](../rust/app/product/src/platform/store.rs) prints the
  simulator's existing messages from typed storage events. The portable
  code does not know which console is active or whether logging is enabled.

## Station ownership

The [network policy](../rust/app/policy/src/network.rs) validates the
station and socket address for both browser and equipment access. A
non-contiguous mask, an empty network or a mismatched SSID returns no
approved subnet. The [association scheduler](../rust/app/policy/src/network/association.rs)
owns the next wake time, association and lease deadlines and capped retry delay. The board
[adapter](../rust/app/product/src/board/wireless.rs) starts the driver,
latches disconnects and passes observations and join results to policy.
The [room](../rust/app/product/src/board/network.rs) owns listener and
worker lifetimes. The [inbox](../rust/app/webmin/src/inbox.rs) retries a
listener start independently within the same lease. The [account](../rust/app/profiles/src/account.rs)
binds plain HTTP credentials to the approved LAN. The [outage tests](network-recovery.md#repeating-the-checks)
distinguish an unavailable radio, a valid lease and a stalled service.

## From an HTTPS request to a reply

1. The [HTTPS adapter](../rust/app/product/src/admin/web.rs) checks the
   station, origin, host, version and request headers. It serves embedded
   assets and owns request buffers, protected credentials and randomness.
2. [Webmin](../rust/app/webmin/src/) chooses the body limit and reads the
   document once. Dial input uses the bounded parser so duplicate fields
   cannot silently replace an earlier value. The [session table](../rust/app/webmin/src/session.rs)
   borrows the current cookie only until delivery. It releases an expired,
   replaced or evicted owner before the next dispatch. An authenticated
   setup grant still belongs to the room. Only the owning browser can use it.
3. [The board](../rust/app/product/src/board/inbox.rs) supplies the HTTPS
   listener and wake signal. [Webmin's inbox](../rust/app/webmin/src/inbox.rs)
   owns the receiver and listener for one lease. Only the original controller
   thread runs a queued operation. Page edits and volume limits run their large calculations
   on the HTTP task and recheck the owner and revision at commit. Choose
   `Inspect` for a public equipment query and `Setup` for equipment changes.
   An unknown edit must still pass the setup check before the error response.
4. [Snapshots](../rust/app/controller/src/view/snapshots.rs) share an
   immutable drawing for one paint revision. The controller captures the
   controls, permissions and handset positions for each reader separately.
   Only the board can ask LVGL to fit missing labels. The HTTP task encodes
   drawing commands once and releases the previous frame. A matching
   session tag skips the whole capture. [History](../rust/app/controller/src/view/history.rs)
   retains the latest 96 events and a count of discarded events.
5. The [SDK adapter](../rust/app/product/src/admin/sdk.rs) owns header storage
   through the send. Stopping the listener first drops the request receiver
   so a pending handler can finish. See [network recovery](network-recovery.md)
   for the effects of a lease change and a dropped browser connection.

The [request tests](../rust/app/webmin/tests/requests.rs) need no SDK or
stored profiles. The [reader tests](../rust/app/controller/src/view/readers.rs)
use a headless presenter. They finish readers in reverse order, replace
pictures, interrupt capture and force response construction to fail.

## Client boundaries

The [receiver](../rust/clients/denon/), [Home Assistant](../rust/clients/assistant/),
[disc observer](../rust/clients/disc/) and [streaming clients](../rust/clients/players/)
are separate packages. They share a [transport](../rust/clients/transport/src/lib.rs).
The first three enable its optional HTTP support. The disc observer uses
only two status forms and the allocation-free player parser. Android TV, Cast, HEOS and webOS share
long-lived sockets, authentication and packet framing in the player
package. The [JSON reader](../rust/libs/json-values/src/packet.rs)
owns bounded storage. Each protocol defines its own borrowed fields.

A new XML response affects only the receiver. A change to timeouts on all
HTTP requests belongs in the transport. A new room control belongs in
[the room order](../rust/app/room/src/device/order.rs), the controller and a driver. None of these changes requires a new SDK
declaration unless it uses a new native operation. The [standalone
checks](module-reuse.md#headless-examples) compile each package with
all other clients absent.

## Checking a change

From the repository root, check just the package rules with
`python -B rust/check.py --graph-only`. It checks normal, build, target
and test declarations separately. It also asks Cargo for the resolved
normal dependencies and features of each supported consumer. Check a
single consumer on its own when testing optional features. A workspace
build can unify features requested by several packages. Use
`python -B rust/check.py --individual` for the graph plus Clippy on
each package with its own defaults, tests and examples. For example,
the command-line tools only need the simulator dashboard in dial tests.

From [rust/](../rust/) the common headless checks are

~~~powershell
cargo test --locked -p puck-dial -p puck-panel
cargo run --locked -p puck-panel --example input
cargo run --locked -p puck-monitor --example observer
cargo test --locked -p puck-config -p puck-room
cargo test --locked -p puck-controller --features recording
cargo test --locked -p puck-sim -p puck-tools
cargo run --locked -p puck-sim --example scene
cargo test --locked -p puck-profiles -p puck-equipment
cargo test --locked -p puck-storage -p puck-update -p puck-webmin
cargo test --locked -p denon-client -p assistant-client -p player-clients
~~~

For a physical split, [the export tests](module-reuse.md) copy the
declared local dependencies and the inputs needed by each consumer.
`python -B tests/module_reuse/export.py --desktop` builds the desktop
and runs dial tests and rendered cases in a separate project with no
firmware source. `--face` exercises the dial and its two examples without application
policy or device services. `--services` runs the station, profiles, equipment, storage, update
and Webmin tests with the public inputs and no board, SDK or rendering library.
The main CMake suite covers the graphics features and the
integrated device fixtures. Use [the firmware builds](../hardware/README.md)
when changing board assembly or an SDK adapter.
