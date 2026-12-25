# LG webOS TV observer

Use this optional desktop tool to identify the TV and its actual input while changing sources with the physical remote. It talks directly to one named TV on the LAN. Home Assistant and the puck executable can both be closed. It sends no wake, power, remote key, input or audio commands.

The only direct dependency is [aiowebostv 2.0.3](https://pypi.org/project/aiowebostv/2.0.3/) (Apache-2.0, Python 3.12+). The [upstream client](https://github.com/home-assistant-libs/aiowebostv) handles the connection, registration, subscriptions and input table. This folder contains the adapter and tests. Install the package from the pinned requirement. Keep the virtual environment out of Git and shared archives.

## Offline setup

Start in this folder. If the local environment is already present, run only the last command.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -B -m unittest test_lg_tv -v
```

Use a Python 3.12 or newer executable on the first line. If you use uv instead, run `uv venv --python 3.12 .venv` and `uv pip install --python .venv\Scripts\python.exe -r requirements.txt`. On Linux or macOS use `.venv/bin/python`. The tests use the installed library's state handlers with synthetic reports and mocked connections. They never open a TV session or use your pairing file.

The parent CMake project adds the `lg_webos` test when it finds this folder's virtual environment at configure time. Use `-DLG_WEBOS_PYTHON=<path-to-python>` for another interpreter with the dependency installed. There is no Python dependency in the C++ app or the firmware.

## First visit to the TV

With the TV already on, substitute its actual host for `tv.example.test`. Accept the pairing prompt on the TV only for a request you initiated.

```powershell
.\.venv\Scripts\python.exe lg_tv.py pair tv.example.test
.\.venv\Scripts\python.exe lg_tv.py status
.\.venv\Scripts\python.exe lg_tv.py watch
```

- `pair` starts one pairing attempt and allows up to 150 seconds. After approval it saves the host and client key in `tv.local.json` beside the script, replacing any previous pairing on success. This file is unencrypted and ignored by Git. Keep it private. Delete it to forget the local pairing. Revoke access separately on the TV if needed.
- `status` reads once. `watch` prints a fresh JSON line when the selected fields change. Use Ctrl+C to stop. Both require a saved key and allow 12 seconds to connect. The library subscribes to state updates. The watch loop samples local state four times a second without polling the TV. A disconnect ends the command with an error. The last line is then historical.
- Compare the reported input ID and label on the AVR route with those on a built-in app. A TV app can have no external input. A receiver may switch between several sources behind a single TV input. Check the Denon separately to identify that source.

## Using the reading in another program

```python
from lg_tv import session, snapshot

async def read_once(host: str, saved_key: str):
    async with session(host, saved_key) as tv:
        return snapshot(tv)
```

A reading contains the reported model, raw webOS power state, app ID and title, input ID and label, and sound output. Missing fields are `None` in Python and `null` in JSON. The input comes from matching the foreground app to the TV's external input table. A disconnect leaves power unknown. No HDMI resolution, HDR, CEC behavior or wake capability is inferred. The actual TV and the board have yet to be tested.
