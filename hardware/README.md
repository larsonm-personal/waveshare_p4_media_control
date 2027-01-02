# Waveshare P4 hardware build

All profiles build the [Rust application](../rust/README.md). Install both pinned compilers and nightly rust-src before building. ESP-IDF still controls the final link and packaging.

This target is for the **ESP32-P4-Knob-Touch-AMOLED-1.75**. It starts the Waveshare display and touch drivers and mounts the same [LVGL pages](../src/README.md) and [demo controller](../rust/app/sim/src/dial.rs) as the emulated dial. The panel uses the vendor LVGL task. The standard build has no browser command parser or test framebuffer.

**The room is simulated.** Tap the middle to pause, select a scene or drag through Settings. The [knob driver](../rust/app/product/src/platform/controls.rs) collects direction pulses for volume and scrolling. The [factory JSON files](../src/defaults/README.md) are compiled in. The UART log labels equipment actions `SIM`. The board initializes the wireless coprocessor link after starting the display. It has no network credentials, starts no scan or pairing, and sends no room commands. Physical pulse measurements, sleep and a power-cycle check still need the board.

The standard image accepts `cec independent`, `cec standby` and `cec both` on the mock room UART. The [monitor](../desktop/firmware/README.md#try-hdmi-cec) reads the last two fields of each `ROOM` report for the current mode and whether it can change. Restart resets the mode. These commands affect only the mock TV and receiver.

At boot, `SWITCH` lines give the slot, selection flag and public label for each simulated switch. [The demo room](../rust/app/product/src/demo/room.rs) sends `READINGS` at boot and whenever an observed value changes. The tab-separated fields after the prefix are the Denon input or power state, TV power, player, receiver audio summary and one reading per switch in slot order. Keep empty fields. An empty audio summary is valid. Custom input names appear as `custom input`. These lines are visible in **Serial**. The **Equipment** log uses `OUTPUT` lines.

**Review draft > Save draft JSON** sends a single line starting with `DRAFT` and a space on UART. The JSON that follows is a [scene object](../docs/switch-subscenes.md#save-a-scene-object) with public route names and switch group IDs. The browser monitor offers that object as a file. The board leaves flash and equipment alone.

In the basic display demo, **Save display** writes one [ESP-IDF NVS record](../rust/app/storage/src/wheel.rs) named `puck/display_v1`. It contains the screen timeout in seconds, sleep timeout in minutes and four switches. Boot reads it over the built-in settings. A missing record leaves the compiled values intact. Confirming **Restore defaults** saves the factory display policy. A failed save or erase leaves the current display in place for retry.

Run this exact application on Windows with the [board simulator](../desktop/firmware/README.md). The browser models the CST9217, GPIO inputs and panel around the ESP32-P4. The hardware project stays independent of the emulator.

The optional [Denon loopback test](../desktop/firmware/README.md#read-only-denon) sets `PUCK_DENON_LOOPBACK=ON` in a separate `build-denon` directory. It uses the same board setup and LVGL task with a read-only receiver instead of the simulated scenes. Only this build links the synthetic HTTP server. Its console also accepts [simulated disc and Cast reports](../desktop/firmware/README.md#follow-the-player) independently of receiver replies. Wireless initialization is skipped. The server is for emulation only.

The separate [step rehearsal](../desktop/firmware/README.md#one-denon-step) sets `PUCK_DENON_STEP_DEMO=ON` in `build-step`. One worker uses the ESP-IDF Denon client against `127.0.0.1`. The simulated main zone accepts one specific absolute volume command. The browser can select receiver behavior. Only the dial can arm or request the step. The wireless link remains off.

The [Bluetooth simulation](../desktop/firmware/README.md#bluetooth-media-keys) uses `PUCK_HID_DEMO=ON` and `build-hid`. The panel, knob and scene worker operate normally. A [test adapter](../rust/app/product/src/demo/hid.rs) supplies simulated peer events on UART. It skips radio initialization and saves no bonds. Select only one optional build at a time.

## Build without connecting a device

Use [ESP-IDF v6.1](https://github.com/espressif/esp-idf/releases/tag/v6.1) with the ESP32-P4 tools. On Windows choose a short SDK path such as `C:\esp\idf61` to keep the SDK linker script command within the shell limit. The [RAM display test](../src/tests/esp_idf/README.md) keeps its own IDF 5.5.4 build.

First build the native configuration compiler at the repository root. Skip this step if the desktop build already provides `puck_config`.

```powershell
cmake -S . -B build/plan-only -DPUCK_PLAN_ONLY=ON
cmake --build build/plan-only --config Release --target puck_config
```

In an activated IDF 6.1 shell at the repository root, install the pinned board tools and fetch the [Waveshare helpers](../third_party/README.md). The script uses a versioned sparse checkout and sets `WAVESHARE_KNOB_DIR` for this shell. Add `-Emulator` to prepare the offline simulator too.

```powershell
.\third_party\setup.ps1 -Board
```

Set `WAVESHARE_KNOB_DIR` again in a fresh shell. Select the board before the first build or after changing the board package. The [manifest](main/idf_component.yml) and [lockfile](dependencies.lock) pin the managed drivers. The generator creates ignored files in `components/gen_bmgr_codes`. Unsigned demo builds also use [sdkconfig.demo](sdkconfig.demo) and keep their SDK settings in the selected build directory.

```powershell
Set-Location hardware
$env:IDF_TARGET = 'esp32p4'
idf.py bmgr -b esp32_p4_knob_touch_amoled_1_75
idf.py build
```

The app is `build/media_puck.bin`. This procedure stops at compilation. The tested image reports ESP32-P4 revisions **v3.1 through v3.99** and 32 MB flash. Verify those limits with `python -m esptool --chip esp32p4 image-info build/media_puck.bin`. Compare with the actual chip and confirm USB recovery in [BOARD-01](../docs/backlog.md#physical-puck) before flashing. The separate RAM test image has a different bootloader, flash size and partition layout.

The [Waveshare board pack](https://components.espressif.com/components/waveshare/waveshare_boards) 0.3.9, helper sources, [display adapter](https://components.espressif.com/components/espressif/esp_lvgl_adapter) 0.7.3 and [esp-extconn](https://github.com/espressif/esp-extconn) 0.3.3 use Apache-2.0. [ESP Board Manager](https://components.espressif.com/components/espressif/esp_board_manager) 0.7.5 uses the Espressif Modified MIT License. [LVGL](https://github.com/lvgl/lvgl/tree/v9.5.0) 9.5.0 uses MIT. The hardware target takes its panel and wireless settings from the vendor checkout. Keep the generated board defaults last in CMake. They select warning-level bootloader logging to fit the space before the partition table.

## Signed board profile

Builds with setup and recovery compile the [setup page files](../src/defaults/pages/setup/) into button tables with the Python interpreter from ESP-IDF. See [maintenance buttons](../src/defaults/README.md#maintenance-buttons) for the format. The generated header stays in the build directory.

**Settings > Network info** shows the [build date and revision](../docs/live-room.md#find-webmin-and-identify-the-build) even when the board is offline. The unsigned factory profile starts offline. The page reads the current Wi-Fi station when available and displays the network name, IPv4 address and a four-bar signal icon. Bars light at -85, -75, -65 and -55 dBm. The page itself does not initiate a connection. On a [provisioned release build](release/README.md#protected-storage), the room manages Wi-Fi and Webmin. Use [Phone setup](../docs/live-room.md#first-wi-fi-connection) for a new network.

On the board profile, **Restore defaults** requires a separate local confirmation. It clears the saved display preferences, setup layouts and public wheel, then restarts so the startup task rebuilds the dial. Wi-Fi and equipment links stay in place. The [release test](../desktop/firmware/tests/updates/check_release.mjs) verifies that the reset starts on its own and the factory display settings return.

Follow the [release instructions](release/README.md) for an independently verifiable app and a serial recovery ZIP. Run `python -B -m hardware.release.tests.check_release` from the repository root in the activated build environment for a disposable rehearsal. It uses the same project, display drivers, factory JSON and NVS. The [board controller](../rust/app/product/src/board/mod.rs) starts local setup on an unconfigured puck. The [startup checks](../rust/app/update/src/lib.rs) run on signed profiles. The release uses a local grant in [live Webmin](../docs/firmware-updates.md#live-webmin) and excludes the rehearsal login and upload services.

The release build has its own defaults and configuration under `build-release`. The tool signs the application after IDF finishes. Ignore the generic flashing suggestion from IDF. Its intermediate `media_puck.bin` is unsigned. The [serial package](release/README.md#inspect-the-serial-package) uses the final signed file.

## Bluetooth board trials

The ordinary release leaves Bluetooth off. To build the [single-role trials](../modules/hid_remote/README.md#bluedroid-board-trials), add `--ble input` or `--ble output` to the [release command](release/README.md#bluetooth-variants). The board and its external controller own all radio traffic. No UART fixture is present. Leave `--ble dual-experimental` for the combined hardware check after both roles pass independently.

## What to check on arrival

Start with the [vendor diagnostic builds and recovery worksheet](bring-up.md). Keep the factory image and completed record private.

- Start with [Waveshare's examples](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/ESP-IDF). Confirm the chip revision, 32 MB flash, PSRAM, display, touch orientation and USB recovery. Record the original firmware before trying the application.
- Check that the display starts at 40% brightness. Test taps near the edge and center, dragging Settings, canceling Restore defaults and switching scenes. The adapter owns touch and display refresh. The demo reads the P4 timer on each input and polls the room every 125 ms.
- Let the idle timeout blank the display. Check that the first tap only wakes it and that a turn on Home waits for a volume reading. The current firmware draws a black frame and keeps the panel running. The [live P4 check](../tests/standalone/check_idle.mjs) uses the HTTPS editor to set two seconds, watches RGB565 pixels and exercises touch, GPIO 2 and the knob. The [signed simulation](../desktop/firmware/README.md#wake-the-display) covers the separate demo. Verify the physical PWR key and a working wake source before enabling CPU sleep. Measure power and choose sleep modes in [BOARD-04](../docs/backlog.md#physical-puck).
- Turn the knob slowly in each direction, then rapidly. Use the [panel trial input counts](../docs/p4-graphics.md#measuring-knob-and-power-inputs) to check GPIO 20 and 21 against the pulse count, measure bounce and confirm one half-decibel step per detent. The LVGL task drains the signed count every 16 ms. Verify Settings scrolls without a volume change.
- The vendor's `knob_wireless` uses `esp-extconn` over SDIO. Check startup with the router off and repeat using the vendor Wi-Fi example. Bluetooth is disabled in the ordinary release. Verify the radio and its firmware separately before the HID trials.

## Flash layout

[Layout 3](partitions.csv) reserves 80 KiB for NVS at `0x9000`, 8 KiB for boot selection and rollback, 4 KiB for PHY and two 6 MiB app slots at `0x20000` and `0x620000`. The 10 MiB FAT volume `update` starts at `0xc20000`. The 256 KiB `remotes` data partition follows at `0x1620000`. The [serial package check](release/README.md#inspect-the-serial-package) verifies the complete table. An earlier partition layout needs a fresh installation. A normal update cannot change the partition table.

The board and [update rehearsal](../desktop/firmware/README.md#signed-firmware-updates) use one volume for updates, public settings and the [Wi-Fi](../modules/wifi_settings/README.md) and [Home Assistant](../modules/ha_enrollment/README.md#shared-account-settings) entry files. A first mount can format an erased volume. Damaged media require separate recovery. The personal SD card and private settings stay off that drive.

The combined board image measured 4,194,304 bytes before signing. Allow space for the signature sector in each 6,291,456-byte slot. Recheck sizes in the release build log when changing the firmware or SDK.

The bootloader includes [ESP-IDF rollback support](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32p4/api-reference/system/ota.html). The ordinary board build has no uploader or first-boot confirmation for an OTA candidate. Do not deploy it as an OTA update. The [signed update tests](../tests/ota_probe/README.md) exercise the production Rust writer, validation and rollback on virtual flash. See the [LAN and USB study](../docs/firmware-updates.md) and [remaining board checks](../docs/backlog.md#firmware-updates) before enabling updates.
