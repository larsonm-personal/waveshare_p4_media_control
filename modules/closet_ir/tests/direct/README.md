# Direct ESPHome test on ESP32-P4

This separate image runs a short encrypted exchange on lwIP loopback.
It has a fixed test address (127.0.0.1), a public all-zero test key and a
synthetic timing sequence. It does not use a radio, open a physical IR
transmitter, load a command library or read the puck's saved credentials.
Keep these fixtures out of the installed setup.

## Run the check

From this directory, use the [project toolchains](../../../../third_party/versions.json).
The first Cargo build downloads dependencies. The host check binds loopback
port 6053 for the duration of the test. Run it without an existing listener.

~~~powershell
cargo +1.99.1 test --locked --features loopback
~~~

In an activated ESP-IDF shell, with ESP_EMU_DIR set to the ESP-EMU checkout,
build, merge and test a disposable image. The default mode is loopback.

~~~powershell
idf.py -D IR_CHECK=loopback build
idf.py merge-bin -o ir-direct-merged.bin
node check.mjs $env:ESP_EMU_DIR build/ir-direct-merged.bin loopback
~~~

Select `baseline` or `client` in both commands to compare the same SDK
configuration without a client or with the client and no listening peer.
Use the size of `build/ir_direct_check.bin`, which excludes the bootloader,
partition table and offsets. All three images use the same loopback stack,
event descriptors, 64 KiB main task and compiler settings. No flashing is
required.

## What passed

The host and the P4 run the same nine exchanges. An expired selection
opens no connection. An unexpected API version, a different node name,
a different device address, a receive-only node and two transmitters stop
before a command. Cancellation at the last check, a broken connection and
a stalled enumeration stop as well. A receive event cannot trigger a send.
The ready case sends one 38 kHz frame with repeat count one. The server
checks the destination key and device, signed timings including a long
gap, and exact protobuf bytes against [aioesphomeapi 46.35.1](../../requirements.txt).
Each connection must close with no second request. A successful local write
only means submitted. Check the appliance separately.

The [standby rehearsal](src/fallback.rs) runs the product's Rust scene
worker with two simulated outlets and a receiver. It advances its clock
through the three-second shutdown delay and a lost IP reply. Only the
second attempt can use the synthetic frame. The job checks the same run
and ticket again after transmitter lookup. Stale readings, a returning
outlet, changed input or mute, disconnect, cancellation and a replacement
scene all withhold the frame. If the receiver is already in standby, the
scene finishes without it.

Both submitted and uncertain delivery consume the attempt. A late IP
reply cannot advance the scene. Only a subsequent receiver report can
confirm standby. With no change the scene times out without another send.
This check simulates the appliance observations and the first IP loss.
Only the ESPHome exchange uses a socket.

The [client](src/client.rs) requests API 1.16 and requires an exact version
match in this test. The installed node's advertised API, transmitter
identity, optical reach and behavior on Wi-Fi still need a physical trial.
The test does not consume transmitter completion events or assume they
confirm appliance state.

## Costs and decision

ESP-IDF 6.1 and the project's July 2026 Rust firmware toolchain produced
these measurements with ESP-EMU. Heap values are bytes across the test
image. The minimum includes the scene worker, simulated server and its 32 KiB task when
present. Stack remaining is the main task's low-water mark.

| Mode | App bytes | Free at entry | Minimum free | Stack remaining |
| --- | ---: | ---: | ---: | ---: |
| baseline | 316,656 | 538,728 | 537,436 | 65,212 |
| client | 1,123,120 | 537,112 | 519,736 | 57,292 |
| loopback | 1,179,760 | 537,112 | 347,836 | 47,980 |

The client adds 806,464 bytes in this comparison. The actual product
could share some of the linked code. The full rehearsal used 189,276
bytes below its initial free heap, including the test peer. A connection
failure alone never exercises the largest buffers. The client reserves
65,535 bytes for its stream reader and uses additional 65,535-byte
buffers for Noise operations. Measure available heap during rendering
and Wi-Fi before considering a permanent product dependency. Request
bounded or reusable buffers upstream if this is the limiting cost.

Keep this experiment separate. Continue using the existing named-key
path in the room. Before enabling any automatic fallback, require
[independent button observations and the power interlock](../../README.md#rules-for-future-automatic-fallback).

## Dependencies

The independent [Cargo lock](Cargo.lock) keeps these packages out of
the firmware dependency graph. Cargo supplies all upstream code.

- [esphome-client 0.2.1](https://docs.rs/crate/esphome-client/0.2.1) (MIT)
  implements the [native API](https://esphome.io/components/api/), encrypted
  connection, messages and pings. The test disables discovery and selects
  the versioned schema.
- [Tokio 1.55.1](https://github.com/tokio-rs/tokio) (MIT) runs one
  current-thread runtime with I/O and a deadline. The test registers
  ESP-IDF event descriptors before creating it.
- [Snow 0.10.3](https://github.com/mcginty/snow) (MIT or Apache-2.0)
  supplies the test responder and is also the client's Noise library.

A separate target check of [esphome-native-api 3.1.0](https://docs.rs/crate/esphome-native-api/3.1.0)
(MIT) enabled the full Tokio stack. Its signal dependencies did not
compile for `riscv32imafc-esp-espidf` because libc lacks the required
Unix signal types and constants. It is absent from this experiment.
