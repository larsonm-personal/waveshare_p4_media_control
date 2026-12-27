# Panasonic Blu-ray status

Read playback and the current title clock from one player on the local subnet. This small Python module runs independently of the Windows simulator, the Denon and Home Assistant. It sends only status requests. Use the physical remote to make changes.

## Setup and offline checks

From this folder, use Python 3.11 or newer. If the virtual environment already exists, skip the first two commands.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -B -m unittest discover -s tests -v
```

On macOS or Linux, use `.venv/bin/python`. The tests feed synthetic HTTP replies to the installed [panacotta 0.2 library](https://pypi.org/project/panacotta/0.2/) and check the requests it emits. No device, pairing, credentials or network access is needed for the tests. Set `-DPANASONIC_BLURAY_PYTHON=...` at CMake configure time to use an existing interpreter.

[Upstream panacotta](https://github.com/u1f35c/python-panacotta) is GPL-3.0-or-later. It is an optional Python dependency installed separately. The Windows executable and board code do not link it. [Home Assistant pins the same version](https://github.com/home-assistant/core/blob/dev/homeassistant/components/panasonic_bluray/manifest.json). Its [compatibility notes](https://www.home-assistant.io/integrations/panasonic_bluray/) list limited status support for the DP-UB420, DP-UB820 and DP-UB9000. Verify the installed model before relying on any field.

## Read the player

With the player on, substitute its address for `disc.example.test`. The computer and player should be on the same subnet.

```powershell
.\.venv\Scripts\python.exe -B disc_status.py disc.example.test
.\.venv\Scripts\python.exe -B disc_status.py disc.example.test --watch
```

A single read prints one JSON record. `--watch` waits two seconds between reads and stops on Ctrl+C or after three consecutive failures. One read can involve two requests with a five-second timeout each. Run it off the display thread. A failed single read or exhausted watch exits with code 1.

```json
{"state": "PAUSED", "position_ms": 2644000, "duration_ms": 6600000}
```

| State | Interpretation |
| --- | --- |
| `PLAYING`, `PAUSED` | Use the reported position. Compute a percentage and remaining time only if a usable duration is also present. |
| `STOPPED` | The player reports no active playback. Menus, no disc and standby can be ambiguous on limited players. |
| `STANDBY` | The library received status data indicating standby. This says nothing about receiver or TV power. |
| `UNKNOWN` | The state code was unfamiliar. Discard earlier timing. |
| `UNAVAILABLE` | The request failed or the reply could not be read. Power is unknown. |

Time fields are milliseconds or `null`. Zero is a valid position. A negative position, zero duration or duration shorter than the reported position cannot support a countdown. The [client source](https://github.com/u1f35c/python-panacotta/blob/master/panacotta/__init__.py) maps some connection errors to `off`. The adapter treats those as unavailable. It never infers a disc title, chapter, codec, playback rate or ability to accept keys.

## Reuse

```python
from disc_status import readings


def observe(host):
    import time

    for report in readings(host):
        print(report.state, report.position_ms, report.duration_ms)
        time.sleep(2)
```

The iterator reuses a single client and lets the caller choose the delay. For a single read, pass a `panacotta.PanasonicBD(host)` instance to `snapshot`. In the full project, the optional `desktop/players/disc_view.py` launcher feeds the same reports to the dial through a private pipe. It can also associate playback with one exact Denon input.

## Room check

The [offline key checks](tests/test_remote.py) exercise panacotta 0.2 with in-memory replies. In UB mode it returned elapsed playback time but declined all 15 tested keys before making a request, including arrows, Select, Return, menus, transport and power. Automatic detection also declined the next skip after a rejected detail read selected the limited mode. On the BD path a simulated lost skip reply produced one request and an `off` result. That outcome cannot establish standby or justify another skip.

For DISC-01 and REMOTE-08, leave control unavailable until the installed player and its client both support it. Check Home, Top Menu and Pop-up Menu separately. [Compare candidate IR labels](../../docs/ir-catalog.md#compare-handset-keys) for any gaps.

Record the model and compare the disc menu, playback, pause, chapter changes, stop and standby with the player's own status display. Check whether the elapsed time resets between titles and whether duration is consistently available. Repeat with no disc. If the reports look identical across situations, leave that distinction unresolved. Power, playback commands and learned IR are separate trials.
