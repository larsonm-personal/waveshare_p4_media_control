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
partition table and offsets. All modes use the same loopback stack,
event descriptors, 64 KiB main task and compiler settings. No flashing is
required.

## Receive private captures

Use the separate `receive` mode to practice learning two buttons twice.
Run the host test and then build and drive the P4 check as above.

~~~powershell
cargo +1.99.1 test --locked --features receive
idf.py -D IR_CHECK=receive build
idf.py merge-bin -o ir-direct-merged.bin
node check.mjs $env:ESP_EMU_DIR build/ir-direct-merged.bin receive
~~~

The emulator script types only local console keys. The guest runs the
[session](../../../../rust/clients/ir-history/src/receive.rs), the encrypted client and a [synthetic closet
node](src/rehearsal.rs). The selected peer is fixed by [name, MAC,
address and test key](../../../../rust/clients/ir-history/src/link.rs). No command sender is built in this
mode. No host proxy, saved peer, learned timing or credential is needed.

- Press `S` to start. Press and release A twice, then B twice, once per
  prompt. In this test the synthetic peer supplies the presses. On real
  equipment leave over 300 ms between presses to avoid the node's repeat
  flag. A new prompt discards earlier observations.
- Each prompt shows progress and allows three seconds including page
  reads. The silence test uses 350 ms. Setup lasts at most 30 seconds,
  with five seconds to connect and two to arm each prompt.
- Press `C` to cancel. Outstanding reads check cancellation and the
  selected peer, network and setup generations every 50 ms. Press `R`
  after a failed case to start over on a fresh connection. The scripted
  cancel case waits for `IR pending`. Quitting elsewhere ends the test.
- Only a complete set replaces the previous in-memory test set. The
  report omits timings, identity and keys. The trial never opens a saved
  library. The live emulator owns dial and Webmin review and private saves.

The [IR practice guide](../../../../desktop/firmware/README.md#ir-practice)
uses this same [encrypted history client](../../../../rust/clients/ir-history/)
and [batch checks](../../../../rust/libs/ir-match/README.md#stage-independent-presses).
Its fictional peer listens on a fresh loopback port for each capture.
Keep this direct trial for protocol faults. Use the [full session](../../../../docs/ir-library.md#isolated-receiver-session)
to check the dial, phone, mounted index and persistence together.

### Why use the history actions

The native API 1.16 receive event has timings and an entity address.
It has no press sequence. The closet node already has the [action
definitions](../../esphome/iotorero_history/history.yaml) and [RAM
ring](../../esphome/iotorero_history/history.h) needed to distinguish
captures. No change to the emitter is required by this contract.

The [reader](../../../../rust/clients/ir-history/src/history.rs) checks action names, integer argument order,
unique service keys and response support. It only calls these actions.

1. `ir_history(1)` records the boot number and last ID before each prompt.
2. `ir_since(last_id)` polls at 100 ms intervals when empty. Accept only
   one fresh, consecutive ID from that boot without a repeat flag.
3. `ir_get(id, offset)` reads up to 96 timings at a time. Check the
   response call ID, boot, capture ID, length and next offset. The
   [portable records](../../../../rust/libs/ir-records/README.md) check
   each complete waveform. The four records share a 7,168-timing budget.
   Carrier remains unknown.

The host and ESP-EMU run 14 cases. Two complete batches surround tests
for duplicates, possible repeats, a reboot between pages, an old capture,
a wrong call ID, a short page, a replay key collision, silence, cancel,
peer replacement, network change and setup expiry. The peer checks every
request and connection close. The first batch must survive each failure.
A distinct ID identifies a received frame. Confirm separate physical
presses and the installed node's API version and action signatures in the
closet trial. No radio or optical behavior is tested here.

## Measure raw matching

Generate the two public samples from the cached OpenInfrared ZIP at the
repository root. Use `--archive PATH` on each command for another cache.
The builder writes the license, a raw search index and two public Denon
test frames into each new directory. Keep these generated files local.

~~~powershell
python -B -m tools.ir_raw_index build/ir/small --sample small
python -B -m tools.ir_raw_index build/ir/large --sample large
~~~

From this directory in the ESP-IDF shell, run the [matching probe](src/matching.rs).
The driver adds the sample to a disposable flash buffer at offset
`0x180000` for ESP-EMU. No installed partition or household recording is
used. The P4 produces four jittered presses and runs the [raw timing
search](../../../../rust/libs/ir-match/README.md) directly from emulated
flash. Both searches must identify DNK-04-01 with 8 us worst error.

~~~powershell
idf.py -D IR_CHECK=matching build
idf.py merge-bin -o ir-direct-merged.bin
node check.mjs $env:ESP_EMU_DIR build/ir-direct-merged.bin matching ../../../../build/ir/small
node check.mjs $env:ESP_EMU_DIR build/ir-direct-merged.bin matching ../../../../build/ir/large
~~~

| Sample | Profiles | Index bytes | Search time | Peak heap increase | Main stack used |
| --- | ---: | ---: | ---: | ---: | ---: |
| Denon example | 1 | 40,516 | 6.105 ms | 1,692 B | 7,044 B |
| Larger selection | 256 | 557,188 | 69.281 ms | 1,692 B | 7,044 B |

Two runs gave the same guest times for query preparation, all reads,
validation and ranking. The SDK heap fell from 538,472 free to a minimum
of 536,780 bytes. The 65,536-byte main task retained 58,492 bytes at
its low point. These figures include the test harness and four short
presses. More ties or longer captures can use more RAM. The full
17,710,293-byte pack was checked on the host only.

Use flash for a small optional example or a selected brand. Keep the full
catalog on removable storage if offered. Even the 256-profile run spans
several display frames. Run searches off the UI thread and check for
cancellation or changed media at each refill. Measure real flash and card
latency before setting production deadlines. No pack is required to learn
or use a saved command.

## Delivery checks

The host and the P4 run the same nine exchanges in `loopback` mode. An expired selection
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

The [shared connection](../../../../rust/clients/ir-history/src/link.rs) requests API 1.16 and requires an exact version
match in this test. The installed node's advertised API, transmitter
identity, optical reach and behavior on Wi-Fi still need a physical trial.
The test does not consume transmitter completion events or assume they
confirm appliance state.

## Costs and decision

ESP-IDF 6.1 and the project's July 2026 Rust firmware toolchain produced
the original delivery measurements with ESP-EMU. Heap values are bytes across the test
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

With the shared connection and cancellable test peer, the IR-19 rerun
gave the following results. Each image includes its own synthetic server.
The receive run used four 99-timing records per completed batch. A full
7,168-timing set would require more memory.

| Mode | App bytes | Free at entry | Minimum free | Stack remaining |
| --- | ---: | ---: | ---: | ---: |
| loopback | 1,183,328 | 537,112 | 348,896 | 48,660 |
| receive | 1,191,168 | 537,112 | 339,900 | 52,548 |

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
