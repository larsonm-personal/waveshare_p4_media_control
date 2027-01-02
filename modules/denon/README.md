# Denon AVR main zone

The [Rust command and readback library](../../rust/libs/avr-control/) and the [Rust transport](../../rust/clients/denon/src/lib.rs) handle one receiver. Volume, mute, input selection, power, audio settings and menu keys all use `avr_control::Command`. The module also decodes main-zone state, audio format, sample rate, HDMI data and the available sound settings. The protocol code has no dependency on the puck UI, other equipment or Home Assistant.

## Windows tools

`denon_read.exe --zone HOST` reads power, input, volume, mute and listening mode. `denon_read.exe HOST` also asks for audio and HDMI details while the receiver reports an active input. Both accept `HOST [MODEL [PORT]]` and default to `AVR-X3900H` on port 8080. The standalone reader and `puck.exe --denon` never write. Use `puck.exe --denon-demo` to try controls against an in-memory receiver.

For the [receiver identity trial](../../docs/network-recovery.md#a-different-receiver-at-the-saved-address), use `denon_read.exe --compare-interface HOST [MODEL [PORT]]`. It reads only Deviceinfo and holds a reference in memory. Enter `=` to recheck the original host or type another host at the same port. Press Enter on an empty line to finish. Results report only same, different or inconclusive. This research tool does not change the puck's approved receiver.

**`denon_set.exe` changes an already-on X3900H.** Changing sources can make existing playback audible. Start at a comfortable level. The program checks the model and current setting, skips an already satisfied request, sends at most one change, then reads back up to four times. It exits with an error if it cannot confirm the result. A changed setting may still have taken effect. Check the receiver before repeating it.

Run `denon_set.exe HOST SETTING VALUE`. Use only on a trusted LAN.

The [console setter](../../rust/clients/denon/src/bin/denon_set.rs)
uses the same final checks as the puck. It allows four seconds from
the first read to begin the command. If a remote changes volume, mute,
source or listening mode before the final check, expect **No command
sent**. For processing changes the tool also rechecks the codec and
audio controls. Review the current settings before deciding whether
to make a new request.

A missing acknowledgement triggers readback only. **Confirmed** means
the receiver subsequently reported the requested setting. It cannot
establish which remote made the change. A different codec, input or
listening mode cannot confirm a processing change. The [loopback
tests](tests/http_test.py) cover manual changes and lost replies.

| Setting | Accepted values |
| --- | --- |
| `input` | `BD`, `MPLAY`, `SAT/CBL`, `BT`, `TV`, `NET`, `GAME`, `AUX1`, `AUX2`, `CD`, `PHONO`, `TUNER`. Factory labels such as `"Media Player"` also work. |
| `mode` | `auto`, `stereo`, `direct`, `"pure direct"` |
| `compression` | `off`, `low`, `medium`, `high`, `auto` |
| `dynamic-volume` | `off`, `light`, `medium`, `heavy` |
| `loudness` | `on`, `off` |
| `dynamic-eq` | `on`, `off` |

[Dynamic Compression](https://manuals.denon.com/AVRX3900H/na/en/GFNFSYvdfworfs.php) depends on the incoming soundtrack and the surround settings. [Audyssey Dynamic Volume](https://manuals.denon.com/AVRX3900H/na/en/GFNFSYphwaueoj.php) is a separate loudness adjustment. The receiver can disable settings for particular inputs, speaker setups or modes. Missing settings stay unavailable. Selecting Auto can result in the receiver reporting a specific decoder, so the tool may be unable to confirm Auto by name.

The guarded sender reads the main zone again immediately before a change.
Wake needs two standby readings. The receiver can omit other fields in
standby. Powering down requires the same active source, listening mode,
volume and mute as the snapshot that authorized shutdown. A new input
selection is skipped if its native ID or alias already matches. These
checks cover changes visible in the last read. Signal-dependent commands
also need the same codec, compression, Loudness Management, Dynamic EQ
and Dynamic Volume readings. Already matched or unsupported targets are
skipped. HDMI timing and sample-rate changes alone do not block them. The receiver provides no
atomic compare and set, so a physical remote can still race the final
HTTP request. Read the actual state after dispatch, even on a lost reply.

The command itself is in the first line of the GET request. When the
client still owns a verified persistent connection it can send immediately.
After a close, or when the platform cannot prove socket reuse, the
[guarded sender](../../rust/clients/denon/src/command.rs) opens one
plain IPv4 connection to the selected endpoint, rechecks the original
deadline and cancellation, then makes one write. This avoids a stale
command after a slow reconnect. A short write or missing reply leaves
the result uncertain. The response uses `httparse`, an 8 KiB header
limit, the ordinary body limit and one two-second read budget. Fixed
length and chunked replies finish without waiting for socket closure.

The console setter omits volume, mute and power. The Rust API includes all three. The calling application owns the volume ceiling, main-zone checks and subwoofer timing before power changes.

## Build

From `rust/` use the [pinned toolchain](../../rust/README.md).

~~~powershell
cargo test --locked -p denon-client --lib
cargo build --locked --release -p denon-client --bin denon_read --bin denon_set
~~~

The full CMake build copies the same tools to the native output directory.
Windows reads use WinHTTP. The P4 reads use ESP-IDF's HTTP client. Both parse the
same [XML responses](../../rust/clients/denon/src/reply.rs) with roxmltree.

### Use in another remote

The [independent consumer](../../docs/module-reuse.md#headless-examples)
shows command construction and synthetic responses. Use `avr-control`
alone for the safe core or `denon-client` for transport and XML.

## One receiver interface

Construct `denon_client::Receiver::new(host, model, port)`. Use
`read_zone()` to refresh the controls. Publish a successful reply before
requesting additional signal data with `details(&zone)`. An explicit
HTTP error must stay visible to the caller. The client only retries a
read when a reused idle connection fails.

### Menu keys

Use `MenuKey::named("select")` to resolve a logical key. Call
`send_if_unchanged` once per press. The receiver does not report its menu
cursor. Treat a lost reply as uncertain and leave a repeat to the user.

### Assigned HDMI inputs

`Receiver::inputs(menu_port)` also queries Web Control for the source
names and input assignments on the same host. A positive HDMI number
identifies the assigned connector. Standby operation and availability
depend on model and network settings. The decoder also exposes
`reply::assign` to consumers with another transport.

### Incoming signal and listening mode

The combined diagnostic request includes `GetInputSignal`. The parser follows this [example response](https://github.com/ol-iver/denonavr/issues/363) and keeps only `inputsig[a-e][1-4]` positions with `control="2"`. `Signal::channels` describes the incoming signal. The receiver may drive different speakers in the selected listening mode.

`GetVideoInfo` reports HDMI input and output separately. The parser splits an explicit `SDR`, `HDR`, `HDR10`, `HDR10+`, `HLG` or `Dolby Vision` suffix from each description. A resolution by itself leaves `hdrIn` or `hdrOut` empty. The suffix examples in the tests are synthetic. The installed receiver's range reporting still needs a check during playback.

The [diagnostic parser](../../rust/clients/denon/src/reply.rs) expects
one reply per requested section and one value per requested field.
A repeated section leaves that section unknown. A repeated field clears
only that field. For example, two codec entries leave the input format
unknown even if one matches the last reading. The sample rate, HDMI
details and listening mode can still be available. A repeated input
channel position invalidates the layout because a partial list could
suggest a different channel count.

If compression depends on an ambiguous codec, the puck cancels the
request. Check the next reading before trying again. The [compression
test](../../tests/standalone/check_compression.mjs) exercises this with
a simulated receiver.

Use `read_for(command)` to choose the smallest read that can confirm a
setting. The [puck's driver](../../rust/app/equipment/src/drivers/denon.rs)
checks the reported signal and availability of the control before
changing compression. See [the receiver checks](../../rust/clients/denon/src/tests.rs).

## Read from ESP-IDF

Use the [kiosk example](../../docs/module-reuse.md#esp-idf-clients-outside-the-checkout)
to build the same Rust client in a separate application. The caller
owns the network interface, task, monotonic clock and device settings.

### Guarded commands on ESP-IDF

`send_if_unchanged(command, &zone, deadline, cancelled, signal)` checks
the target, observed state, cancellation and deadline before a single send.

| `SendResult` | What the caller knows |
| --- | --- |
| `Skipped` | No command went out. The command was invalid, a check failed or the deadline passed. |
| `Acknowledged` | The receiver returned HTTP 200. Read back the setting to confirm it. |
| `Uncertain` | The receiver may have applied the command. Obtain fresh state before deciding what to do next. |

### Emulate the receiver test

The test firmware starts a synthetic HTTP receiver on the P4's own TCP/IP stack. The client contacts only `127.0.0.1`. No Wi-Fi, hardware, SSID, credentials or physical receiver are involved. The Windows tests use the same sample XML. The test does not drive the display.

From `tests/esp_idf` in an activated ESP-IDF shell, build the standalone image.

```sh
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o loopback-merged.bin
```

Select **ESP32-P4** in [Espressif's browser emulator](https://espressif.github.io/esp-emulator/), drop the merged image on **Firmware** and choose **Run**. Leave networking off. To automate this locally, extract the [esp-emu 1.5.0 WebAssembly release](https://github.com/espressif/esp-emulator/releases/tag/v1.5.0) and use the directory containing `www`. Node runs only the emulator's JS bindings and checks serial output.

```sh
node check.mjs PATH_TO_ESP_EMU_FOLDER build/loopback-merged.bin
```

Expect **Denon loopback passed (48/48 requests)**. The first 27 requests check model identity, split HTTP chunks, PCM stereo with HDR10 input and unknown output range, a source change, missing diagnostics, recovery into standby after malformed XML and a main-zone inventory with renamed and hidden inputs. A second HTTP server on port 11080 supplies assigned and unassigned HDMI inputs.

The remaining requests check a changed model, a remote volume change and deadlines expiring before or during the final check. Two independent trials start at -45.0 dB. Each sends exactly one empty-body `GET /goform/formiPhoneAppVolume.xml?1+-45.5` and reads back -45.5 dB. The first receives an empty HTTP 200. In the second the server deliberately closes the socket without a reply, so a warning from `httpd_uri` is expected. The emulator may also warn about PVT calibration at boot.

The same test image also runs the [Panasonic observer](../panasonic_bluray/README.md#native-viewer) with a separate local peer. Expect **Panasonic status loopback passed (17/17 requests)** after the receiver result. The peer intentionally declares 128 bytes and sends 19. On ESP-IDF 6.1 the two TCP and HTTP read errors during that short reply are expected. The next poll must recover. A receiver-only Cargo build remains independent of the disc client.

The native baseline passed all 36 requests on ESP-IDF 5.5.4 and 6.1.0 with esp-emu 1.5.0. The Rust port passed the original 36 on 6.1.0. The current trial closes every response and checks 12 additional model requests. All 48 passed on 6.1.0. The [read-only Waveshare receiver](../../desktop/firmware/README.md#read-only-denon) and the [one-step rehearsal](../../desktop/firmware/README.md#one-denon-step) use 6.1.0 with the board drivers. The client sets the XML content type before attaching the body. During the first test on 6.1.0, setting the body after a GET with no content type failed before sending the main-zone query. Radio, LAN timing and physical screen behavior still need a board trial.

## Compare saved readings with the front panel

For AVR-02 and SIG-01, run [denon_info](../../tools/denon_info.py) from the Windows checkout with Python 3.11+ and the Release build of `puck_receiver`. The [reader](../../rust/desktop/src/recording.rs) accepts only `--replay` and a recording on standard input. Each line of the [example](../../denon.example.jsonl) is one completed read, numbered from 1.

```powershell
python -B -m tools.denon_info denon.example.jsonl --check 6 "codec=Dolby Digital | sound=Dolby Surround | hdr_in=HDR10 | hdr_out=SDR" --check 9 "codec=PCM | sound=Dolby Surround"
```

These six fields match. Adding `| hdr_in=HDR10` at reading 9 gives **unavailable**. Changing the reported range at reading 6 to `hdr_out=HDR10` in the comparison gives **different**. Either result exits with code 1. The report shows the two values, elapsed time, read duration and receiver state. Standby, expired and failed reads retain no signal fields.

For a [recorded session](../../docs/live-room.md#check-denon-audio-settings), keep the JSONL and the browser review from the same capture. In **INFO screen notes**, enter observations like `INFO muted=off | db=-46.5 | channels=FL,FR | rate=48 kHz`. Choose **Save notes** and compare them locally.

```powershell
python -B -m tools.denon_info receiver.local.jsonl --notes denon-notes.local.json
```

Only notes starting with `INFO ` are compared. Each marked reading must agree with the saved time, duration and receiver data. Use one entry per reading and include only fields you saw. The report can contain private labels and levels.

| Fields | Values to enter |
| --- | --- |
| `on`, `muted`, `loudness`, `dynamic_eq` | `on` or `off` |
| `db` or `level` | Use one volume scale per reading. For example, `db=-46.5` and `level=33.5` describe the same setting. Enter `level` in half steps from 0 to 98. The report uses the requested scale. |
| `input`, `sound` | Source ID or recording alias, listening mode |
| `codec`, `channels`, `rate` | Incoming audio format, channel names in any order, reported rate with units |
| `hdmi_in`, `hdr_in`, `hdmi_out`, `hdr_out` | Resolution and dynamic range for each side separately |
| `compression`, `dynamic_volume` | Reported setting names |

Compare the physical input label with the private alias mapping separately. The tool ignores letter case in text values. It never infers a codec from a mode, a range from a resolution or power from a lost connection.

## What has been verified

An AVR-X3900H answered model, input, main-zone and combined diagnostic queries in standby. Its reply included all 20 input positions, none active. Compare active signals with [INFO](https://manuals.denon.com/AVRx3900H/na/en/GFNFSYcsmwwkkn.php) using the [read-only report](../../docs/live-room.md#check-denon-audio-settings).

Its `Deviceinfo.xml` advertised these main-zone option numbers. They agree with the parser for `dyncomp`, `loudness`, `dynamicvol` and `dynamiceq`.

| Setting | Values in order from 0 |
| --- | --- |
| Dynamic Compression | Off, Low, Medium, High, Auto |
| Loudness Management | Off, On |
| Audyssey Dynamic Volume | Off, Light, Medium, Heavy |
| Audyssey Dynamic EQ | Off, On |

The offline tests check request encoding and readback against a simulated receiver. Actual writes, per-input availability and decoder names still need a [comparison with the receiver menu](../../docs/live-room.md#check-denon-audio-settings) during use.

Protocol references include the [Denon command tables](https://assets.denon.com/documentmaster/de/ip_protocol_avr-xx100.pdf), the [denonavr HTTP constants](https://github.com/ol-iver/denonavr/blob/main/denonavr/const.py) and [XML requests](https://github.com/ol-iver/denonavr/blob/main/denonavr/appcommand.py).
