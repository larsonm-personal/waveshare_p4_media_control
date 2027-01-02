# First board and recovery record

Use this for [BOARD-01](../docs/backlog.md#physical-puck) before installing the puck application. Copy the tables to a private directory per unit. Keep original images, device IDs, logs, network names and recovery files out of Git. A successful build only gives a candidate for a bench test.

## Build one diagnostic

Use the [board setup](README.md#build-without-connecting-a-device) and an activated ESP-IDF 6.1 PowerShell at the repository root. Choose a fresh, short directory outside the project and the vendor checkout for each build. On Windows keep the SDK path short too. A long SDK path can exceed the command limit in the generated linker script batch file and leave `sections.ld` missing. The helper retries that generator directly once if it recognizes the long command.

```powershell
.\third_party\setup.ps1 -Board
python -B -m hardware.vendor 01_system_info C:\local\board-info
python -B -m hardware.vendor 01_system_info C:\local\board-info --check
```

Repeat with the example names below and different output directories. The first command for each example extracts that example and the common helpers at the [pinned Waveshare revision](../third_party/versions.json). Git and the IDF component manager may need network access. The tool selects the board, builds and writes `baseline.json`. It never opens a serial port.

Keep the directory intact. The record contains the source revision, SDK, resolved managed component versions, target, allowed revisions, flash settings, offsets, sizes and SHA-256 hashes. Keep a trusted copy of the record separately. Run `--check` before using a saved build. It compares against the record without rebuilding. Both creation and checking use the activated SDK to read the binary partition table. They check the chip revision limits in both images, the app's embedded example and SDK names, boot and table offsets against the configuration, and the app's position and fit in the factory partition. Only the bootloader, table and app belong in these recipes. A passing check cannot identify the connected board or certify recovery.

Keep both SDK command files, `build/flash_args` and `build/flash_project_args`, with the build. The SDK can print a command that uses `@flash_args` directly. Recording, `--check` and `--emulate` compare the mode, frequency and size with the SDK configuration and the JSON recipe. Both command files must list exactly the checked bootloader, partition table and app at the same offsets. A stale command file can put the table where this example needs its app even if all three image hashes match. If a command file is missing or disagrees, rebuild in a fresh directory and check the complete set again.

For a clean rebuild repeat in an empty location with the same pins. Compare the component versions, target, layout and boot observations. Investigate changes in the generated `dependencies.lock` before comparing measurements. Build metadata can change hashes between builds. Check each set of files against its own record.

## Rehearse a saved diagnostic in ESP-EMU

Use Node.js 24 and the same ESP-IDF shell. From the repository root run

```powershell
.\third_party\setup.ps1 -Emulator
python -B -m hardware.vendor 01_system_info C:\local\board-info --emulate
```

Substitute the example and its own directory for each check. The [runner](../desktop/firmware/tests/check_vendor.mjs) gets the verified bytes through a pipe. It boots the vendor image from ROM on a disposable flash map. It never invokes a flash command. Keep the results separate from the unit worksheet.

| Example | What the emulator checks |
| --- | --- |
| `01_system_info` | Boot twice with a simulated power cycle. Check the board selection, configured 32 MiB flash and PSRAM, and the order of internal heap total, free and minimum. |
| `02_buttons` | Drive BOOT and PWR separately. Expect one press and one release for each, with independent counts. |
| `07_limit_switches` | Send one pulse shorter than 2 ms, then three normal pulses on GPIO20 and two on GPIO21. Expect eight and four raw edges and three and two settled falling edges respectively. |
| `10_qmi8658` | Reject an unexpected part ID before configuring it. Supply the expected ID and check configuration writes, sample reads and the displayed values as simulated gravity moves from +Z to -X and back. |
| `11_display_touch` | Read red, green and blue from the panel. Check the white page, dots at the center and both side edges, then Clear. Wait for the timed colors on hardware too. A press and its release can advance two stages. |
| `15_lvgl_demo_v9` | Check that the LVGL task starts and the visible frame changes. No physical frame rate is inferred. |

For `03_wifi` use `--check` only. The unmodified diagnostic retried SDIO initialization in ESP-EMU without a companion radio. That is different from a completed scan finding zero networks. The scan needs the board.

## Offline reference builds

These builds used ESP-IDF 6.1, Waveshare revision `626e5d78`, waveshare_boards 0.3.9 and ESP Board Manager 0.7.5. The Wi-Fi diagnostic resolved esp-extconn 0.3.3. All seven used a bootloader at `0x2000`. At `0x10000`, five examples place their app and two place their partition table. Always read the current build record.

| Example | LVGL | Partition table | App |
| --- | --- | --- | --- |
| `01_system_info` | 9.6.1 | `0x8000` | `0x10000` |
| `02_buttons` | 9.6.1 | `0x8000` | `0x10000` |
| `03_wifi` | 9.6.1 | `0x10000` | `0x20000` |
| `07_limit_switches` | 9.5.0 | `0x10000` | `0x20000` |
| `10_qmi8658` | 9.5.0 | `0x8000` | `0x10000` |
| `11_display_touch` | 9.5.0 | `0x8000` | `0x10000` |
| `15_lvgl_demo_v9` | 9.4.0 | `0x8000` | `0x10000` |

### Clean system-info rebuild

An independent build in an empty directory matched the saved `01_system_info` candidate on 22 managed component versions, SDK settings, flash recipe and partition table. Both bootloaders were 22,160 bytes. Both applications were 567,504 bytes. Byte differences were confined to build timestamps, the app's embedded ELF hash and the trailing checksums and digests. Each set passed its own record check.

The two images each booted twice in ESP-EMU. All four starts reported 633,479 internal heap bytes, 572,779 free and a minimum of 538,956 free at the vendor checkpoint. These are emulator readings. Record fresh measurements on the unit.

## Before writing anything

1. Match the board marking, battery and radio to the [vendor guide](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/ESP-IDF). Record a factory cold boot and check normal USB enumeration in each plug orientation.
2. Follow the exact unit's download-mode procedure. Record buttons, timing and port changes, then exit back to the original firmware. Confirm the physical chip revision and detected flash capacity independently of the build. Stop on an unknown or incompatible part. These candidates require ESP32-P4 v3.1 through v3.99 and 32 MB flash.
3. Establish the supported restore method for this unit and its security state. Preserve the factory package or permitted same-unit backup, verify its integrity and record what it covers, including persistent data and any separate radio firmware. Stop if recovery is uncertain. Do not change security settings for this test.
4. Use only the vendor procedure and the matching example's complete `build/flasher_args.json` file set. Check all offsets first. The [puck layout](partitions.csv), emulator images and individual diagnostics can differ. Never substitute another build's bootloader or partition table.
5. After testing, re-enter download mode, restore the original using the recorded method and compare cold boots and factory functions with step 1. Keep a verified working set with the exact commands and outcomes outside the checkout. Mark it known-good only after a repeatable boot and successful recovery.

| Unit record | Observed value or private file reference |
| --- | --- |
| PCB revision, battery, radio module and firmware | |
| Chip revision, flash, PSRAM, security state | |
| Factory boot, cable, host port, orientation A / B | |
| Download sequence, normal and recovery ports, exit | |
| Original image source, hash, coverage, restore procedure | |
| Diagnostic record, SDK, BSP, wireless and LVGL versions | |
| Clean rebuild, cold boots, restore and post-restore checks | |

## One function at a time

Keep room controls disconnected. Record the image hash with each observation. Save failures as well as successes.

| Vendor example | Measure on the unit | Result |
| --- | --- | --- |
| `01_system_info` | Record flash and PSRAM sizes, internal heap total, free and minimum at the same boot point on two cold starts. Check actual sizes even if the example reports PASS. | |
| `02_buttons` | Record BOOT (GPIO35) and PWR (GPIO2) press, hold, release and any reset or power effect separately. This diagnostic polls every 10 ms and debounces for 30 ms. Check whether pressing the knob itself produces an independent input. | |
| `07_limit_switches` | Mark a start point. Count physical detents and both GPIO 20 and 21 channels over one full turn each way, slowly and quickly. Record polarity, reversal, missed and duplicate events. | |
| `10_qmi8658` | Record the responding address, WHO_AM_I, stationary readings and axis signs as the unit tilts. Check interrupt behavior separately. The on-screen INT levels are samples and can miss a pulse. | |
| `11_display_touch` | Check color sequence, orientation, center and edge taps, a continuous drag and clearing the drawing. Note dead zones and coordinate errors. | |
| `03_wifi` | Record radio startup, scan completion and count with router off and on. Redact SSIDs. Association and reconnect belong to BOARD-03f. | |
| `15_lvgl_demo_v9` | Optional display reference. Record LVGL version, scene, brightness and reported frame timing separately from the application. | |

The default switch example logs `IRQ STATUS` about once per second. Copy the last resting line before each marked turn and the first stable line afterwards. Subtract the starting counts from the ending counts for each pin separately. The `raw` counters include both edges. The `falling` counters count activations after a 2 ms settling interval. Discard a run that crosses a reset or a reversal. Capture the raw transitions independently to measure bounce duration. Do not infer a push switch or assume 60 steps per turn.

| Direction and pace | Detents | GPIO20 raw / falling | GPIO21 raw / falling | Pin levels before / after | Trace or notes |
| --- | --- | --- | --- | --- | --- |
| Clockwise, slow | | | | | |
| Counterclockwise, slow | | | | | |
| Clockwise, quick | | | | | |
| Counterclockwise, quick | | | | | |

Return to the [application checks](README.md#what-to-check-on-arrival) only after the recovery record is complete.
