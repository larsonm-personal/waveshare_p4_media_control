# Media closet IR controller

The Athom / IoTorero AR01V3 in the closet already runs this ESPHome extension. **No flash is needed** to learn a button or use this client. The Windows simulator does not transmit IR. The client below talks directly to the controller over the encrypted ESPHome native API on TCP 6053. Home Assistant can stay connected independently. The Tapo plugs remain in Home Assistant.

**Change for existing scripts.** `ir.py replay BOOT ID` now reads and previews the capture. Append `--transmit` to request one physical transmission. The native ESPHome `ir_replay` action remains immediate. This change applies only to the Python client.

## Learn one button

Start with a short press of **Info** on the Denon or Panasonic remote, aimed at the AR01V3 in the closet. Verify the blaster can see the equipment's front IR windows with the doors closed. The first test should be reversible and have an obvious on-screen result.

From `modules\closet_ir`, use Python 3.11 or later. Skip the first two lines if the local virtual environment already exists.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe ir.py history
.\.venv\Scripts\python.exe ir.py latest
```

The client prompts for the node's ESPHome **API encryption key** or takes `ESPHOME_IR_KEY` from the process environment. Use the existing key. Never paste it into chat, the code or a command line. The default node is `iotorero-ir-rf`. Use `--expected-name studio-ir` for a different ESPHome node. This also changes the default host to `studio-ir.local`. Put `--host <reserved-IP>` before the action to connect by address. The client still checks the configured node name. Use the ESPHome `name` field, which may differ from the friendly name.

Check the newest entry's age, waveform and ID. Aim the same key twice and compare the captures. The receiver can see noise and the blaster's own output. Use the `boot` value and `id` from the same history response. Replace the example numbers below.

```powershell
.\.venv\Scripts\python.exe ir.py get 32
.\.venv\Scripts\python.exe ir.py save denon.info 81 32 --carrier-hz 38000
.\.venv\Scripts\python.exe ir.py list
.\.venv\Scripts\python.exe ir.py send denon.info
```

`save` downloads the complete frame and rejects a changed boot ID, incomplete pages or an existing name. `commands.local.json` lives beside the script, is ignored by Git and survives node reboots. Back it up privately. Each entry stores a carrier in Hz and signed durations in microseconds. A positive number is a mark, a negative number is a space. The final idle gap is removed. One frame may include repeats. The client accepts short remote presses up to one second, 7,168 durations, 100 ms per duration and a 20–60 kHz carrier. The receiver cannot determine the carrier. 38 kHz is a starting guess.

**The preceding send is an offline preview.** The following command physically transmits the saved frame once. It discovers exactly one IR transmitter by capability, excludes RF entities and never automatically retries.

```powershell
.\.venv\Scripts\python.exe ir.py send denon.info --transmit
```

A submitted transmission does not establish that the target received it. Verify the INFO overlay or another independent observation. The CLI does not feed the live scene engine.

## Preview or replay a capture from RAM

Use the boot number and capture ID from the same history response. These examples use a second node called `studio-ir`. Omit the name option for the closet installation.

```powershell
.\.venv\Scripts\python.exe ir.py --expected-name studio-ir history
.\.venv\Scripts\python.exe ir.py --expected-name studio-ir replay 81 32
```

Unlike the offline named preview, RAM preview reads the node over the LAN. It checks all timing pages, the boot number, ID and carrier, then reports the timing count after removing the idle gap. It sends no IR. Only after checking the preview, use the following command for a **physical replay**.

```powershell
.\.venv\Scripts\python.exe ir.py --expected-name studio-ir replay 81 32 --transmit
```

The client re-reads the frame and requires exactly one IR transmitter. It calls the device's replay action once so the node can reject a reboot or eviction at the last moment. If that fails, take a new reading. The client never retries with a cached waveform. A `submitted` result identifies the capture. Verify the effect separately.

## How to use the closet node

| Device | First commands to learn | Limits |
| --- | --- | --- |
| Denon AVR-X3900H | Info, Back, Quick Select, specific input. Test separate discrete On and Standby codes if available. | Verify the selected input or power via the AVR. A single remote power button may be a toggle. Never label one toggle as separate on and off actions. |
| Panasonic Blu-ray | Info, Top Menu, Pop-up Menu, subtitle, audio and transport where present. Test the actual remote mode. | The model determines available network controls. Menu navigation needs a known starting screen. A toggle or tray command is manual only. |
| Roku | Try Home only on a model with an IR receiver. | Prefer [Roku ECP](https://developer.roku.com/dev/docs/external-control-api). [Simple IR remotes](https://support.roku.com/article/simple-remote-setup) need optical access. Some models require wireless remotes. |
| NVIDIA Shield | Use Bluetooth HID or Android TV control. | The [SHIELD TV Pro remote](https://www.nvidia.com/en-us/shield/shield-tv-pro/) uses Bluetooth and can emit IR for other appliances. Capturing its volume key may teach a Denon or TV command. The AR01V3's RF433 radio cannot emulate Bluetooth. |
| LG | Keep webOS as the default. | Check line of sight at the TV before considering IR. A closet-mounted emitter may never reach the panel. |

### Rules for future automatic fallback

1. Try direct IP when it supports the requested function. A sleeping player may be unreachable. Loss of contact alone never proves standby.
2. Consider **one** verified, idempotent IR command per action and scene generation, such as discrete power on or a named input. Check fresh equipment state before and after. On an ambiguous timeout, refresh first. Never replay relative volume, transport, menu navigation, mute toggles or power toggles automatically.
3. For shutdown, keep both Tapo acknowledgements and the configured lead time ahead of any AVR standby, including IR. Account for [HDMI-CEC power linkage](https://manuals.denon.com/AVRX3900H/NA/EN/GFNFSYkabkahie.php) before turning off the TV. A failed prerequisite blocks automatic power-off.
4. Cancel obsolete requests on scene changes. Do not queue stale commands across reconnects. A received remote key is a reason to refresh the media state. Directly echoing it could create a loop.
5. Direct ESPHome still needs a route from the controller to the AR01V3. It helps when a target's network interface or Home Assistant is down. For an access point outage, retain the physical remote or use an independent control path.

## Firmware and API

The original local Git project had one commit, `7327782c14061ba8ec06378053875870ba09329f`, with no remote. The two files in `esphome/iotorero_history/` are byte-identical to the original package. The client and tests were adapted here. The parent YAML is a sanitized transcription of `iotorero-ir-rf.yaml` from ESPHome Device Builder. It preserves the ESP32 8 MB ESP-IDF configuration, inverted GPIO33 RX, GPIO25 TX, 65.5 ms idle and [IR proxy](https://esphome.io/components/ir_rf_proxy/). RF433 remains commented out and GPIO18 is held low.

| Native action | Inputs | Result |
| --- | --- | --- |
| `ir_history` | `limit` from 1 to 8 | Most recent summaries, oldest first |
| `ir_latest` | None | Latest frame's first page |
| `ir_get` | `capture_id`, `offset` | Up to 96 signed durations per page. Follow `next_offset` to −1. The CLI does this automatically. |
| `ir_since` | `after_id` | Up to eight newer summaries. Continue from the last ID while `more` is true. |
| `ir_replay` | `boot_id`, `capture_id`, `carrier_hz` | Direct calls emit immediately. The Python CLI requires `replay BOOT ID --transmit`. |
| `ir_clear` | `boot_id` | Clears RAM captures immediately, preserving the sequence counter. |

The ring holds up to 128 frames or 7,168 timing values and evicts whole frames. It never writes flash. Keep boot ID and cursor together. Restart `since` at zero after a boot change. Compare `oldest` with the saved cursor to detect missed frames. NEC decoding is best-effort and other protocols can be stored raw. Similar frames are flagged rather than discarded.

The existing configuration retains ESPHome's [default API watchdog](https://esphome.io/components/api/). Without any authenticated API client for 15 minutes the node can reboot and lose unsaved history. Wi-Fi has its own timeout. Direct use with HA offline is possible while the LAN works. If unattended capture with no HA connection becomes important, test a persistent client or review that timeout before changing firmware.

### Reuse the history package

Keep `iotorero_history/history.yaml` and `history.h` together under the folder containing your main ESPHome YAML. Add the following package and merge the `on_raw` handler into your existing receiver. Give your IR transmitter the ID `ir_tx` because the device action references it. Point one `ir_rf_proxy` infrared transmitter at that same ID. Use pins appropriate to your hardware. The full parent YAML in this module is specific to the AR01V3.

```yaml
packages:
  history: !include iotorero_history/history.yaml

# Merge into the receiver block that already specifies the input pin.
remote_receiver:
  on_raw:
    - lambda: if (puck_ir::history) puck_ir::history->push(x, millis());
```

For a standalone check, install the pinned Python requirements in `.venv` as above. Run these commands from the module folder with CMake 3.24+ and a C++17 compiler.

```powershell
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

### Restore or validate

Keep a backup of the live configuration. Use the existing `/config/esphome/` layout with the main YAML beside the `iotorero_history` directory. Preserve the current API key, OTA password and fallback AP credentials. Merge only missing secret names from `secrets.example.yaml` into the installation's own `secrets.yaml`. Never overwrite shared secrets or replace the current credentials with examples.

With ESPHome 2026.11.3 in a separate environment, run these from `esphome/`. Neither command installs firmware.

```powershell
esphome config iotorero-ir-rf.yaml
esphome compile --only-generate iotorero-ir-rf.yaml
```

The root `.\run.ps1 -Test` includes the C++ ring test and the client tests when Python 3.11+ is available. CMake prefers the module's `.venv` when present during configuration. Run `.\.venv\Scripts\python.exe -B -m unittest discover -s tests -v` from this module to include the pinned API library's entity types. These tests use fake frames and fake network calls.
