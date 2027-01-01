# HEOS playback observer

The [firmware observer](../../rust/clients/players/src/heos.rs) reads HEOS status directly on the P4. See the [live room guide](../../docs/live-room.md). The Python tool below runs independently for diagnostics.

Read one player through a known HEOS host on the LAN. The observer reports the player's state and available timing. It needs no Home Assistant connection, HEOS login, network search or background service. It never requests playback, changes an input or adjusts the receiver.

If HEOS stops responding during a Webmin comparison, Denon recording
continues. The puck marks a gap, reconnects and looks up the player by
receiver address within the same recording window. A paused player can
stay idle. A playing position expires without fresh progress. Lease loss,
logout and route changes end the comparison. See [recovery and stop
conditions](../../docs/network-recovery.md#heos-startup-stale-progress-and-a-changed-player).

## Independent ESP-IDF component

The HEOS protocol is part of [player-clients](../../rust/clients/players/).
The [standalone kiosk](../../docs/module-reuse.md#esp-idf-clients-outside-the-checkout)
shows the compiler, required transport adapters and example consumer.
The puck does not call the optional Python tools below.

## Setup and offline checks

Use Python 3.11 or newer. Run these commands from this module's folder.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -B -m unittest discover -s tests -v
```

On Linux or macOS, use `.venv/bin/python`. [pyheos 1.0.6](https://pypi.org/project/pyheos/1.0.6/) is an optional [Apache-2.0 dependency](https://github.com/andrewsayre/pyheos). The tests run the installed client against synthetic streams in memory. In the full project, CMake also accepts `-DHEOS_PYTHON=path-to-python` for this test. The Windows executable and firmware have no dependency on Python.

## Select a player

Replace `receiver.example.test` with one known HEOS host. A single host may list several players. The library connects to that host and reads the players it reports. It checks account status and subscribes to change events on the connection. It also reads the initial state, media, volume, mute and play mode of available players. The observer only publishes playback information for the selected player.

```powershell
.\.venv\Scripts\python.exe -B heos_status.py receiver.example.test --list
.\.venv\Scripts\python.exe -B heos_status.py receiver.example.test --player-id 42
.\.venv\Scripts\python.exe -B heos_status.py receiver.example.test --player-id 42 --watch --title
```

- `--list` prints player IDs, names and models. Names may identify rooms. Use the chosen ID in place of `42`. An ID can be negative. Omit `--player-id` if exactly one player is available.
- With a numeric host address, `--host-player` selects the one available player reporting that address. A missing match or multiple matches stop selection. Use `--list` and an explicit `--player-id` for a manual check. A selection error exits with code 2.
- A single read returns the current state. Use `--watch` to see changes and progress events. A playing track can initially have no clock. Stop with Ctrl+C.
- `--title` includes a song or station name and artist when reported. Without it these output fields stay null. Account details, player names, images, serials and media URLs stay out of the playback output.

## Interpret the readings

A sample after a progress event looks like this.

```json
{"model":"Sample AVR","state":"PLAYING","media_type":"song","source_id":1024,"position_ms":94000,"duration_ms":235000,"title":null,"artist":null,"media_revision":0}
```

During a watch, `media_revision` counts HEOS media change notifications since connection. It starts at zero. A pause, resume or progress report alone leaves the count unchanged. Two consecutive tracks with identical public fields can still advance it.

Use milliseconds for position and duration. A valid position without a usable duration supports elapsed time only. While playing, a progress sample older than six seconds is discarded at the next read. Paused positions hold. New media clears the old clock. `STOPPED` and `UNKNOWN` clear the track fields. Neither indicates receiver power.

The initial connection and player list have a ten-second budget. Each client request has a three-second timeout. After two quiet seconds the observer asks for play state. Loss of the player or connection ends the session. Restart explicitly after checking the host and player ID. The client does not switch to another host or retry indefinitely.

## Reuse

```python
import asyncio
from heos_status import connected, observe, select


async def follow(host, player_id=None):
    async with connected(host) as client:
        player = select(client, player_id)
        async for report in observe(client, player):
            print(report.state, report.position_ms, report.duration_ms)


asyncio.run(follow("receiver.example.test", 42))
```

Use `snapshot(player)` for one reading. A missing or ambiguous selection raises `PlayerSelectionError`. Connection errors can raise `HeosError` or `TimeoutError`.

## Check phone audio in the room

For a side-by-side comparison, use [Compare HEOS playback](../../docs/live-room.md#check-denon-audio-settings) in Webmin. The [P4 recorder](../../rust/app/product/src/board/capture.rs) starts its [HEOS worker](../../rust/app/equipment/src/drivers/heos.rs) on the first active Denon sample. The [Rust client](../../rust/clients/players/src/heos.rs) looks for one player advertising the receiver's address. The one-minute comparison runs on the puck and sends no playback keys. The [firmware trial](../../tests/standalone/check_heos.mjs) checks interruptions, player selection and stale progress with a local peer.

For an independent comparison from a computer, run the Python reader with `--watch --host-player` and the numeric address. Its event log is separate from the puck's recording.

The [HEOS-01 event test](tests/test_heos_status.py) reproduced a stale title with the pinned client. After Pause and Play, the clock cleared but the previous source ID and title remained until the media change event. An updated source without track details then cleared the title and artist. A subsequent position of zero with no duration supported elapsed time only.

During the Bluetooth trial, compare the Denon input change with the first fresh media report and the phone screen. A Play event alone cannot confirm that HEOS follows the phone. Keep the phone clock disabled until the physical comparison succeeds.

Compare a known HEOS session with the receiver's Bluetooth input while the phone remains the audio source. Start the observer first. Check what happens to state, source ID, title and position when you use the phone to pause, resume or change tracks. Repeat with the phone locked. If a previous HEOS title lingers, keep that reading out of the phone view. A HEOS source ID alone cannot identify a Denon input, establish which app is playing or prove that a control will work.

In the full Windows project, run `python -B desktop\players\heos_view.py --demo` to see synthetic readings. For live observation use the module's Python interpreter with `desktop\players\heos_view.py --host HOST` from the project root. The viewer accepts the same player ID and title options. Add `--denon-input "INPUT"` to show readings alongside an exact main-zone input using the project's existing Denon connection. This mode only correlates the two readers. Neither reader selects the input.
