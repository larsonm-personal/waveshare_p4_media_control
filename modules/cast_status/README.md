# Cast receiver and playback status

The [firmware monitor](monitor.cpp) reads Cast status directly on the P4. See the [live room guide](../../docs/live-room.md). The Python tool below runs independently for diagnostics.

Use this optional desktop reader to see what one known Cast device reports before and after a physical remote action. It reads the device description and receiver status directly on the LAN. It sends no wake, launch, playback, volume or power commands. No Home Assistant account or Android TV pairing is needed.

The module uses [PyChromecast 14.1.1](https://pypi.org/project/PyChromecast/14.1.1/) ([upstream](https://github.com/home-assistant-libs/pychromecast), MIT) with Python 3.11 or newer. The client handles Cast connection setup and messaging. Keep the virtual environment out of shared files.

## Independent ESP-IDF component

Link `cast_status` with `lan` and set the ESP-IDF build property
`NLOHMANN_JSON_INCLUDE` to the directory containing `nlohmann/json.hpp`.
Pass an authorized host to `cast_status::Monitor`. Each `read` returns
an optional public status. Keep one instance per watch and discard it
when the watch ends. No launch, playback command or volume write is
provided. Frames exceeding 64 KiB end the read.

## Setup and offline checks

From this folder, skip the first two commands if the environment already exists.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -B -m unittest discover -s tests -v
```

On Linux and macOS use `.venv/bin/python`. The parent build registers the offline tests when it finds the module's virtual environment. Configure with `-DCAST_STATUS_PYTHON=<path-to-python>` to use a different interpreter.

## One reading

Pass the actual host of a Cast receiver on a trusted network. The tool expects a device description with a UUID and the standard Cast service on port 8009.

```powershell
.\.venv\Scripts\python.exe cast_status.py player.example.test
```

Or import `read` and pass a host, then use the returned `Reading`. A typical response with incomplete information might look like this.

```json
{"manufacturer":"Example","model":"Player","hdmi_standby":false,"active_input":true,"cast_app_id":null,"volume_level":null,"volume_step":null,"volume_control":null,"muted":null}
```

- Treat [HDMI standby](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.CastReceiverContext#getStandbyState) and [active input](https://developers.google.com/cast/docs/reference/web_sender/chrome.cast.Receiver#isActiveInput) as observations. Confirm Android power, the AVR route and the actual TV picture separately.
- The reader takes the raw status from a fresh callback. The pinned client's convenience object can supply a default standby value when the receiver omits the flag. Here absent fields stay `null`. A failed read exits with an error and carries no prior values forward.
- The app ID describes a Cast session only. Native Android apps and actual media playback require independent observations.
- The Cast level and step size are normalized fractions. Receiver dB and audible loudness are separate. The reader never adjusts either device.

## Inspect an existing Cast media session

```powershell
.\.venv\Scripts\python.exe -B cast_status.py player.example.test --media
```

This adds an optional `playback` object with the player state, position and duration in milliseconds, playback rate, stream type, media type and explicit codecs. Titles are omitted by default. `--title` also requests playback and includes a reported title. Session IDs, transport IDs, content IDs and artwork stay out of the returned fields.

The reader asks only the existing Cast media channel for status. It checks the session and transport before and after the request. An unsupported app, a missing or ambiguous reply, a media timeout or a changed session leaves playback unknown. The receiver reading remains useful. Idle clears track data. A live stream has no completion percentage, even if the app reports a window length. A media type such as `video/mp4` alone supplies no codec name.

For several samples, reuse the connection and let the caller choose when to read.

```python
from cast_status import connect, snapshot

with connect("player.example.test") as cast:
    reading = snapshot(cast, media=True)
    if reading.playback:
        print(reading.playback.state, reading.playback.position_ms)
```

The [live room](../../docs/live-room.md#use-the-dial) and standalone Windows viewer share the same reader. The room starts [cast_stream.py](../../desktop/players/cast_stream.py) in this module's Windows virtual environment on request. Each poll reads one sample from the open connection. Only HDMI flags, playback state, timing, the live indicator and explicit codecs can reach Webmin or the P4 through this reader.

The standalone reader works without pairing. The module has no dependency on the UI. The tests use the installed client with synthetic replies. They check the outbound status request, namespace loss, a session switch, missing fields, title opt-in and cleanup. Active media on the installed Shield still needs comparison with the screen.
