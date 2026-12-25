# Waveshare P4 media puck

Run a 466 × 466 LVGL control surface on Windows while the ESP32-P4 board is in transit. The normal launch uses a simulated room. Two read-only modes can observe a Denon receiver directly or selected Home Assistant entities. No mode opens a server.

[Prioritized backlog and review findings](docs/backlog.md) · [Design and device survey](docs/design.md)

<img src="docs/playing.png" width="48%" alt="Simulated Shield playback"> <img src="docs/scenes.png" width="48%" alt="Simulated scene picker">

## Try a source change

Start the simulator and select **Scenes** → **Roku**. The mock Denon takes about 750 ms to change from **Media Player** to **CBL/SAT**. The dial names the requested player and shows the current input. Play and skip stay dim until the new input is confirmed. Early taps and keystrokes are discarded. Volume and mute still work while the receiver is on.

![The dial waiting for the receiver to confirm the Roku input](docs/source-pending.png)

As soon as the receiver confirms the input, the player clock starts. You can pause or skip while the worker finishes audio and plug settings. Try cycling **Plug B** to **lost** during playback. Its warning appears alongside the remaining time, and the other controls stay usable. If the receiver reading expires, the level, player details and time disappear. Tap the center to pick another scene.

## Try scene audio settings

Launch `puck.exe` with the example configuration. Click the center of the dial and choose **Roku**. Watch the Denon input change to **CBL/SAT**. The simulator waits for that change, then applies **Low** compression and **Light** Dynamic Volume. Choose **Shield** to turn both off. Volume and mute carry over. Choosing a different scene cancels any pending adjustments.

![Roku with the simulated receiver reporting its audio settings](docs/scene-audio.png)

## Rehearse a sequence without equipment

Run `.\build\Release\puck_plan.exe` from the repo root, or use these examples in the extracted Windows folder.

```powershell
.\puck_plan.exe
.\puck_plan.exe shield roku phone off
.\puck_plan.exe --plug-b slow shield off
.\puck_plan.exe --plug-b lost shield off
.\puck_plan.exe --config config.local.json off disc off
```

The first scene sets the starting state. The worker finishes that scene before selecting each subsequent one. Choose from `off`, `disc`, `shield`, `roku` and `phone`. With no arguments the sequence is Off → Shield → Off. The tool reads `config.example.json` in the current directory unless you specify a file. It uses the simulator's scene settings and ignores connection details. The trace replaces private route names with `custom input`.

**Read the timeline.** Each timestamp is simulated, in 125 ms steps. A request shows the attempt and limit. State lines show the mock readings used for decisions. With the example settings the worker requests power for the first plug three seconds after the Denon reports on. Shutdown waits for both plugs to report off, waits another three seconds, checks both again and requests standby. The TV follows confirmed receiver standby.

Use `--plug-b` to change the second simulated plug after the starting scene. `slow` delays its response by two seconds. `lost` hides its reading. `stuck` keeps it on. Both `lost` and `stuck` stop a shutdown from Shield with the Denon and TV still on. Exit codes are 0 on success, 1 when a scene times out and 2 for invalid input. No device or service is contacted.

## Test a shutdown offline

Launch `puck.exe` without flags. The lower-left button in the side panel cycles **Plug B** through normal, slow, lost and stuck. All four settings affect the simulated second subwoofer only.

1. Click **Plug B normal** twice until the button reads **Plug B lost**. Click the center of the dial, then **All off**.
2. Plug A reports off. Plug B shows **?**. The center of the dial identifies the missing device and the panel shows the attempt number. By default the worker tries three times, allowing four seconds each. If B stays unavailable, the worker stops with the Denon and TV on.
3. Click the plug button twice to return to **Plug B normal**. Click **Retry scene**. The three-second countdown starts when the last plug reports off. Both must still report off in new reads at the deadline.
4. Choose **Shield** during the countdown to cancel shutdown. To see an automatic retry, start shutdown with **Plug B stuck** and switch to **Plug B normal** after the first command. The next attempt finishes shutdown.

![Missing second plug during shutdown](docs/scene-hold.png)

The [standalone sequencer](modules/sequencer/README.md) compares the chosen scene with current readings on each timer tick. It stops once they match, so the physical remote can take over. The Windows simulation models independent TV power. Real HDMI-CEC behavior, outlet assignments and timing still need verification. Only the simulated room uses this sequencer.

## Try the Denon controls offline

Run `.\build\Release\puck.exe --denon-demo` or `.\run.ps1 -DenonDemo` from the repo. In the unpacked Windows bundle use `.\puck.exe --denon-demo`. This mode needs no configuration, Home Assistant, network or hardware. It starts a simulated main zone at −45 dB with a **demo-only** ceiling of −30 dB. The separate `--denon` mode remains read-only.

![Simulated Denon controls](docs/denon-demo.png)

Click **Input**, **Sound mode**, **Compression** or **Dynamic Vol** to cycle the simulated receiver through its choices. The four rows show the last reported settings. The counter in the heading tracks requests. Switching inputs clears queued volume changes. This simulation lets you explore settings that may be unavailable together on real equipment.

Turn the rim, scroll, use ↑ and ↓ or click the two side sectors. Tap the speaker at the top or press M to mute. The large number stays at the last confirmed level while a request is pending. Normal responses arrive after a simulated 300 ms. Fast turns are grouped into bounded absolute requests.

| Try this | Expected behavior |
| --- | --- |
| Click **Drop reply**, then press ↓ once | One request takes effect. The acknowledgement is lost. After 1.2 seconds the display reads the simulated level again. The request count increases by one. |
| Click **Remote -2 dB** during a turn | The other remote takes over. Pending turns disappear. |
| Click **Go offline**, turn, then **Reconnect** | No old turns are applied when the connection returns. |
| Click **Standby**, turn, then **Power on** | The dial cannot wake the receiver. The previous actual level returns. |
| Turn up rapidly | Each request moves at most 3 dB and the ceiling stops further increases. |

The [UI volume dial](modules/ui_volume/README.md) groups turns, applies the configured step and ceiling, and tracks pending changes. The demo translates its requests into absolute volume and mute commands. The [Denon module](modules/denon/README.md) handles those commands alongside input, power, listening mode, compression, Audyssey settings and readback. Either module builds on its own.

## Observe the Denon directly

Open the Windows build from the repo with `.\build\Release\puck.exe --denon` or build and run with `.\run.ps1 -Denon`. In the extracted Windows bundle, use `.\puck.exe --denon`. No HA credentials are needed. The dial is read-only in this mode.

On a fresh checkout copy `config.example.json` to `config.local.json` in the root or beside the packaged executable. Set `denon.host` to the receiver's local IPv4 address or DNS name and check `denon.model`. Keep the example file alongside the local one. The app only needs the `denon` section of the local file in this mode. It uses direct HTTP on port 8080 and checks the advertised model before polling.

The viewer shows power, input, dB, mute and listening mode before asking for audio and HDMI details. The side panel reports compression, Dynamic Volume, Loudness Management and Dynamic EQ when available. In standby it labels the last settings and hides signal details. Power, playback, volume and scene commands are disabled.

The viewer polls the main zone about every two seconds and refreshes signal details on an active input about every four seconds. Changing the input or listening mode clears the previous signal. If diagnostics fail, the viewer still shows the latest main-zone response. If the main-zone read fails, it clears the display and tries again after five seconds. Each reading expires independently after six seconds.

The [standalone Denon module](modules/denon/README.md) also builds a console reader in `build\modules\denon\Release\denon_read.exe`. Run `denon_read.exe --zone HOST` for the main controls alone, or `denon_read.exe HOST` to include available diagnostics.

## Change one receiver setting

The separate `denon_set.exe` sends a live input, sound mode, compression or Audyssey change to an already-on X3900H and checks its readback. Run it without arguments to see the choices. See [usage and limits](modules/denon/README.md) before sending a request. All puck modes remain isolated from real writes.

## Observe the LG directly

The optional [LG webOS module](modules/lg_webos/README.md) uses a pinned Python client to read model, power, foreground app, external input and sound output over the LAN. Use `pair` with the TV on, then `status` or `watch` while operating the remote. No Home Assistant or always-on service is needed. This desktop tool is separate from `puck.exe`. It has been tested offline. Pairing and input mapping on the installed TV are pending.

## Observe the Shield directly

The [Android TV observer](modules/android_tv/README.md) talks to one Shield over the LAN without Home Assistant. It runs separately from `puck.exe`. With the Shield already on, pair once and follow changes while using the physical remote. In `modules/android_tv`, after the documented Python setup, substitute the Shield's address for the example host.

```powershell
.\.venv\Scripts\python.exe android_tv.py pair shield.example.test
.\.venv\Scripts\python.exe android_tv.py status
.\.venv\Scripts\python.exe android_tv.py watch
```

The observer reports model, manufacturer, power and foreground app. It sends no key or media commands. A foreground app can be idle, paused or playing. The simulator's playback state stays separate. The module has been tested with synthetic reports. Pairing and app behavior on the installed Shield remain open.

### Try one paired wake

After pairing, run `.\.venv\Scripts\python.exe wake.py` from `modules/android_tv` for a read-only preview. The [manual wake test](modules/android_tv/README.md#manual-wake-test) uses `--send` to allow one wake key only when Android reports asleep. It waits for a new power report. The simulator never runs this command. The installed Shield still needs a trial with the screen visible.

### Read Cast status without pairing

The optional [Cast status reader](modules/cast_status/README.md) checks the HDMI standby and active-input flags, Cast session and the player's own volume. After setup in `modules/cast_status`, run `.\.venv\Scripts\python.exe cast_status.py player.example.test` with the actual address. It only reads status. The [Shield room trial](docs/design.md#shield-wake-trial) explains what these fields can establish.

## Closet infrared controller

[AR01V3 firmware, learning instructions and fallback policy](modules/closet_ir/README.md) live in `modules/closet_ir`. This is a separate ESPHome node already installed in the media closet. Its Python client uses the encrypted local API directly. Both `ir.py send` and `ir.py replay` now preview by default. Existing replay scripts need `--transmit` for physical output. The Windows simulator remains isolated from real IR output. Home Assistant still handles the Tapo plugs.

## Try it

If the project has already been built, double-click `build\Release\puck.exe`. In the bundled Windows download, extract the whole folder and open `puck.exe`. Keep `config.example.json` alongside the packaged executable.

| Action | What happens |
| --- | --- |
| Scroll over the window, drag the outer rim, press ↑ or ↓, or click either volume button | Changes simulated Denon volume by 0.5 dB per step. The demo range is −80 to 0 dB. |
| Tap the top segment or press M | Toggles mute. |
| Tap the bottom or press Space | Plays or pauses. |
| Tap left or right, or press ← or → | Changes the mocked track or chapter for the current source. |
| Tap the center or press S | Opens scenes. Select Blu-ray, Shield, Roku or Phone. While active, choosing the current scene returns to playback. |
| Tap **All off** in the scene picker | Turns off both simulated Tapo plugs, waits three seconds and then powers down the receiver and TV. Pick a scene during the delay to cancel shutdown. |
| Click **Screen off** | Blanks the panel. A touch only wakes it. A turn also adjusts volume if a scene is active. **Shake** models an IMU event. |
| Click **+4 hours** | Advances the simulation clock. An active receiver or TV inhibits deep sleep. After the room is off, advance four hours and use **Wake** or W to resume. |

The demo starts during a Shield session. Try **Scenes → All off**, wait for standby, then select **Phone**. Watch the Denon select Bluetooth, the TV stay off and the subwoofers come on after the delay. The titles, formats, input names and durations in this mode are samples. No media is played.

## Build and test

Use Windows x64, Visual Studio 2022 with Desktop development with C++, CMake 3.24 or later and PowerShell. CMake verifies the hashes of LVGL 9.5.0, nlohmann/json 3.12.0 and TinyXML-2 11.0.0 on the first download. Later launches of the executable need no build tools or downloads on this PC.

```powershell
Set-Location C:\local\waveshare_p4_media_control
.\run.ps1 -Test
.\run.ps1
```

The script looks for CMake on PATH, in Visual Studio and in the local vcpkg tool cache. Close the simulator before relinking. With Python 3 available, CTest also runs a loopback-only mock HA server and checks the compiled HTTP client. The optional LG, Android TV and Cast tests run when their respective virtual environments exist at configure time. The render tests write PPM snapshots under the build directory. No ESP-IDF setup is required for the desktop target.

To run only the portable input, timing, scene decision and volume tests, use a separate build folder. This skips all downloaded dependencies.

```powershell
cmake -S . -B build/core-only -DPUCK_CORE_ONLY=ON
cmake --build build/core-only --config Release
ctest --test-dir build/core-only -C Release --output-on-failure
```

For just the two offline console tools and portable tests, the only downloaded dependency is nlohmann/json. Python 3 enables the command-line tests.

```powershell
cmake -S . -B build/plan-only -DPUCK_PLAN_ONLY=ON
cmake --build build/plan-only --config Release
ctest --test-dir build/plan-only -C Release --output-on-failure
.\build\plan-only\Release\puck_plan.exe
```

### Full test setup

For a fresh Windows checkout, start in the repository root with the build tools above and Python 3.12 on PATH. The ordinary `.\run.ps1 -Test` runs the available tests. To require every client, install the four independent environments once and run `-TestAll`.

```powershell
foreach ($module in 'closet_ir', 'lg_webos', 'android_tv', 'cast_status') {
    $dir = "modules\$module"
    python -m venv "$dir\.venv"
    if ($LASTEXITCODE) { throw "Could not create $module environment" }
    & "$dir\.venv\Scripts\python.exe" -m pip install -r "$dir\requirements.txt"
    if ($LASTEXITCODE) { throw "Could not install $module requirements" }
}
.\run.ps1 -TestAll
```

The first installation downloads Python packages and their dependencies from your configured package index. Each module pins its direct client in `requirements.txt`. Transitive packages are resolved at install time.

| Module | Direct client |
| --- | --- |
| Closet IR | `aioesphomeapi==46.35.1` |
| LG webOS | `aiowebostv==2.0.3` |
| Android TV | `androidtvremote2==0.3.3` |
| Cast status | `PyChromecast==14.1.1` |

On a fresh build, CMake fetches the three C++ archives listed above from GitHub. After setup, repeat `.\run.ps1 -TestAll` in the same checkout. It checks the Python interpreters selected by CTest, verifies the client versions and requires the ESPHome infrared model types. This catches a missing or incompatible client before the two transmitter tests can be skipped. The full Windows suite has 15 targets. The tests use mock devices and loopback servers. They require neither `config.local.json` nor pairing data.

For individual IR results, open `modules\closet_ir` and run `.\.venv\Scripts\python.exe -B -m unittest discover -s tests -v`.

## Local configuration

Copy `config.example.json` to `config.local.json` in the repo root or beside the packaged executable. Restart after edits. Local settings are ignored by Git. The display timeouts, subwoofer delays, starting scene (`off`, `disc`, `shield`, `roku` or `phone`) and demo input names are adjustable. Delay values are milliseconds. The LG input shown in demo mode is an example. Changing demo settings never controls equipment.

The optional `scene_worker` settings are `max_attempts` (default 3, including the first try) and `timeout_ms` (default 4000). Set `max_attempts` to 1 for a single try. Each unresolved device or audio setting gets its own allowance. A new scene replaces the current request.

Version 2 defines each scene under `demo.targets`. Set `receiver` and `tv` to `on`, `off` or `leave`. Omit `input` to keep the route and leave playback controls disabled. Set `sound` to request the subwoofers and `playback` to `disc`, `shield`, `roku`, `phone` or `none` to direct the simulated transport controls. The receiver must be on to request an input or sound. All off requires both devices off and no playback. Version 1 files with `demo.inputs` still load. The two read-only modes use only their own connection settings.

A version 2 target with `"receiver": "on"` can include an optional `audio` object. This is the complete target for `demo.targets.roku`.

```json
{
  "receiver": "on", "tv": "on", "input": "CBL/SAT", "sound": true, "playback": "roku",
  "audio": { "mode": "auto", "compression": "low", "dynamic-eq": "on", "dynamic-volume": "light" }
}
```

Use the [Denon settings table](modules/denon/README.md) for the allowed strings. Keep `input` at the top level of each target. The simulator recognizes factory input names and codes such as `MPLAY`, along with custom mock names. Omit any setting you want left alone. Volume and mute stay under manual control.

The worker checks power, routing and the subwoofer switches first. It then checks each requested setting against the reported value, starting with sound mode. It skips unavailable settings and shows the first one on the dial and side panel. To see this, try `"compression": "high"` in the Phone audio object. The simulated Bluetooth source has no compression setting. The example presets only affect the simulator.

### Preview and recover simulator settings

Use `.\build\Release\puck_config.exe` from the repo root. In the extracted Windows folder, use `.\puck_config.exe`. The tool and the dial use the same scene parser. It works in the current directory and never contacts equipment.

Make a private copy named `candidate.local.json` from your current configuration or `config.example.json`. Edit a timing or scene preference in that copy. These commands only check, rehearse and preview it.

```powershell
.\puck_config.exe check candidate.local.json
.\puck_plan.exe --config candidate.local.json off shield off
.\puck_config.exe apply candidate.local.json
```

**Apply uses a complete set of simulator settings.** It replaces display timing, subwoofer delays, worker limits, the starting scene and the five scene targets. Omitting an input or audio preference clears that preference. The destination is always `config.local.json`. Without a local file the comparison starts with `config.example.json`. The tool preserves existing Denon and Home Assistant connection settings and ignores those sections in the candidate.

| Command | Effect |
| --- | --- |
| `.\puck_config.exe apply candidate.local.json --save` | Save the previous valid scenes in `config.previous.local.json`, then replace the local file. Restart the simulator. |
| `.\puck_config.exe restore` | Preview recovery using the current connection settings. |
| `.\puck_config.exe restore --save` | Restore the previous scenes and keep the recovery copy. |
| `.\puck_config.exe export` | Print a version 2 JSON file containing only simulator settings. Custom input names become numbered aliases. |

To upgrade version 1 in place, preview `.\puck_config.exe apply config.local.json` and repeat with `--save`. A connection-only local file can receive scenes without losing its connection details. In that case there are no previous scenes to back up.

A save stages the replacement in the same directory and renames it into place. Use one editor at a time. Recovery can repair invalid scene values in a readable JSON object. If the file has broken JSON syntax, fix that first so the tool can preserve unrelated settings. Keep local files private, including the recovery copy with its original route names. To share a rehearsal, export to a new file and run it through the planner.

```powershell
.\puck_config.exe export | Set-Content -Encoding utf8 -LiteralPath shared-scenes.json
.\puck_plan.exe --config shared-scenes.json shield roku off
```

## Observe Home Assistant

1. In Home Assistant, identify the Denon **main zone** and LG `media_player` entities. Check their attributes under Developer Tools → States. Do not use a HEOS player as the receiver entity.
2. In `config.local.json` replace `home_assistant.origin` with the trusted HTTPS origin of your HA server, including its port if needed. Set `denon` and `lg` to their entity IDs. Optionally set `player` to one media player and `subwoofers` to an array of distinct `switch` entity IDs. With empty optional fields, the observer requests only the Denon and LG.
3. Use a dedicated non-admin HA account and a revocable long-lived token. The client is read-only by design. The token still has the permissions of its owner. Keep it out of files and chat. In PowerShell, from the repo root, run the following with an existing build.

```powershell
$secret = Read-Host 'Home Assistant token' -AsSecureString
try {
    $env:PUCK_HA_TOKEN = [System.Net.NetworkCredential]::new('', $secret).Password
    & .\build\Release\puck.exe --observe
} finally {
    Remove-Item Env:PUCK_HA_TOKEN -ErrorAction SilentlyContinue
    $secret.Dispose()
}
```

For the packaged build use `& .\puck.exe --observe` in that snippet. The build script also accepts `.\run.ps1 -Observe` when `PUCK_HA_TOKEN` is already set. Prefer launching the executable directly so build tools never inherit the token.

The observer uses Windows certificate validation, rejects redirects, and permits plain HTTP only at `127.0.0.1` for local tests. It uses only `GET /api/states/<entity_id>`. Each successful read becomes due again after five seconds. The app requests one entity at a time on a background thread. A slow request can delay the next one. The display checks each reading's age separately and clears it 12 seconds after the request began. A valid state of `unavailable` remains distinct from standby. See the [Home Assistant REST API](https://contributors.home-assistant.io/core/internals/rest-api/) and [token guidance](https://contributors.home-assistant.io/core/internals/auth-api/).

### When a read fails

- A timeout, lost connection, invalid response or temporary server error clears just that reading. The [observer module](modules/ha_observer/README.md) waits two seconds before the second attempt and four before the third. A successful read resets the count.
- After three consecutive failures, click **Retry reads** or press **R** to restart only the stalled reads. Healthy entities continue updating. The aggregate plug count stays unknown if any configured switch is missing or stale.
- A missing or mismatched entity ID stops requests for that entity. A rejected token, redirect or certificate error stops the session. Correct the connection settings and restart the observer for those cases. The retry button cannot override them.

![The media player timed out while the Denon and LG readings are still fresh](docs/observer-retry.png)

The observer reports normalized volume as a percentage, the receiver sound mode if supplied, TV source, optional player state and title, and plug count. It has no write path. The HA observer omits playback progress, input codec and HDMI diagnostics. The separate direct reader can show reported signal data. Real scene execution and hardware drivers are future work. The built-in font has limited coverage. Missing characters display as `?`. Long labels stay on one line and end in three dots.
