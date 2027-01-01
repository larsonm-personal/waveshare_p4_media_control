# Android TV observer, remote and wake test

The [P4 remote](../../rust/clients/players/src/android.rs) pairs with Android TV Remote Service using a TV code. It reads app and power reports and sends short keys. The [firmware](../../rust/app/equipment/src/drivers/players.rs) stores its own client identity. Run the [Shield test](../../tests/standalone/check_shield.mjs) as part of the [live checks](../../docs/live-room.md#start-the-emulator).

The optional cancellation predicate on `Remote::press` runs after
draining any ready status messages, immediately before encoding the key.
An obsolete revision, missing capability or withdrawn request emits no
key. An uncertain send is final for that press.

`Remote::poll` returns `Poll::Receiving` for a partial frame or after
processing 32 messages in one pass. Keep polling. Leave the last display
sample at its original age while waiting. A press during that interval
is refused and never queued, since the rest of the report might change
the foreground app or power state. Wait for `Poll::Ready` and a fresh tap.

## Independent ESP-IDF component

Link `android_tv` with `lan`, esp_timer and mbedTLS. Enable the client
identity and transport options in the LAN component. `Pairing::start`
takes a host, the application's public name and a cancellation callback.
Approve the displayed code with `finish`, then save that connection
privately. `Remote::press` needs the revision of the displayed app.
A disconnect or app change invalidates that revision. A new socket does
not deliver an earlier key.

## Optional Python client

The [standalone observer](android_tv.py) and [command line tool](cli.py) use a separate pairing. Other Python remotes can [import the client](#using-the-client-in-another-program).

Install the pinned [androidtvremote2 0.3.3 package](https://pypi.org/project/androidtvremote2/0.3.3/) (Apache-2.0). The [upstream library](https://github.com/tronikos/androidtvremote2) handles certificates, pairing and the Android TV Remote v2 session. The device needs Android TV Remote Service. This adapter uses Python 3.11 or newer.

## Run offline checks

Start in the parent of `android_tv` (the `modules` directory in this checkout). Skip the first two commands if the environment is already installed.

```powershell
python -m venv android_tv\.venv
.\android_tv\.venv\Scripts\python.exe -m pip install -r android_tv\requirements.txt
.\android_tv\.venv\Scripts\python.exe -B -m unittest discover -s android_tv/tests -v
```

On Linux or macOS use `android_tv/.venv/bin/python`. The tests use a temporary client identity and feed synthetic messages to the installed client in memory. They need no credentials, device or network. The parent CMake project registers the test when it finds this environment. To use another interpreter with the package installed, configure with `-DANDROID_TV_PYTHON=<path-to-python>`.

## First session

For the puck, open [Settings > Pair equipment > Shield](../../docs/live-room.md#connect-the-room). The room saves a protected key in private device storage. Standalone tools use a separate pairing.

For the standalone tool, start in `modules`. With the Shield on and its picture visible, replace `shield.example.test` with its local address. Enter the code shown on the TV into the terminal when prompted. Only `pair` initiates registration.

```powershell
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli pair shield.example.test
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli status
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli watch
```

- `pair` creates a fresh certificate and key. Only a successful pairing replaces the host and credentials under `android_tv/.pairing/`. This ignored directory contains unencrypted credentials. Keep it private. Removing it forgets the local identity. Revoke the device's approval separately if needed.
- `status` prints one JSON record. A connection has ten seconds to start. If the device is on, the observer allows up to one extra second for a separate app report.
- `watch` prints only changes from the same connection. Stop with Ctrl+C. A lost link ends the command with an error. Discard the previous reading and rerun when reachable.
- Try Home, two apps, standby and wake with the physical remote. Check that app IDs change and that an old app disappears on standby. Missing fields are `null`. Some devices drop the network session during sleep, leaving power unknown.

App reports require the client's keyboard feature (IME). If the on-screen keyboard disappears, close the observer. The [Android TV Remote notes](https://www.home-assistant.io/integrations/androidtv_remote/) describe this compatibility issue and the lack of playback status. The foreground app alone cannot tell us whether media is playing, which input the receiver selected or which buttons an app will accept.

## Try the remote on the dial

**Offline.** Run `puck.exe --shield-demo` in the extracted Windows folder or `.\build\Release\puck.exe --shield-demo` in the checkout. Choose a tile with the arrows and OK. Pause the sample, skip a clip and return with Back. Choose **Select Blu-ray** on the side panel or use **Drop AVR**. Try Play/Pause, restore the original input or link, and check that no tap was replayed. Shield standby and loss of the Shield connection can also be tested separately. This mode needs no device, Python environment or settings file.

**Paired preview.** Install this module and pair once as above. From the root of the Windows project or bundle, run the following command.

```powershell
.\modules\android_tv\.venv\Scripts\python.exe -B .\desktop\players\shield_remote.py --paired
```

The dial reads the saved device's power and foreground package over the LAN. Taps stay local in preview. Check the on-screen keyboard as you would for the observer. Use the touch targets or the arrow keys, Enter, Escape, Home and Space.

**Optional Denon input check.** The command above needs only the saved Android TV pairing. To use the receiver as an additional check, configure its connection in the Windows project's `config.local.json`. Read the exact main-zone label with `puck.exe --denon`, close that viewer and substitute the label for the example below.

```powershell
.\modules\android_tv\.venv\Scripts\python.exe -B .\desktop\players\shield_remote.py --paired --denon-input "Media Player"
```

Compare **Denon input** with **Shield input**. The dial disables keys on a mismatch, standby or an unknown input. When they match, a tap requests one new main-zone read. A matching reply must come from a read started after the tap and arrive within one second. A failed check discards the tap. Switching back or restoring a connection never replays it. This adds one LAN round trip per tap. The receiver can still change after its reply. The Windows application owns this check. The standalone Python client has no receiver dependency.

**Live keys.** Append `--send` only with the intended device visible and the audio level low. OK and media keys can start playback. Without `--denon-input`, the saved device receives keys regardless of the receiver input. With the option, changing to another source disables keys without redirecting them. The remote never changes volume, mute or power. Use the separate wake command for power.

Each accepted tap submits one short key. A held button does not repeat. The dial waits for the client before accepting another tap. A changed app or power report cancels a pending tap before submission. Standby, unknown power, a lost link or three seconds without a client update disable input. Navigation requires power on. Media keys also require an app ID. **Key submitted** means the client sent the request. Check the screen for the actual result. No automatic retries.

## Using the client in another program

Put the `android_tv` package beside your application and install its pinned requirement. The [offline remote](tests/test_remote.py) also works without `cli.py`, a puck profile or any desktop code.

```python
from android_tv import begin_pairing, press, readings, session


async def enroll(host, ask_for_code):
    attempt = await begin_pairing(host, name="Example Remote")
    try:
        code = await ask_for_code()
        if code:
            return await attempt.finish(code)
    finally:
        attempt.cancel()


async def show_changes(host, credentials):
    async for report in readings(host, credentials, watch=True):
        print(report.model, report.is_on, report.app_id)


async def preview_right(host, credentials):
    async with session(host, credentials) as state:
        shown = state.revision
        print(state.reading())
        return press(state, shown, "right")
```

Keep the pairing attempt with the requester, host and network that opened it. Set a deadline for the prompt. Call `cancel()` if it closes. Each attempt accepts at most one six-digit hexadecimal code. On success, `finish` returns `Credentials(certificate, key)` as PEM strings. Save them privately only after rechecking approval. Pass the same host and credentials to the observer, remote or `wake(host, credentials)`. The client removes temporary files after pairing and as soon as a remote connects.

Keep the session open while the controls are visible. Save `state.revision` with the displayed reading. Pass that saved value back to `press` when the user taps. An app or power change invalidates the old tap even if the same app returns. A reconnect also starts a new revision. `state.changed` signals when to refresh the reading.

`press` and `wake` default to preview. Use `send=True` only for an explicit action.

- When the player reports that it is awake, the adapter offers `up`, `down`, `left`, `right`, `select`, `back`, `home` and `settings`.
- A reported foreground app also enables `app_menu`, `captions_toggle`, `toggle`, `play`, `pause`, `previous`, `next`, `forward` and `rewind`. The [Android captions key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_CAPTIONS) requests one toggle. The adapter has no subtitle state or explicit On and Off commands.

Import `remote_keys` from `android_tv` and use `remote_keys.available_keys(reading.app_id)` for the displayed app while `reading.is_on` is true. The caller keeps the displayed revision until `press` checks it against the live connection. The offline tests decode the keys with the installed library. App support on the physical Shield remains unverified.

## Manual wake test

Pair first while the picture is visible. From `modules`, the two commands below connect to the saved device. Only the second can send a key. A wake could also power up the TV or receiver through HDMI-CEC. Use the second command with the screen visible and the room ready for that possibility.

```powershell
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli wake
.\android_tv\.venv\Scripts\python.exe -B -m android_tv.cli wake --send
```

| What Android TV reports | Result |
| --- | --- |
| Already on | The tool exits without sending a key, even with `--send`. |
| Asleep, preview | The tool describes the proposed action and sends no key. |
| Asleep, with `--send` | The tool sends one short [WAKEUP key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_WAKEUP) and waits up to eight seconds for a new on report. |
| No initial reading | No key is sent. Check pairing and network access. |
| No confirmation or a disconnect after sending | The outcome is unknown. Check the screen and run `python -m android_tv.cli status` before another attempt. |

Preview and confirmed outcomes exit with code 0. Failures and unconfirmed outcomes exit with code 1. The command never repeats the key or falls back to a power toggle, Cast launch or Wake-on-LAN. The wake session disables keyboard integration and uses only Android power reports. It does not check the receiver route or run a room scene.

For the physical trial, note the foreground package before sleep. Compare the display and receiver input with `python -m android_tv.cli status` after wake. Run the explicit command once more while awake and verify the original app stays in front. The tests exercise the real client's outbound key encoding and simulated power reports. The physical Shield still needs this check.
