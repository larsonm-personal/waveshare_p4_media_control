# Cast receiver status

Use this optional desktop reader to see what one known Cast device reports before and after a physical remote action. It reads the device description and receiver status directly on the LAN. It sends no wake, launch, playback, volume or power commands. No Home Assistant account or Android TV pairing is needed.

The module uses [PyChromecast 14.1.1](https://pypi.org/project/PyChromecast/14.1.1/) ([upstream](https://github.com/home-assistant-libs/pychromecast), MIT) with Python 3.11 or newer. The client handles Cast connection setup and messaging. Keep the virtual environment out of shared files.

## Setup and offline checks

From this folder, skip the first two commands if the environment already exists.

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -B -m unittest test_cast_status -v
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

The tests feed synthetic responses through the installed client's response handler. They cover a change of HDMI state, missing fields and cleanup after a failed read. They never contact real equipment.
