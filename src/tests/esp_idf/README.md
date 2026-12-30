# Run the dial on an emulated ESP32-P4

This is the **RAM display test** with extra controls for disconnects, stale readings and lost replies. To run the actual Waveshare firmware with the panel, touch and knob drivers, use [the board simulator](../../../desktop/firmware/README.md) with `.\run.ps1 -Firmware`.

Open **Media-puck-P4.html** in Chrome or Edge. A downloaded copy works offline. No installer, local server, network credentials or physical board are needed.

- **Home** starts with a Shield sample. Tap the center to pause or resume. Tap the top for mute. Left and right move the sample by ten percentage points. The sample playback position stays fixed between inputs.
- **Disconnect** drops the dial's link to the mock room. Try **Next input** to switch the mock receiver from Shield to Roku with the handheld. Choose **Reconnect** and watch for Roku's clock. The old clock clears immediately. No preset is checked and no command goes out. Reconnect without changing input to keep a paused movie paused.
- **Player keypad** appears beside the dial when the firmware has a navigation route. Tap arrows or OK to highlight a key. Play/Pause changes sample playback, and Previous and Next change its position. Back and Home send player commands. Tap Done to return. The wheel still adjusts the sample volume. The [Shield example](../../../docs/examples/shield-keypad.json) opens the same page directly from Home and moves Back and Home to the lower corners.
- **Turn** by dragging the grooved rim, scrolling over the face or pressing the Up and Down arrow keys. The dial uses 60 simulated steps per turn and half a decibel per step. Home collects turns for 75 ms, caps each request at 3 dB and keeps the previous level visible until the mock receiver confirms it. Space taps the center when the dial has focus.
- **Scenes** is at the bottom. Pick Blu-ray, Shield, Roku or Phone, or tap the center for All off. Watch the countdown in the center. Tap **Roku** during the wait to cancel standby. The log shows which plug commands were already sent. Playback becomes available when both the input and the player are confirmed.
- **Settings** is at the bottom of Scenes. Drag the list or turn the dial. Tap a row, then return through Scenes to see the result on Home. Try hiding the audio format line or switching between elapsed and remaining time.
- **Restore defaults** is the last Settings row. Tap it, then choose **Cancel** to keep your changes or **Restore defaults** to reset the dial and re-read the current room. **Restart** also resets the sample equipment.
- **Remote -2 dB** simulates a handheld adjustment. Starting at -32 dB, choose **Screen off**, **Remote -2 dB**, then **-**. The log shows a fresh reading of -34 dB and one request for -34.5 dB.
- **Drop reply** loses the next volume or mute response. The mock still applies the command. The dial stops waiting after 1.2 seconds, clears any queued turns and reads the level again. Check the output log for a single send.
- **Screen off** blanks the display. A tap wakes without activating the control beneath it. A turn wakes and checks the receiver before applying the first step. **Restart** boots a fresh copy of the firmware and resets the samples and simulated clock.
- **Output log** shows the last 200 firmware events. With the dial idle, choose a switch and mode, then **Test retries**. The test starts with that switch on in a copy of the room. It runs the first scene that requests this switch off, looking at All off first. If no scene uses it that way, the log says so. **Clear** empties only the displayed history.

Try **Lost** on Plug A to see three read attempts without a write to A. **Stuck on** gives three off requests. **Stale** keeps the original reading and timestamp, so the factory plan retries one write before switching to reads at five seconds. All three stop standby in a running room. **Slow** takes two seconds to respond. **Normal** takes one tick. The test leaves the active scene, playback and volume alone.

## What runs where

The RAM fixture supplies its own [browser controls](browser/) and [worker](worker.mjs). Its [packager](pack.mjs) and [frame comparison](verify.mjs) use the same [boot and display helpers](../../../desktop/firmware/shared/) as the full board simulator.

The browser passes pointer coordinates and signed detents to an ESP-IDF test application in [ESP-EMU 1.5.0](https://github.com/espressif/esp-emulator/releases/tag/v1.5.0). The application runs on the emulated P4. LVGL reads a pointer device and the shared [Rust panel](../../../rust/app/panel/) draws into one 466 x 466 RGB565 buffer. The worker reads that buffer from emulated RAM. JavaScript converts it for the canvas. All page layout, hit testing, scrolling and wake decisions stay in Rust on the emulated CPU.

The [hardware build](../../../hardware/README.md) shares the [demo controller](../../../rust/app/sim/src/dial.rs) and compiled defaults with this test. Its LVGL adapter handles touch and rendering on the panel. Only the test host needs the RAM surface and serial input commands.

The host supplies the framebuffer to the [RAM display](../../../rust/app/product/src/samples/) and owns it for the lifetime of the display. This standalone test keeps the frame internally. The same browser host can read pixels from an external frame when a different firmware allocates one in PSRAM.

The [build script](../../../rust/app/config/build.rs) embeds the
[factory JSON inputs](../../defaults/README.md) in the order specified by
the [file catalog](../../../rust/app/policy/src/documents/files.rs).
Both native traces and ESP-IDF initialize the room through the same
[Rust reader](../../../rust/app/config/src/files.rs).

The browser sends clock ticks while the [scene controller](../../../modules/room_sim/README.md), a player poll or the [volume dial](../../../rust/libs/confirmed-volume/README.md) has work pending. Each tick advances simulated time by 125 ms. The firmware checks the equipment and sends at most one command before returning control. The browser skips busy ticks, so a slow host can take longer than the displayed time. The emulated chip pauses between commands. The six display choices are in memory and timeout values are editable. Use `b` for immediate blanking, or advance the fixture clock through the configured timeout. The fixture supplies synthetic levels, playback, formats and scene changes. It runs silently and has no radio, network clients or hardware drivers. The merged image is for emulation only. Real display timing, touch calibration, wheel pulses and power draw need a Waveshare board.

## Rebuild the HTML

Use a shell with ESP-IDF 5.5.4 activated, CMake 3.24 or later and Node.js 24. Install [the pinned Rust toolchain](../../../rust/README.md#prepare-once). Keep `src`, `rust`, `desktop/firmware/shared`, `modules/room_sim`, `modules/sequencer`, `modules/switch_plan` and `modules/denon` in their repository layout. Use the [pinned ESP-EMU package](../../../third_party/README.md) from the repository root.

```powershell
# The compiler runs on the host. An existing full desktop build also provides it.
cmake -S . -B build/plan-only -DPUCK_PLAN_ONLY=ON
cmake --build build/plan-only --config Release --target puck_config
.\third_party\setup.ps1 -Emulator
$emu = $env:ESP_EMU_DIR
Set-Location src\tests\esp_idf
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o face-merged.bin
$lvgl = 'managed_components\lvgl__lvgl'
node pack.mjs $emu build\face-merged.bin $lvgl build\Media-puck-P4.html
```

The build looks for `puck_config` in the checkout's `build` and `build/plan-only` directories, including their Release folders. To use a different build, pass `-DPUCK_CONFIG_TOOL=<absolute path to host executable>` when configuring ESP-IDF. Rebuild the host tool after changing the parsers. Editing the public JSON alone retriggers generation on the next firmware build.

For [Home IR buttons](../../../desktop/firmware/README.md#try-ir-buttons), set `-DPUCK_DIAL_DEFAULTS=<absolute path to ir-buttons.example.json>` in a separate build. During the `preview` phase the browser keeps the 125 ms timer running for 3.5 seconds. Test controls stay available. The Equipment log identifies a catalog key or a private frame. No signal goes out.

To build an alternate room without changing the factory files, copy `room.json`, `scenes.json`, `display.json` and the whole `pages/` folder from [the defaults](../../defaults/) into a separate folder. Pass `-DPUCK_DIAL_DEFAULTS=<absolute folder path>` in a separate ESP-IDF build directory. For the [three-switch example](../../../docs/examples/switch-scenes.proposal.json), put its `scenes` array in `scenes.json` and its remaining fields in `room.json`, keeping the factory `demo` section. The new list includes Reading lamp. Choosing **Stuck on** for it produces a warning and completes Blu-ray setup. Use the stock files for the reference trace below.

The [IDF component registry](https://components.espressif.com/components/lvgl/lvgl/versions/9.5.0) supplies LVGL 9.5.0 on the first build. For a fully cached build, point `$lvgl` at an unpacked 9.5.0 source directory named `lvgl`. For a new build, set `$env:IDF_COMPONENT_MANAGER='0'` for that shell and use `idf.py "-DPUCK_LVGL_DIR=$lvgl" set-target esp32p4`. Pass that same directory to the build with `idf.py "-DPUCK_LVGL_DIR=$lvgl" build` and to the packager. The HTML includes the emulator, the merged image and the dependency notices. Keep those generated files outside source control.

## Compare with the native dial

The Windows build runs [ir_preview](../../../rust/desktop/src/bin/puck_tests/infrared.rs) against the compiled IR example. `dial_trace` records commands, states, pixels and output from the native firmware fixture. [scene_hosts](../../../rust/app/room/tests/sequence/feedback.rs) compares the Windows room with that fixture after each tap and tick. All three run offline without the emulator. After generating the P4 image, run the following commands from that root using the same `$emu` as above.

```powershell
cmake --build build --config Release --target dial_trace scene_hosts
ctest --test-dir build -C Release -R '^(dial_trace|scene_hosts)$' --output-on-failure
$dir = 'src\tests\esp_idf'
node "$dir\verify.mjs" $emu "$dir\build\face-merged.bin" build\Release\dial_trace.exe
```

The verifier replays the native commands on the P4, compares the UART output messages and each state, and checks every pixel, including unchanged frames. It exits with a failure on a mismatch. The reference run matched 331 states, 172 output lines and 143,757,272 RGB565 bytes. It blocks linked TV standby on a stuck plug and ignores an attempted HDMI-CEC mode change during a TV power request. The trace disconnects on the Shield keypad, changes inputs with the handheld and rejoins Blu-ray and Shield playback. Two shutdowns are interrupted, one during the Plug B write and one on the last tick before receiver standby. It covers held presses, corner misses, bounded volume batches, reversal, mute confirmation, lost readback, a handheld change while dark, blank and wake, canceling a Settings touch, dragging the list without tapping a row, format toggles, scene changes, All off, keypad playback, canceling a reset, restoring defaults and all five switch modes. Invalid slots and modes leave the scene unchanged. This comparison uses the same synthetic data on both targets.

## Drive it from another host

Send one ASCII command per line to the emulated UART. Coordinates start at the top left of the square buffer. The center is (233, 233).

| Line | Action |
| --- | --- |
| `d X Y` | Press or move with the pointer down |
| `u X Y` | Release |
| `c` | Cancel contact without tapping a row or advancing a drag |
| `t X Y` | Press and release at the same point |
| `k N` | Turn by signed steps, positive clockwise |
| `b` | Blank the screen |
| `n` | Disconnect the dial or reconnect it and read the room |
| `i` | Cycle the handheld through distinct configured inputs, even while the dial is disconnected |
| `h` | Turn the simulated handheld down 2 dB |
| `l` | Drop the next volume or mute reply |
| `cec MODE` | Select `independent`, `standby` or `both` for [simulated TV power](../../../desktop/firmware/README.md#try-hdmi-cec) while connected and idle. A failed scene needs a retry or a new selection first. |
| `r` | Switch between Home and the available player keypad while the screen is awake |
| `w` | Advance the clock by 125 ms and poll once |
| `w MS` | Advance by the specified positive number of milliseconds and poll once, even if several timer intervals have elapsed |
| `s SLOT MODE` | Change a switch on the current room, as in the [board monitor](../../../desktop/firmware/README.md#change-the-simulated-room). Use the same slots and modes as `f SLOT MODE`. |
| `f` | Run the default switch test with a stuck output when idle |
| `f SLOT MODE` | Test one zero-based switch slot with `normal`, `slow`, `lost`, `stale` or `stuck` |

At boot the firmware emits one `SWITCH slot default label` line per switch before the first frame. A default flag of 1 identifies the initial selection. The label is the rest of the line and may contain spaces. The browser disables the test when there are no switches or a scene or volume adjustment is in progress.

Each command can emit zero or more `OUTPUT ` lines before its `DIAL` reply. The [serial logger](../../../rust/app/room/src/lib.rs) writes the same timestamped messages used in the simulator. For example, `OUTPUT [128 ms] SIM  Sent Denon volume -0.5 dB to -34.5 dB via room model`. The clock counts simulated milliseconds. Capture the UART stream on the host for a longer history. Firmware does not write logs to flash.

On boot and after each line the app replies with `DIAL address byteCount revision page source dB playing muted firstRow phase navigation`. The last field is 1 when the active player accepts navigation. The source is `Offline` when the dial is disconnected, `Receiver` for a powered receiver with no confirmed player and `Unknown` for missing room state. The `reading` phase waits for a fresh player sample or an earlier request to finish. The `volume` phase keeps the clock running for a batch, a wake read or confirmation when the scene worker is idle. Send `w` at 125 ms intervals while `phase` is anything except `ready` or `failed`. Allow input between ticks. Read the 434,312 bytes at that address before sending more input. The revision advances on redraw. An unchanged value still acknowledges a command. See `emulator.mjs` for a small host adapter shared by the browser and verifier.
