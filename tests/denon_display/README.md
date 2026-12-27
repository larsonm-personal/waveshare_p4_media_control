# Denon display on the emulated ESP32-P4

For the **Waveshare panel and real input drivers**, run `.\run.ps1 -Firmware -DenonLoopback` from the repository root. See [the board test](../../desktop/firmware/README.md#read-only-denon). The steps below use the RAM display for fine control of reply timing and memory measurements.

Open **Denon-P4-display.html** in Chrome or Edge. The dial reads a synthetic receiver on the P4's own TCP loopback interface. All processing stays inside the browser. No real receiver, Wi-Fi credentials, Home Assistant or media playback are involved.

## One-step loopback

`.\run.ps1 -Firmware -DenonStepDemo` uses a separate [board fixture](step/board_step.cpp). The [native trace](step/step_trace.cpp) and the board drive the [same dial](step/step_dial.h). Both consume completed observations through [DenonStep](../../adapters/denon/denon_step.h). The board worker issues HTTP requests and the native trace supplies the expected readings. The [protocol fixture](../../modules/denon/tests/esp_idf/step_fixture.h) supplies an independent URL and sample main-zone replies for checking the actual wire traffic. See [the five scenarios](../../desktop/firmware/README.md#one-denon-step).

## Try it

| Test | What to look for |
| --- | --- |
| Start on Blu-ray | The main zone shows BD at -42.5 dB, Stereo, PCM 2.0 at 48 kHz and HDMI 2160p HDR10 in / 1080p out. The simulated receiver supplies no output range. No playback timeline appears. |
| Hold reply > Settings > scroll > Release | The dial still takes input while the server holds a request. The list stays in place when the reply arrives. Home now shows muted MPLAY. The sidebar reports -43.0 dB. This sample has no signal details, so the previous PCM and HDMI lines disappear. |
| Standby, then Disconnect | Standby is an observed power state. A failed main-zone query clears power, input, volume and mute. Pick a source to reconnect. |
| Hold reply > Expire data > Release | The six-second freshness window has passed. The late reply cannot restore the old reading. Select Blu-ray or Media player for a new one. |
| Timeout > Blu-ray | The server delays a good response past the client's two-second timeout. The face clears. The next read identifies the receiver again and restores BD. |

Open **Internal RAM** below the controls. Pick **Media player**, then **Read 32 KiB sample**. The main zone should return to BD and the low point should fall. Read the larger sample again after Standby. **Restart** starts a new measurement. The displayed values cover the entire emulated system and depend on the order of the inputs.

The receiver controls in the sidebar select test replies. The dial only changes local display settings. Drag the list or turn the rim to scroll. Try hiding the audio and video details. Settings stay in RAM until restart. The knob has no volume action in this demo.

## How it works

- `modules/denon` owns HTTP, model verification and XML parsing. One FreeRTOS worker owns an `EspReader`. It sends the existing read queries to 127.0.0.1. Denon uses HTTP POST for some queries. The loopback server checks paths and bodies against the reader's three queries.
- `adapters/denon/denon_face.cpp` formats an observation for the round screen. The Windows dashboard and P4 use the same adapter. Neither library depends on the other.
- [The test receiver](receiver.cpp) and its worker handoff serve both display hosts. The portable [Denon dial](../../adapters/denon/denon_dial.cpp) owns local Settings and screen state. [DenonPoll](../../adapters/denon/denon_poll.cpp) tracks observations and expiry for Windows and the P4. The RAM test asks for a combined observation per command. The board publishes the main zone first and schedules diagnostics separately. The LVGL thread handles input and consumes finished reads. One read can be outstanding. A held request is acknowledged only after the server receives it.
- `src/tests` supplies the off-screen display, pointer device, UART and browser host. The UI-only firmware and the original Denon loopback test still build separately.

The emulator pauses between inputs. **Expire data** advances the test clock six seconds. **Timeout** exercises the actual client timer by delaying the server for 2.4 emulated seconds. A held request has a separate 1.8-second limit in running chip time, so many consecutive interactions can also cause it to fail. A manual hold demonstrates navigation during a pending read. The test harness waits for the result of a normal sample change. This is a request-driven test with no background LAN polling.

## Build and compare

Use an activated ESP-IDF 5.5.4 shell, CMake 3.24 or later and Node.js 24. Use the [pinned ESP-EMU package](../../third_party/README.md). Run these commands from the repository root in PowerShell. The first build fetches LVGL 9.5.0 and TinyXML-2 11.0.0.

```powershell
.\third_party\setup.ps1 -Emulator
$emu = $env:ESP_EMU_DIR
Set-Location tests\denon_display
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o denon-screen.bin
$hostDir = '..\..\src\tests\esp_idf'
node "$hostDir\pack.mjs" $emu build\denon-screen.bin managed_components\lvgl__lvgl build\Denon-P4-display.html . build\_deps\tinyxml2-src\LICENSE.txt
```

For the frame comparison, first configure the normal Windows build at the repository root. From the same `tests\denon_display` shell, run

```powershell
cmake --build ..\..\build --config Release --target denon_display_trace
node "$hostDir\verify.mjs" $emu build\denon-screen.bin ..\..\build\Release\denon_display_trace.exe --heap
```

Windows parses the shared sample XML locally. The P4 receives the XML over HTTP. The verifier compares each state and every RGB565 byte. The extended run matched 43 states and 18,675,416 bytes. The last nine steps feed simulated disc and Cast observations to the [shared player adapter](../../adapters/denon/player_report.cpp), including unknown playback speed, a running clock, pause, a live stream and inactive HDMI. The optional `--heap` flag prints free internal memory, the minimum since boot and the largest available block after each command. A warning about the receive timeout and a failed server send are expected during the deliberate timeout.

## Memory and hardware

The emulator models the [Waveshare's 32 MB of PSRAM](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X). The display host provides one 434,312-byte RGB565 frame. The P4 application requests that frame through [ESP-IDF's external RAM allocator](https://docs.espressif.com/projects/esp-idf/en/v5.5.4/esp32p4/api-guides/external-ram.html) and checks its address before starting the reader. Regular allocations stay in internal memory. The UI-only test still uses its own internal frame.

If upgrading an existing local build, save any custom `sdkconfig` first. Run the target selection step above to pick up the new `CONFIG_SPIRAM=y` and `CONFIG_SPIRAM_USE_CAPS_ALLOC=y` defaults. The first UART report confirms the external heap size and frame size. Each subsequent `RAM` line describes internal memory in bytes.

| Run | Minimum free | Free at end | Largest free block at end |
| --- | ---: | ---: | ---: |
| Original 30 steps, internal frame | 31,576 | 47,312 | 31,744 |
| Same 30 steps, external frame | 457,916 | 471,776 | 425,984 |
| Original 34 steps, external frame | 328,736 | 471,560 | 425,984 |
| 43 steps with player reports, external frame | 327,560 | 471,640 | 425,984 |

Steps 31 through 34 clear the current source or signal before reading the larger diagnostics twice. Each synthetic response has 240 additional XML parameters before the normal PCM and HDMI data. This exercises HTTP buffering and the XML tree while the server is also using memory. It does not measure the installed receiver's reply size or establish a safe maximum.

The comparison covers the emulator only. On the board, check the vendor display driver's DMA and alignment requirements, confirm PSRAM placement, and repeat the reads with Wi-Fi and the real panel active. Measure the largest free block as well as total free memory before enabling another reader.
