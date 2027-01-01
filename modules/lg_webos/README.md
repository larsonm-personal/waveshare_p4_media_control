# LG webOS client

The [Rust client](../../rust/clients/players/src/webos.rs) runs on the board and in ESP-EMU. It uses the [firmware WebSocket transport](../../rust/clients/players/src/lib.rs) for the control and input connections. The [TV task](../../rust/app/equipment/src/drivers/players.rs) reconnects for observation and never repeats a key on reconnect. The [firmware tests](../../tests/standalone/check_room.mjs) exercise a separate local webOS peer.

## Independent ESP-IDF component

The LG webOS protocol is part of [player-clients](../../rust/clients/players/).
The [standalone kiosk](../../docs/module-reuse.md#esp-idf-clients-outside-the-checkout)
shows the compiler, required transport adapters and example consumer.
The puck does not call the optional Python tools below.

When `Client::receiving()` is true, poll again before publishing the next
sample. A source report may span multiple frames with heartbeat replies
between them. A press during that interval is discarded. Selecting an
input also requires the requested port to remain in the latest table
after checking the control socket.

## Optional Python tool

Use one subscribed webOS connection to follow the current input, send navigation keys and check picture settings. A [TV-only remote](#using-the-client-in-another-program) can use the same package as the room. The caller chooses the TV and owns its credentials. The separate [command line tool](cli.py) pairs and observes a TV without sending remote keys.

The [pinned dependencies](requirements.txt) are [aiowebostv 2.0.3](https://pypi.org/project/aiowebostv/2.0.3/) (Apache-2.0, Python 3.12+) and its WebSocket transport, aiohttp. The [upstream client](https://github.com/home-assistant-libs/aiowebostv) handles the connection, registration, subscriptions and input table. This folder contains the adapter and tests. Install both from this folder. Keep the virtual environment out of Git and shared archives.

## Offline setup

Run the following commands from the parent of `lg_webos` (the `modules` directory in this checkout). Use Python 3.12 or newer. If the environment is already present, run only the last command.

```powershell
python -m venv lg_webos\.venv
.\lg_webos\.venv\Scripts\python.exe -m pip install -r lg_webos\requirements.txt
.\lg_webos\.venv\Scripts\python.exe -B -m unittest discover -s lg_webos/tests -v
```

On Linux or macOS use `lg_webos/.venv/bin/python`. The tests use synthetic reports, mocked connections and a loopback WebSocket for the pairing prompt. They never open a TV session or use your pairing file.

The parent CMake project adds the `lg_webos` test when it finds this folder's virtual environment at configure time. Use `-DLG_WEBOS_PYTHON=<path-to-python>` for another interpreter with the dependency installed. There is no Python dependency in the desktop app or firmware.

## First visit to the TV

For the puck, open [Settings > Pair equipment > LG TV](../../docs/live-room.md#connect-the-room). The room adapter saves the protected key after approval. The following commands use a separate local file.

The client introduces itself as **Media Puck** in the webOS hello message, using the same app name and device model fields as [Connect SDK](https://github.com/ConnectSDK/Connect-SDK-Android-Core/blob/master/src/com/connectsdk/service/webos/WebOSTVServiceSocketClient.java#L444-L461). The TV chooses the wording of the approval prompt and may omit the name. The [pairing test](tests/test_remote.py) checks the outgoing name and confirms that the library's registration request stays intact.

For the standalone tool, start in `modules` with the TV already on. Substitute its actual host for `tv.example.test`. Accept the pairing prompt on the TV only for a request you initiated.

```powershell
.\lg_webos\.venv\Scripts\python.exe -B -m lg_webos.cli pair tv.example.test
.\lg_webos\.venv\Scripts\python.exe -B -m lg_webos.cli status
.\lg_webos\.venv\Scripts\python.exe -B -m lg_webos.cli watch
```

- `pair` starts one pairing attempt and allows up to 150 seconds. After approval it saves the host and client key in `tv.local.json` beside the script, replacing any previous pairing on success. This file is unencrypted and ignored by Git. Keep it private. Delete it to forget the local pairing. Revoke access separately on the TV if needed.
- `status` reads once. `watch` prints a fresh JSON line when the selected fields change. Use Ctrl+C to stop. Both require a saved key and allow 12 seconds to connect. The library subscribes to state updates. The watch loop samples local state four times a second without polling the TV. A disconnect ends the command with an error. The last line is then historical.
- Compare the reported input ID and label on the AVR route with those on a built-in app. A TV app can have no external input. A receiver may switch between several sources behind a single TV input. Compare the Denon input to identify that source.

## Picture observations

The [live room check](../../docs/live-room.md#compare-the-tv-and-receiver) calls `tv.picture(group)` on the existing connection. The [firmware session](../../rust/clients/players/src/webos.rs) checks that the TV is active and the same source is selected before and after the requests. It makes a separate `settings/getSystemSettings` request per candidate, including `pictureMode`, with a four-second timeout and no retries. One rejected key cannot hide the other results. No write, alert, internal service call or extra dependency is required.

The query shape follows [LGWebOSRemote](https://github.com/klattimer/LGWebOSRemote/blob/master/LGTV/remote.py). Candidate keys come from [LGTVCompanion](https://github.com/JPersson77/LGTVCompanion/blob/master/Common/lg_api_commands.h) and [aiopylgtv](https://github.com/bendavid/aiopylgtv/blob/master/aiopylgtv/webos_client.py). The physical TV decides what a paired client may read. A missing key alone does not establish that a feature is absent.

- **TruMotion** compares mode, judder and blur. Change one at a time.
- **Upscaling** checks Super Resolution and AI picture separately. Neither field establishes what the player sent or which device scaled it.
- **Brightness** separates backlight, brightness, peak brightness, energy saving and AI brightness. Compare each with the actual menu labels before choosing a control.

[Client tests](tests/test_picture.py) use synthetic replies with the installed request encoder and parser. Downloaded observations omit connection keys, host addresses, serial numbers, input labels and raw responses. User-entered notes are included. `write_tested` stays false until a separate controlled trial can demonstrate a write and an independent readback.

## Compare the TV with the Denon

In the full Windows project, run `puck.exe --tv-demo` from the extracted bundle or `.\build\Release\puck.exe --tv-demo` in the checkout. Watch the receiver change from MPLAY to BD while the TV stays on HDMI3. The app and port names are examples. The demo uses no devices, pairing file or network.

For the real room, pair once as above and set `denon.host` and `denon.model` in the private `config.local.json` beside `config.example.json`. From the project root run the following command.

```powershell
.\modules\lg_webos\.venv\Scripts\python.exe -B .\desktop\players\tv_view.py --paired
```

1. Choose the HDMI port carrying the receiver. Compare **LG input** and the input label with the TV menu.
2. Select two players on the receiver. Write down **AVR input** for each and check whether **LG input** changes. The audio signal and HDMI in/out readings come from the Denon.
3. Switch to a built-in TV app. Check **App ID**, **Sound out** and the receiver input. A missing port displays `--`. The app name alone cannot identify a port or confirm a video format.
4. If the TV disconnects, check for an explicit standby reading before drawing a conclusion about power. The dial clears the TV fields on disconnection or after four seconds without a local report. The Denon continues polling.

The desktop launcher sends each reading to the dial over a private pipe once per second, including unchanged readings. This samples the library's subscribed state. It does not make a fresh request to the TV each second. The four-second limit detects a stalled feed. Detecting a lost network connection depends on the client. The host, client key and serial number stay out of the feed.

The launcher allows three connection attempts per window, each with a 12-second connection timeout and a two-second pause before a retry. A rejected pairing ends the TV reader. Close the dial to stop both readers and reopen it for a fresh attempt. Pairing stays in the standalone tool. No Home Assistant connection is needed.

## Using the client in another program

Put `lg_webos` under a directory on your Python import path and install its [requirements](requirements.txt). The package needs only [__init__.py](__init__.py), [lg_tv.py](lg_tv.py) and [picture.py](picture.py). Leave the CLI, pairing file and puck code out of a standalone remote.

```python
import lg_webos


async def run_remote(host, saved_key, key_events):
    async with lg_webos.session(host, saved_key) as tv:
        async for key in key_events:
            if not tv.connected:
                break
            reading = tv.snapshot()
            print(reading.input_label or reading.app_title)
            if reading.on:
                await tv.press(key)
```

Pass an async stream of button names as `key_events`. Keep the context open for the lifetime of the remote. A blank key fails before connecting. `tv.connected` reports whether the session is still live.

- `candidate = await lg_webos.pair(host)` starts an explicit pairing attempt. Review `candidate.reading` and store `candidate.client_key` only if the caller still approves. The package never writes a key. Cancelling the task closes the attempt.
- `tv.snapshot()` reads the local model, raw power state, `on`, app ID and title, input ID and label, and sound output. Unknown fields are `None`. Standby clears retained app and input details. After a disconnect treat cached values as historical and power as unknown.
- `tv.inputs` maps reported external input IDs to display labels. Use the ID for selection. Duplicate labels are allowed. A disconnected or sleeping TV returns an empty map.
- `await tv.select_input(port)` returns `unavailable` for a missing port or `unchanged` if already selected. Otherwise it sends one request and waits up to three seconds for the subscribed input to match. Treat `confirmed` as a matching reading and `uncertain` as a reason to check the TV before trying again.
- `await tv.press(key)` accepts navigation, channel, color and digit keys, plus `guide`, `settings`, `home_hub`, `more`, `info`, `exit`, `netflix` and `prime`. Playback keys are `play`, `pause`, `stop`, `rewind` and `forward`. The `tv_cc` key sends CC once. It cannot set or report a desired subtitle state.
- For one wheel step, `wheel_up` calls the installed client's `scroll(0, -1)` and `wheel_down` calls `scroll(0, 1)`. These signs follow screen coordinates. Check direction and sensitivity on the TV. `select` sends Enter, while `up` and `down` send the arrow buttons.
- `tv.available_keys` lists the mappings while connected and on. A true result from `press` means one submission, with no guarantee the TV acted. Unknown keys, standby and an already closed connection return false. A transport failure can raise an exception. The client never replays a key.
- `await tv.picture(group)` accepts `motion`, `upscaling` or `brightness`. It returns the source and per-setting values or issues. Discard the reading on `lg_webos.PictureError`, including when the source changed. Picture controls are read-only.

The [standalone tests](tests/test_remote.py) demonstrate these operations without a TV. Physical operation still needs a trial on the installed model.
