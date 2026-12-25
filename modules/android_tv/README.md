# Android TV observer and manual wake test

Find out which app is in front on an NVIDIA Shield or another Android TV device. Use the physical remote to switch apps while the observer runs. This desktop tool connects directly to one device. The puck, Home Assistant and ADB can all be closed. The observer only reads state. The separate `wake.py` tool can request one wake action after explicit opt-in. Neither script sends media, app launch, volume or text commands.

Install the pinned [androidtvremote2 0.3.3 package](https://pypi.org/project/androidtvremote2/0.3.3/) (Apache-2.0). The [upstream library](https://github.com/tronikos/androidtvremote2) handles certificates, pairing and the Android TV Remote v2 session. The device needs Android TV Remote Service. This adapter uses Python 3.11 or newer.

## Run offline checks

In this folder, run the following commands. Skip the first two if the environment is already installed.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -B -m unittest test_android_tv -v
```

On Linux or macOS use `.venv/bin/python`. The tests use a temporary client identity and feed synthetic messages to the installed client in memory. They need no credentials, device or network. The parent CMake project registers the test when it finds this environment. To use another interpreter with the package installed, configure with `-DANDROID_TV_PYTHON=<path-to-python>`.

## First session

With the Shield on and its picture visible, replace `shield.example.test` with its local address. Enter the code shown on the TV into the terminal when prompted. Only `pair` initiates registration.

```powershell
.\.venv\Scripts\python.exe android_tv.py pair shield.example.test
.\.venv\Scripts\python.exe android_tv.py status
.\.venv\Scripts\python.exe android_tv.py watch
```

- `pair` creates or reuses the client certificate and private key under `.pairing/` beside the script. It saves the host only after acceptance. This ignored directory contains unencrypted credentials. Keep it private. Removing it forgets the local identity. Revoke the device's approval separately if needed.
- `status` prints one JSON record. A connection has ten seconds to start. If the device is on, the observer allows up to one extra second for a separate app report.
- `watch` prints only changes from the same connection. Stop with Ctrl+C. A lost link ends the command with an error. Discard the previous reading and rerun when reachable.
- Try Home, two apps, standby and wake with the physical remote. Check that app IDs change and that an old app disappears on standby. Missing fields are `null`. Some devices drop the network session during sleep, leaving power unknown.

App reports require the client's keyboard feature (IME). If the on-screen keyboard disappears, close the observer. The [Android TV Remote notes](https://www.home-assistant.io/integrations/androidtv_remote/) describe this compatibility issue and the lack of playback status. The foreground app alone cannot tell us whether media is playing, which input the receiver selected or which buttons an app will accept.

## Manual wake test

Pair first while the picture is visible. The two commands below connect to the saved device. Only the second can send a key. A wake could also power up the TV or receiver through HDMI-CEC. Use the second command with the screen visible and the room ready for that possibility.

```powershell
.\.venv\Scripts\python.exe wake.py
.\.venv\Scripts\python.exe wake.py --send
```

| What Android TV reports | Result |
| --- | --- |
| Already on | The tool exits without sending a key, even with `--send`. |
| Asleep, preview | The tool describes the proposed action and sends no key. |
| Asleep, with `--send` | The tool sends one short [WAKEUP key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_WAKEUP) and waits up to eight seconds for a new on report. |
| No initial reading | No key is sent. Check pairing and network access. |
| No confirmation or a disconnect after sending | The outcome is unknown. Check the screen and run `android_tv.py status` before another attempt. |

Preview and confirmed outcomes exit with code 0. Failures and unconfirmed outcomes exit with code 1. The command never repeats the key or falls back to a power toggle, Cast launch or Wake-on-LAN. The wake session disables keyboard integration and uses only Android power reports. It does not check the receiver route or run a room scene.

For the physical trial, note the foreground package before sleep. Compare the display and receiver input with `android_tv.py status` after wake. Run the explicit command once more while awake and verify the original app stays in front. The tests exercise the real client's outbound key encoding and simulated power reports. The physical Shield still needs this check.

## Reuse the observer

```python
from pathlib import Path
from android_tv import readings

async def show_changes(private_folder: Path):
    async for state in readings(private_folder, watch=True):
        print(state.model, state.is_on, state.app_id)
```

Use the folder created by `pair`. Each reading contains only manufacturer, model, reported power and the foreground package ID. The observer has been verified offline. The physical Shield and its apps still need a room trial.
