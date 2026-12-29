# Denon AVR main zone

This C++17 library handles one receiver. Volume, mute, input selection, power, audio settings and menu keys all use `denon::Command`. The module also decodes main-zone state, audio format, sample rate, HDMI data and the available sound settings. The protocol code has no dependency on the puck UI, other equipment or Home Assistant.

## Windows tools

`denon_read.exe --zone HOST` reads power, input, volume, mute and listening mode. `denon_read.exe HOST` also asks for audio and HDMI details while the receiver reports an active input. Both accept `HOST [MODEL [PORT]]` and default to `AVR-X3900H` on port 8080. The standalone reader and `puck.exe --denon` never write. Use `puck.exe --denon-demo` to try controls against an in-memory receiver.

**`denon_set.exe` changes an already-on X3900H.** Changing sources can make existing playback audible. Start at a comfortable level. The program checks the model and current setting, skips an already satisfied request, sends at most one change, then reads back up to four times. It exits with an error if it cannot confirm the result. A changed setting may still have taken effect. Check the receiver before repeating it.

Run `denon_set.exe HOST SETTING VALUE`. Use only on a trusted LAN.

| Setting | Accepted values |
| --- | --- |
| `input` | `BD`, `MPLAY`, `SAT/CBL`, `BT`, `TV`, `NET`, `GAME`, `AUX1`, `AUX2`, `CD`, `PHONO`, `TUNER`. Factory labels such as `"Media Player"` also work. |
| `mode` | `auto`, `stereo`, `direct`, `"pure direct"` |
| `compression` | `off`, `low`, `medium`, `high`, `auto` |
| `dynamic-volume` | `off`, `light`, `medium`, `heavy` |
| `loudness` | `on`, `off` |
| `dynamic-eq` | `on`, `off` |

[Dynamic Compression](https://manuals.denon.com/AVRX3900H/na/en/GFNFSYvdfworfs.php) depends on the incoming soundtrack and the surround settings. [Audyssey Dynamic Volume](https://manuals.denon.com/AVRX3900H/na/en/GFNFSYphwaueoj.php) is a separate loudness adjustment. The receiver can disable settings for particular inputs, speaker setups or modes. Missing settings stay unavailable. Selecting Auto can result in the receiver reporting a specific decoder, so the tool may be unable to confirm Auto by name.

The console setter omits volume, mute and power. The C++ API includes all three. The calling application owns the volume ceiling, main-zone checks and subwoofer timing before power changes.

## Build

In the checkout, run these commands from this folder with CMake 3.24 or later and a C++17 compiler.

```sh
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

The checkout supplies [TinyXML-2](../../third_party/README.md) from its central pin. The Windows transport uses WinHTTP. The optional Python HTTP test talks only to a loopback server.

### Use in another remote

Use `add_subdirectory(modules/denon)` in a C++17 project. Link `denon` for the protocol or `denon_windows` for WinHTTP. Supply `tinyxml2::tinyxml2` before adding the module or install TinyXML-2 with its CMake package (tested with 11.0.0). No puck build scripts are needed. See the [small remote](../../tests/module_reuse/remote.cpp).

- `DENON_CONTROLS_ONLY=ON` builds the commands and option parser without XML, network code or tests.
- `DENON_BUILD_EXAMPLES` controls the Windows reader and setter. They default to off when embedded and on for standalone and puck builds.
- `DENON_BUILD_TESTS` enables protocol tests. The HTTP test also needs the Windows tools and Python.

## One receiver interface

```cpp
#include <denon/windows.h>

void selectPlayer(denon::WindowsReceiver& receiver) {
    const denon::Command desired = denon::Input::mediaPlayer;
    auto current = receiver.readFor(desired);
    const auto same = denon::matches(current, desired);
    if (same && !*same) receiver.send(desired, &current.zone);
    // Let the worker check the next reading before advancing the scene.
}
```

Create one `denon::WindowsReceiver` with the local host and expected model name. Call the blocking methods from one worker. The same `send` method accepts `denon::SetVolume{-40.5}`, `denon::Compression::medium`, `denon::DynamicVolume::light`, `denon::SoundMode::stereo`, `denon::SetMute{true}` or `denon::Power::standby`. A disengaged result from `matches` means that the setting cannot currently be checked. An explicit false means that it differs.

Call `readInputs()` on `WindowsReceiver` or `EspReader` for a separate main-zone inventory. It checks the model, uses zone 0 of `Deviceinfo.xml` and joins `GetRenameSource` and `GetDeletedSource` by factory function. Match `source` through `inputFromName()`. The editable `label` can be empty or duplicated. Missing `visible` means the receiver supplied no usable flag. If the main-zone read fails, Windows throws and the ESP reader returns an empty list.

### Menu keys

Use `denon::MenuKey::enter` directly or call `denon::parseMenuKey("select")` to get an optional `Command`. The other logical names are `up`, `down`, `left`, `right`, `back`, `option`, `info`, `setup_open` and `setup_close`. [Denon's protocol](https://assets.denon.com/DocumentMaster/UK/AVRX3000_PROTOCOL_1020__V03.pdf#page=26) has separate Setup on and off commands. Check support on the target model.

Call `sendIfUnchanged` once per press with the displayed main zone. There is no menu position in the status report, so `matches` returns an empty optional for keys. Keep presses out of setting retries, even if the receiver disconnects before acknowledging the command. `parseSetting` and the console setter accept only settings.

### Assigned HDMI inputs

Only `readInputs()` also checks [Web Control](https://manuals.denon.com/AVRX3900H/NA/en/RQIFSYzprtydut.php) on the same host. The AVR-X3900H serves that menu on port 11080. The optional `menuPort` argument lets a test receiver supply a different port. The main-zone list remains available if the menu is offline.

- `hdmiPort` reports the [Input Assign](https://manuals.denon.com/AVRx3900H/na/en/GFNFSYicezyjvb.php) setting. A positive value is the connector number. Zero means the menu explicitly lists a dash. An empty optional means no reliable assignment was reported. A menu setting cannot identify a connected player.
- For a different transport, fetch `sourceNames` and `inputAssign` with GET and call `parseHdmiAssignments(inputs, names, assignments)`. The first table matches `Deviceinfo.DefaultName` to `SourceRename.Default`. Use its source index to find the second table's row. Then resolve the HDMI choice through `SelectionList`. The [test data](tests/sample.h) includes two identical labels and out-of-order rows.
- These paths and XML fields were checked on an installed receiver in network standby. Other models may omit the menu or report different names. Normal status polling, scene selection and volume control use only the main interface.

Use `readZone()` for the main controls. To display them immediately, publish that result from the worker and optionally continue with `readDetails(zone)` on the same receiver. `read()` combines both steps. The detailed read checks the main zone again after the optional request and returns the latest level and mute state. A changed input, changed listening mode, standby or unavailable diagnostics leaves `signal` empty. The two observations cannot detect a switch away and back between reads.

The combined diagnostic request includes `GetInputSignal`. The parser follows this [example response](https://github.com/ol-iver/denonavr/issues/363) and keeps only `inputsig[a-e][1-4]` positions with `control="2"`. `Signal::channels` describes the incoming signal. The receiver may drive different speakers in the selected listening mode.

`GetVideoInfo` reports HDMI input and output separately. The parser splits an explicit `SDR`, `HDR`, `HDR10`, `HDR10+`, `HLG` or `Dolby Vision` suffix from each description. A resolution by itself leaves `hdrIn` or `hdrOut` empty. The suffix examples in the tests are synthetic. The installed receiver's range reporting still needs a check during playback.

`readFor(command)` selects the smallest read that can confirm the command. Only compression, Dynamic Volume, Loudness Management and Dynamic EQ need diagnostics. `denon_set` passes the original zone to `send` to recheck the active input and listening mode after model identification. It confirms these four settings only on that same source. A requested mode change must keep the input, and input selection must reach the requested destination. The check and write are separate HTTP requests, so a remote can still switch sources between them.

The [compression button](../page_config/README.md#equipment-buttons), `denon_set` and scene worker share the `compressionBlock` check through the Denon module. A receiver can retain a compression level on PCM, in Direct mode or with Dolby Loudness Management off. `matches` returns no value for an unavailable target, even when that stored level matches. DTS can offer fixed levels without Auto. The console also rejects compression readback if the codec changed after the write.

The button checks the current signal, decoder mode, reported controls and Dolby Loudness Management. The [P4 adapter](../../hardware/main/room/commands.cpp) supplies the displayed zone and signal to the receiver guard before a write. A matching level needs no command. An unrecognized codec or mode keeps the button disabled.

Use `sendIfUnchanged(command, expectedZone, deadline)` when another controller might have changed the main zone. This rechecks the receiver model and requires the same active input, listening mode, known volume and known mute state. Both Windows and ESP-IDF return [the same three outcomes](#guarded-commands-on-esp-idf). A failed guard skips the write. If the command was acknowledged or its reply was lost, read the zone again. A later matching level alone cannot prove which remote made the change. The caller owns the desired target, authorization and any decision to retry.

Use `parseSetting(key, value)` to convert a named option from the table above to an optional command. For example, `parseSetting("input", "MPLAY")` selects Media Player. The caller decides when to send a command and how to handle a missing or delayed response. A UI can supply absolute dB and mute targets without involving the receiver in knob handling.

For another transport, use `commandPath` for an absolute GET path. For reads, pair `identity` with `parseModel`, `mainZone` with `parseZone`, and `diagnostics` with `parseSignal`. A query with a body needs an XML POST. Preserve the main-zone command order. Use `canReadSignal(zone)` before requesting diagnostics and `sameSignalSource(before, after)` to check a fresh main-zone reply before attaching them. Last-used values can survive standby.

## Read from ESP-IDF

The `denon` component uses [esp_http_client](https://docs.espressif.com/projects/esp-idf/en/v5.5.4/esp32p4/api-reference/protocols/esp_http_client.html) and privately requires a component named `tinyxml2` providing `tinyxml2.h` and its implementation. Add the receiver and your TinyXML-2 component to `EXTRA_COMPONENT_DIRS` before the ESP-IDF project include. List `denon` under `PRIV_REQUIRES` in the application component.

The [puck's TinyXML-2 component](../../third_party/esp_idf/tinyxml2/CMakeLists.txt) uses the same pin as Windows. The [loopback project](tests/esp_idf/CMakeLists.txt) selects it in this checkout. For offline builds, set `FETCHCONTENT_SOURCE_DIR_TINYXML2` to a local TinyXML-2 11.0.0 source directory.

```cpp
#include <denon/esp_idf.h>

// Construct once, then poll from the network worker after the LAN is up.
denon::EspReader receiver("receiver.example", "AVR-X3900H");

std::optional<denon::Reading> pollReceiver() {
    auto zone = receiver.readZone();
    if (!zone) return {};
    // Publish *zone here if you want the controls before the slower details.
    return receiver.readDetails(*zone);
}
```

The application initializes networking and the default event loop. Give a worker sole ownership of each reader. Use a bare host or IPv4 address and optionally a third argument for the port (default 8080). These are blocking cleartext reads on the local network. Keep them off the display task. The HTTP client uses a 2 s network timeout, disables redirects and shares the 256 KiB response limit with Windows.

`read()` combines the two calls. An empty result means the current observation is unavailable. Discard stale values and let the caller schedule the next poll. A missing diagnostic endpoint can still yield a refreshed zone with an empty `signal`. Changing input or listening mode during diagnostics also clears the signal. Standby skips diagnostics. The client checks the receiver model on first use and after a failed zone read. Call `reset()` on wake or a network change. `EspReader` exposes reads only.

The [stream reader](src/esp_idf.cpp) handles the AVR-X3900H's HTTP/1.0 identity response. The receiver ends the XML by closing the connection. A response with a declared length or chunk framing still has to finish in full. The [external test](../../tests/standalone/check_receiver.mjs) exercises both cases through the emulated P4's TCP/IP stack.

### Guarded commands on ESP-IDF

For a worker that also controls the receiver, construct `denon::EspReceiver` with the same arguments. Call `sendIfUnchanged(command, expectedZone, deadline)` with the observed starting zone and an absolute `std::chrono::steady_clock` deadline. It checks the deadline before polling and again just before dispatch. It rechecks the receiver model and compares the active input, listening mode, volume and mute with the starting zone using the same rules as Windows. For a signal-dependent goal, pass the original `Signal` as the optional final argument. A codec change during preflight then skips the write even when both codecs support the selected level. A second remote can still intervene between the final read and the command.

| `denon::SendResult` | What the caller knows |
| --- | --- |
| `skipped` | No command went out. The command was invalid, a check failed or the deadline passed. |
| `acknowledged` | The receiver returned HTTP 200, possibly with an empty body. Read back the setting to confirm it. |
| `uncertain` | The receiver may have applied the command. Read fresh state before deciding what to do next. |

Use `readZone()` for volume or mute and `read()` for settings that require diagnostics. The caller owns arming, confirmation timeouts and retry decisions. The adapter never retries a command. The loopback test exercises a single absolute volume step. Other settings still need their own trials.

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

Expect **Denon loopback passed (36/36 requests)**. The first 18 requests check model identity, split HTTP chunks, PCM stereo with HDR10 input and unknown output range, a source change, missing diagnostics, recovery into standby after malformed XML and a main-zone inventory with renamed and hidden inputs. A second HTTP server on port 11080 supplies assigned and unassigned HDMI inputs.

The remaining requests check a changed model, a remote volume change and deadlines expiring before or during the final check. Two independent trials start at -45.0 dB. Each sends exactly one empty-body `GET /goform/formiPhoneAppVolume.xml?1+-45.5` and reads back -45.5 dB. The first receives an empty HTTP 200. In the second the server deliberately closes the socket without a reply, so a warning from `httpd_uri` is expected. The emulator may also warn about PVT calibration at boot.

All 36 requests passed on ESP-IDF 5.5.4 and 6.1.0 with esp-emu 1.5.0. The [read-only Waveshare receiver](../../desktop/firmware/README.md#read-only-denon) and the [one-step rehearsal](../../desktop/firmware/README.md#one-denon-step) use 6.1.0 with the board drivers. The client sets the XML content type before attaching the body. During the first test on 6.1.0, setting the body after a GET with no content type failed before sending the main-zone query. Radio, LAN timing and physical screen behavior still need a board trial.

## Compare saved readings with the front panel

For AVR-02 and SIG-01, run [denon_info](../../tools/denon_info.py) from the Windows checkout with Python 3.11+ and the Release build of `puck_receiver`. The [reader](../../desktop/denon/replay.cpp) accepts only `--replay` and a recording on standard input. Each line of the [example](../../denon.example.jsonl) is one completed read, numbered from 1.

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
| `db`, `input`, `sound` | Numeric level in dB, source ID or recording alias, listening mode |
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
