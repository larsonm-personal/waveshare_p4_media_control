# Denon AVR main zone

Copy this folder for a single C++17 receiver module. Volume, mute, input selection, power and audio settings all use `denon::Command`. The module also decodes main-zone state, audio format, sample rate, HDMI data and the available sound settings. It has no dependency on the puck, other equipment or Home Assistant.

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

From this folder with CMake 3.24 or later and a C++17 compiler, run

```sh
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

The default build uses TinyXML-2 11.0.0. The Windows transport uses WinHTTP. With Python available, the test server runs on loopback only. Use `-DDENON_CONTROLS_ONLY=ON` to build the command encoder, option parser and comparisons without downloads. For a parent CMake project use `add_subdirectory(modules/denon)` and link `denon`, or `denon_windows` on Windows.

## One receiver interface

```cpp
#include <denon/windows.h>

void selectPlayer(denon::WindowsReceiver& receiver) {
    const denon::Command desired = denon::Input::mediaPlayer;
    auto current = receiver.readFor(desired);
    const auto same = denon::matches(current, desired);
    if (same && !*same) receiver.send(desired);
    // Let the worker check the next reading before advancing the scene.
}
```

Create one `denon::WindowsReceiver` with the local host and expected model name. Call the blocking methods from one worker. The same `send` method accepts `denon::SetVolume{-40.5}`, `denon::Compression::medium`, `denon::DynamicVolume::light`, `denon::SoundMode::stereo`, `denon::SetMute{true}` or `denon::Power::standby`. A disengaged result from `matches` means that the setting cannot currently be checked. An explicit false means that it differs.

Use `readZone()` for the main controls. To display them immediately, publish that result from the worker and optionally continue with `readDetails(zone)` on the same receiver. `read()` combines both steps. The detailed read checks the main zone again after the optional request and returns the latest level and mute state. A changed input, changed listening mode, standby or unavailable diagnostics leaves `signal` empty. The two observations cannot detect a switch away and back between reads.

`readFor(command)` selects the smallest read that can confirm the command. Only compression, Dynamic Volume, Loudness Management and Dynamic EQ need diagnostics. `denon_set` uses this for both the initial check and confirmation.

Use `parseSetting(key, value)` to convert a named option from the table above to an optional command. For example, `parseSetting("input", "MPLAY")` selects Media Player. The caller decides when to send a command and how to handle a missing or delayed response. A UI can supply absolute dB and mute targets without involving the receiver in knob handling.

For a board transport, use `commandPath` for an absolute GET path. For reads, pair `identity` with `parseModel`, `mainZone` with `parseZone`, and `diagnostics` with `parseSignal`. A query with a body needs an XML POST. Preserve the main-zone command order. Use `canReadSignal(zone)` before requesting diagnostics and `sameSignalSource(before, after)` to check a fresh main-zone reply before attaching them. Last-used values can survive standby.

## What has been verified

An AVR-X3900H answered model, input, main-zone and combined diagnostic queries in standby. The device advertised the compression choices and returned `dyncomp`, `loudness`, `dynamicvol` and `dynamiceq` fields. The offline tests check request encoding and readback against a simulated receiver. Actual writes, per-input availability and sound mode reporting still need checking during use.

Protocol references include the [Denon command tables](https://assets.denon.com/documentmaster/de/ip_protocol_avr-xx100.pdf), the [denonavr HTTP constants](https://github.com/ol-iver/denonavr/blob/main/denonavr/const.py) and [XML requests](https://github.com/ol-iver/denonavr/blob/main/denonavr/appcommand.py).
