# Waveshare media puck — design and integration survey

**Keep core media controls local to the puck.** The Windows app runs the LVGL panel, click map, simulated encoder and a small model of the theater. It can also run a [direct Denon reader](../modules/denon/README.md) or observe selected Home Assistant entities. The [closet IR module](../modules/closet_ir/README.md) adds a separate, direct ESPHome client for the installed Athom AR01V3. Home Assistant owns both Tapo subwoofer plugs and optional lighting. The viewer reads the receiver directly. A separate Denon console tool can send an explicit input or audio setting and check its readback. The optional [LG observer](../modules/lg_webos/README.md) reads the TV directly from a desktop. Live TV and player control remain future work. A fault in one adapter should leave independent controls available.

The simulator has no live device commands, pairing, discovery or web server. Run the IR client separately for real capture and transmission. The Waveshare firmware and automatic fallback are future work. Only the demo uses invented equipment data. For a quick try, open `build\Release\puck.exe` in the repo or `puck.exe` in the extracted Windows bundle.

## What to build first

The [backlog](backlog.md) tracks priorities, dependencies, review findings and acceptance tests. The playback clock and duplicate switch checks are in place. The simulator exercises scene changes with delayed and missing feedback. Next verify a direct receiver read during use, then a bounded volume step. The board bring-up and IR learning trials can proceed independently.

Keep the portable parts small enough to use outside this project. Prefer a maintained client pinned through its normal dependency manager. Keep third-party source outside the repository. Device adapters translate calls and return data in explicit units. The application owns the room map, settings and decisions. The display receives view data. The host supplies time, I/O and storage. The [module boundaries](backlog.md#module-boundaries) include a standalone reuse check.

## Simulator and physical board

[Waveshare’s board reference](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) identifies a round 1.75-inch 466 × 466 CO5300 AMOLED over MIPI-DSI, CST9217 capacitive touch, 32 MB PSRAM, 32 MB flash, QMI8658 IMU, AXP2101 power management and a vibration motor. The radio is a separate ESP32-D0WD-V3 with 2.4 GHz Wi-Fi, Classic Bluetooth and BLE. Check the exact package on arrival. Battery versions include a separate 800 mAh cell. Runtime remains unmeasured.

The knob gives **two active-low direction pulses**, CW on GPIO20 and CCW on GPIO21. The [factory guide](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/Instructions-For-Use) describes rotation only. Use signed step counts, debounce each direction, and reserve confirmation for touch. The demo uses 60 steps per virtual revolution and 0.5 dB per step. Measure the mechanical count. Run the vendor switch, vibration, display/touch, IMU and wireless examples separately before combining them.

| Development route | What it proves | Recommendation |
| --- | --- | --- |
| Windows LVGL host | The real drawing code, round crop, input geometry, timing model and LAN client can run on this PC. | Use now. The [LVGL desktop approach](https://lvgl.io/docs/open/integration/pc/windows) works with a Windows host. Our host presents an LVGL memory buffer through Win32 and uses that same buffer for headless tests. |
| [Wokwi P4 preview](https://docs.wokwi.com/guides/esp32) | The beta P4 dev kit can help with a GPIO interrupt or firmware experiment. Its published peripheral table does not establish support for this exact display, touch stack, IMU, radio pairing or battery behavior. | Optional for isolated firmware checks. It cannot establish end-to-end behavior of this assembly. |
| Physical Waveshare | Display timings, first pulse after wake, current draw, radio coexistence and touch ergonomics | Use [Waveshare’s ESP-IDF instructions](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/ESP-IDF) as the starting point. Match the examples’ IDF v6.1, `esp32p4`, `waveshare/waveshare_boards`, `esp32_p4_knob_touch_amoled_1_75`, shared wireless code and LVGL 9.x. Pin the exact component versions after the first clean vendor build. |
| Other dial displays | The [Elecrow 1.28-inch](https://www.elecrow.com/crowpanel-1-28inch-hmi-esp32-rotary-display-240-240-ips-round-touch-knob-screen.html) is 240 × 240. The [2.1-inch](https://www.elecrow.com/crowpanel-2-1inch-hmi-esp32-rotary-display-480-480-ips-round-touch-knob-screen.html) is 480 × 480. | Keep a board adapter boundary. The Waveshare is the only first target. Revisit type sizes and hit areas for a smaller display. |

### Wake behavior that can ship

1. **Awake.** Touch controls use the four radial sectors. The center opens the scene picker. The top toggles mute, bottom plays or pauses, and the sides skip. Rotate for Denon volume. Use a short haptic tick only for accepted input and test whether vibration triggers the IMU.
2. **Dark after 60 seconds by default.** Turn off panel output and keep input monitoring alive. Start with the CPU awake. Then measure light sleep and Wi-Fi recovery. A shake, key or touch wakes the face. Consume the wake tap. Retain the first detent and apply it once against fresh AVR state. A turn with the receiver off must never silently start a scene.
3. **Deep sleep after four idle hours.** Inhibit it while the Denon or TV is known active or a transition is pending. In production, give stale observations a bounded grace period before sleeping. The [P4 GPIO table](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/peripherals/gpio.html) and [sleep reference](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/system/sleep_modes.html) put the native deep-sleep GPIO wake range at 0–15. The stock knob pins 20/21 fall outside it. If first-turn wake is essential even overnight, stay in a tested light-sleep mode with the GPIO domain available and measure the battery cost.
4. **Wake from deep sleep.** The simulator requires **Wake**. On the board, qualify a short PWR press on GPIO2 with the PMIC and test QMI8658 wake interrupts on GPIO4/5. Confirm the sensor rail stays on and the interrupt stays asserted long enough. Verify desk bumps, motor feedback, wake latency and false wakes. Touch interrupt GPIO26 is also outside the native deep-sleep wake range. Reconnect and refresh before allowing a volume write. Full power-off is a separate PMIC state.

For charging, keep USB-C as the baseline. A removable external Qi receiver or dock is a mechanical experiment. The metal enclosure, cable clearance, strain, alignment, temperature, available current and loss of the USB data port all matter. Verify the receiver and charger as a pair and retain wired access for recovery. The [Wireless Power Consortium](https://www.wirelesspowerconsortium.com/blog-pages/how-do-magnetic-chargers-work/) explains alignment and foreign-object detection. The board documentation makes no claim of built-in Qi.

## Module boundaries

```text
Windows host                 ESP-IDF board adapter
mouse / wheel / keys         touch / direction GPIO / IMU / PWR
         \                     /
          shared input map and wake policy
                      |
          LVGL face + local feedback
                      |
        intents out       observations in
                      |
        scene coordinator on Windows / P4
        /            |             |          \
  direct IP     Bluetooth HID   ESPHome IR   Home Assistant
  AVR, TV,      Shield          AR01V3       Tapo, lights,
  players                       in closet    extra telemetry
```

| Owner | Responsibility | Current boundary |
| --- | --- | --- |
| Shared domain | Touch map, enabled controls, display values and the timestamped playback clock | `src/puck.*` has no platform, clock or network calls. |
| [Scene sequencer](../modules/sequencer/README.md) | Decide the next action from a target, timed observations and pending work | `modules/sequencer` builds independently. The Windows demo supplies its own mock devices and samples. |
| Shared face | Render a single 466 × 466 square with a circular active area | `src/face.*` and `src/paint.h`. Supply an LVGL draw layer and view data. Enable matching Montserrat sizes on the board. Verify RGB565 output and memory usage there. |
| Host and board | Schedule redraws and translate physical input to keys and signed detents | `desktop/main.cpp`, `display.*` and `panel.*` are Windows/test concerns. The future board adapter should queue GPIO and IMU events, keep I²C and network work out of interrupts, and use a single LVGL owner. |
| Room model | Simulated equipment feedback, source selection, player samples and power delays | `desktop/room.*`. Demo only. Use its timelines as contract tests for the shared coordinator. |
| [UI volume dial](../modules/ui_volume/README.md) | Convert knob steps and mute requests to bounded absolute changes | The app supplies limits and fresh observations, then maps requests to receiver commands. The dial has no protocol or display dependency. |
| Direct Denon | Power, input, volume, mute, processing and diagnostics | `modules/denon` owns one typed command interface, reply parsing and the Windows transport. The viewer is read-only. Only the separate setter can change a live source or audio setting. |
| LG webOS observer | Pair explicitly and report model, power, active app, input and sound output | `modules/lg_webos` uses the [aiowebostv package](https://pypi.org/project/aiowebostv/2.0.3/) directly. The Python tool is optional and separate from the C++ UI and P4 firmware. |
| [Android TV](../modules/android_tv/README.md) | Read Shield power and foreground package, or run a separate manual wake test | The desktop adapter uses [androidtvremote2](https://pypi.org/project/androidtvremote2/0.3.3/) directly. Only explicit pairing creates credentials. The separate wake script requires `--send` to issue a key. Neither the simulator nor the board invokes it. |
| [Cast status](../modules/cast_status/README.md) | Read the Cast receiver's HDMI flags, app ID and normalized volume | Optional desktop reader using [PyChromecast 14.1.1](https://pypi.org/project/PyChromecast/14.1.1/). No pairing, scene logic or commands. |
| [Home Assistant observer](../modules/ha_observer/README.md) | Decode one entity, track freshness and schedule the next read | `modules/ha_observer` has no UI or transport. `desktop/ha_config.cpp` maps IDs to roles, `desktop/home_assistant.cpp` sends Windows GET requests and `desktop/observe.cpp` formats the dashboard. |
| Real coordinator | Own the scene generation, retries, sequencing, fault state and manual overrides | Run the same decision logic on Windows and the P4. Inhibit sleep during a transition. Re-read state after a reset and discard superseded requests. |
| Device adapters | Discover capabilities, normalize feedback, send explicit commands, retain each field’s origin and timestamp | Prefer the device's local protocol for AV control. The AR01V3 is a separate encrypted IR endpoint. HA owns plugs and lighting. Keep pairing secrets with each adapter. |

For the live protocol, use a small set of requests such as `Turn(+2)`, `SetMute(true)`, `Transport(next)` and `ChooseScene(shield)`. A request carries a sequence number, creation time and scene generation. Observations carry device, field, value, source, receive time and availability. Keep desired, pending and confirmed values separate. Treat stale, unsupported, off and unreachable as different outcomes.

The console tool `puck_plan` and the dial both drive the `simulated_room` library. The console runs simulated time in 125 ms increments, records the worker's actual decisions and stops on the first failed scene. It does not use the Windows network transports. Its timeline shows the simulated delay between requests and observations. Use the timestamps to check ordering and interlocks. Measure real equipment latency separately.

The simulator opens with an active Shield session. Each scene in `demo.targets` names the desired receiver and TV power, optional route, sound requirement and playback recipient. The simulator can delay or lose the second plug reading or force it to remain on. The timer runs a worker that checks the latest readings against the desired scene. It stops on success, when the current device runs out of attempts or when the whole scene times out. A new selection replaces the goal. The default simulator models independent TV power. The library also guards TV commands that can affect receiver power. Confirm the installed CEC behavior before choosing this setting in a physical adapter.

The observer polls [individual REST states](https://contributors.home-assistant.io/core/internals/rest-api/) one at a time in the background. Each read has a separate dispatch timestamp and retry count. A success schedules a new read in five seconds. Temporary failures get two retries after waits of two and four seconds. The app can restart exhausted reads on request. A missing entity stops only its own reads. Authentication failures and redirects halt the session. Readings expire after 12 seconds even while a response is outstanding. This display timeout is independent of the tighter power sequencing rules.

Start with fresh reads of the two HA-managed switches. If measured latency requires subscriptions, use [HA WebSocket](https://contributors.home-assistant.io/core/internals/websocket-api/) for changes and resync after reconnects. The P4 should use narrowly scoped authorization where possible. Retain the subwoofer interlocks on every transport. Failure to reach HA blocks plug-dependent transitions but should leave receiver volume and player controls usable. No always-on PC service is planned.

### Scene audio settings

The room simulator converts each requested audio option into a Denon command when it loads the file. On each update it passes the first known difference to the sequencer. After the room reaches its power and input targets, the sequencer permits one setting at a time, with the same retry limit as other actions. Only a matching report confirms the change. Missing controls are skipped and the display names the first one. A new scene replaces pending work. The simulator deliberately delays the CBL/SAT input and omits compression and loudness for Bluetooth to exercise these cases. Actual receiver behavior still needs verification.

### Volume and metadata

The dial and Denon library each build independently. Only the application connects them. The dial is tested without Win32 or LVGL. In `--denon-demo`, it uses a 75 ms aggregation window, 3 dB maximum change, 1.2 s confirmation deadline and 3 s freshness window. These are initial testing values. The simulator generates the absolute receiver path and changes only an in-memory main zone. Its −30 dB ceiling never applies to a physical receiver. The dial remains disconnected from live writes. The direct viewer's normal polling rate is too slow for those confirmation deadlines.

The read-only viewer uses one worker at a time. Each cycle publishes the main zone first. On a new active input or listening mode, and about every four seconds while stable, it requests diagnostics and then checks the main zone again. It accepts the signal only across matching active inputs and modes. A volume or mute change keeps the same signal. Both kinds of reading expire six seconds after dispatch. An unusually slow diagnostic request can delay the next poll. For eventual dial writes, use `readFor(command)` immediately after sending and defer diagnostics until confirmation.

- Use the Denon main zone as the sole volume and mute owner. Aggregate quick turns for roughly 50–100 ms, cap each batch and allow one in-flight write. On new feedback, reconcile pending steps. On timeout, drop old steps and read again. Avoid delayed bursts after reconnect or fighting another remote.
- Calibrate against the physical front panel at several low settings with a configured household ceiling. Start with one downward step. The demo’s 0 dB upper bound is a simulation choice and must not become the live limit. HA’s [Denon implementation](https://github.com/home-assistant/core/blob/dev/homeassistant/components/denonavr/media_player.py) exposes normalized volume. Verify any conversion to dB against the installed integration and receiver.
- Separate incoming codec, channel layout, processing mode, HDMI input, HDMI output and TV source. Display the active input or app while formats settle. Keep unknown fields blank. For remaining time use position, duration, playback state and the timestamp of the last position update. Advance locally only while playing and reset on seek or title change. Show the next track only for a real queue.

## Device and source survey

| Priority | Integration | First path and validation |
| --- | --- | --- |
| P0 | Denon AVR-X3900H | Use the unified receiver module for [direct LAN control](https://manuals.denon.com/AVRX3900H/NA/EN/RQIFSYzprtydut.php) for source, volume, mute and power. Test HTTP while [HA Denon AVR](https://www.home-assistant.io/integrations/denonavr/) owns the single Telnet connection. Verify separate IR On and Standby commands before using them. Check [Network Control](https://manuals.denon.com/avrx3900h/na/en/HJWMSYmehwmguq.php) for standby reachability and measure its power tradeoff. |
| P0 | Audio and video diagnostics | The [X3900H INFO page](https://manuals.denon.com/AVRx3900H/na/en/GFNFSYcsmwwkkn.php) distinguishes signal, mode, channel count, sampling rate, resolution and HDR. A [community protocol example](https://github.com/ol-iver/denonavr/issues/363) describes `GetInputSignal`, `GetAudioInfo` and `GetVideoInfo` queries via `AppCommand0300.xml`. This is a lead to verify on the installed firmware. Compare known stereo, multichannel and HDR sources to INFO and save redacted fixtures. Use one diagnostic reader to avoid duplicate queries. |
| P0 | LG webOS | Use the desktop observer during a manual HDMI and built-in app switch. Compare [HA webOS TV](https://www.home-assistant.io/integrations/webostv/) if useful. Check whether a TV input change is even needed when switching sources. Defer commands, wake and the board transport until the installation is known. Confirm whether sources run through the AVR or plug directly into LG and return over eARC. An LG app name gives no assurance about HDMI resolution or HDR. Treat proprietary signal telemetry as optional. |
| P0 | Tapo subwoofer plugs | Use [TP-Link Smart Home](https://www.home-assistant.io/integrations/tplink/) in HA, with a separate observed switch per plug. Confirm model, firmware, local authentication, response latency and power-restore behavior. Keep TP-Link credentials on HA. Check both switches individually before proceeding. |
| P1 | NVIDIA Shield | See the [wake trial](#shield-wake-trial). Run the direct observer while switching apps with the physical remote. Confirm the Denon input separately. Check whether the app report affects the on-screen keyboard. [Android TV Remote](https://www.home-assistant.io/integrations/androidtv_remote/) provides app identity but lacks playback state. Try [Cast](https://www.home-assistant.io/integrations/cast/) or the specific player for track and position. Test each streaming app. The Shield remote's IR emitter may target the AVR or TV. Verify the exact Shield model before assuming IR reception. |
| P1 | Roku | [Roku’s ECP documentation](https://developer.roku.com/dev/docs/external-control-api) restricts third-party commands. Check applicability to this controller before choosing a command path. A successful device query does not confirm key access. Check the installed model, mobile-control setting and [HA Roku](https://www.home-assistant.io/integrations/roku/) observations. Verify play, replay and forward per channel with a supported remote. A player that stays on only needs an AVR input switch. |
| P1 | Panasonic Blu-ray | Identify the player and test direct IP support. [HA Panasonic Blu-ray](https://www.home-assistant.io/integrations/panasonic_bluray/) requires the same subnet and lists limited status on DP-UB420, UB820 and UB9000. Test power, play, pause, chapter skip, duration and position separately. Use the closet AR01V3 for learned commands that IP cannot reach. |
| P1 | Phone audio | Pair the phone directly with the [X3900H](https://manuals.denon.com/AVRx3900H/NA/EN/SEHFSYvfqpodjf.php). Select Bluetooth with the TV off. Verify reconnect, transport forwarding and metadata. The puck is a controller. Routing audio through its own A2DP sink would create a different playback path. Use [HEOS queue data](https://www.home-assistant.io/integrations/heos/) only for HEOS sources that expose it. |
| P2 | Lutron | Reuse HA lights or scenes after identifying the bridge family, for example [Caséta](https://www.home-assistant.io/integrations/lutron_caseta/) or [RadioRA 2](https://www.home-assistant.io/integrations/lutron/). Lighting failure should never prevent volume control or shutdown. |

### Closet IR path

The [AR01V3 module](../modules/closet_ir/README.md) contains the existing ESPHome firmware configuration, its in-memory history and a Python client with persistent named waveforms. Named sends preview offline. RAM replay previews fetch the complete capture and verify its identity. Both client commands require an explicit `--transmit` to emit a frame. The firmware checks the boot and capture IDs again on replay. The client checks the node name independently of the host address and works directly over the LAN when HA is offline. Losing the access point can also isolate the AR01V3. Use IP feedback to verify an IR effect. Received keys are refresh hints, including possible self-echoes. They never prove a device changed state.

The scene engine should allow at most one tested discrete IR fallback per requested action and scene generation. Keep toggles, volume steps, playback keys and menu navigation manual if there is any ambiguity. Never send IR standby before the existing HA plug confirmations and shutdown delay. An unavailable receiver and a confirmed standby receiver are separate states.

### Scene targets and routing

These are initial wiring assumptions for the demo. Replace the names with the receiver’s reported source list and the actual LG port before enabling writes.

| Scene | Denon main zone | LG | Transport recipient | Subs |
| --- | --- | --- | --- | --- |
| Blu-ray | On, Blu-ray | AVR HDMI | Panasonic chapter and playback keys | Delayed on |
| Shield | On, Media Player | AVR HDMI | Android TV Remote or active app | Delayed on |
| Roku | On, CBL/SAT | AVR HDMI | Roku remote | Delayed on |
| Phone | On, Bluetooth | Off | Phone or receiver if supported | Delayed on |
| All off | Standby after subs | Off after AVR | None | First off |

Each simulated device reports state independently. The worker corrects one difference at a time. Before enabling real control, confirm which source devices should power down with the room.

### What the dial can show

The selected scene is a request. The Windows demo enables volume and mute for an active scene with a fresh main-zone power reading. It exposes a player only when the receiver is on and the current input matches that scene’s configured input. An input reading from before the latest power-on cannot establish a match. During a switch, the previous player’s clock stays private so cancelling can restore it. No play or skip request carries over. A failed plug read leaves a confirmed player usable. During shutdown, the center reports the outstanding device or countdown and the four surrounding scenes remain selectable.

`puck::Playback` takes a position, duration, sample time and playing state. Pass monotonic milliseconds from one clock. On seek or track change, supply a new sample. Paused positions stay fixed. The shared face hides progress when duration is unknown. The Phone example alone has a simulated queue. The two live viewers have no transport keys or estimated playback time. The HA player field belongs to the configured entity and gives no assurance that the receiver is listening to it.

1. Read observations before acting. An IP response proves reachability only. Return to the scene picker when the room is confirmed off. On unknown state, show unavailable and still allow local navigation.
2. Replace the desired state on each selection. Cancel superseded waits and re-read before every delayed action. With subs unexpectedly on and the AVR off, get the subs off first. Wake the AVR, confirm power, set the correct TV and source, then recheck the route after CEC settles. Start the default 3 s delay at **confirmed AVR on**. Power both plugs only if sound is still wanted and the route is ready. Switching between two sound scenes should keep the subs up.
3. On shutdown, request both plugs off and verify **each**. Start the configurable 3 s lead when the last off report arrives. Take new readings of both plugs at the deadline. Only after both confirm off, put the receiver in standby and wait for confirmation before turning off the TV. If a plug is unknown or stuck, report which one, hold the automatic receiver shutdown and offer explicit operator intervention. Test with the subwoofers disconnected first. The timing is a starting point, with no guarantee against pops or external CEC power changes.
4. Prefer explicit power and input commands. The simulator allows three attempts per unresolved device, each with a four-second timeout. Adjust `scene_worker.max_attempts` and `scene_worker.timeout_ms` after measuring response times. Never repeat power toggles, play/pause or relative volume after an ambiguous response. Stop on manual overrides after convergence. A persistent fault should name the device and let the user retry.
5. Separate selection from playback state. Mute and rotation always go to Denon. Route the other sectors by the confirmed active source. Disable unavailable actions instead of claiming a successful skip. Reconcile changes from physical remotes without automatically reversing them.

## Buttons, keyboard and administration

- **Keypad input.** Map USB or Bluetooth consumer keys to the same semantic actions as the screen. Start with one paired device, explicit pairing mode, a cancel/forget action and rebindable controls. The [ESP-IDF HID host API](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/bluetooth/esp_hidh.html) and [P4 USB host stack](https://docs.espressif.com/projects/esp-usb/en/latest/esp32p4/usb_host.html) describe the two roles to test. Verify the board’s USB host wiring, VBUS supply and connector before buying a wired keypad.
- **Keyboard output.** Prefer direct navigation and test text entry via Android TV Remote. For a physical HID fallback, [ESP-Hosted has a Classic HID device example](https://components.espressif.com/components/espressif/esp_hosted/versions/2.12.5/examples/host_bluedroid_bt_hid_mouse_device?language=en). Confirm compatible radio firmware, keyboard reports and reconnect with Wi-Fi active. Test input and output independently before attempting a simultaneous Bluetooth relay. Forward only explicitly mapped events and release all held keys on disconnection.
- **Phone keyboard.** Prototype a paired HA dashboard with a visible destination and send action. Support D-pad, select, back, next and short text. Do not retain text in logs or send it to a different scene after a switch. [USB HID device mode](https://docs.espressif.com/projects/esp-usb/en/latest/esp32p4/usb_device.html) would require a data cable to the target host. [Plug orientation](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X/FAQ) selects USB-to-UART or native P4 USB. Budget for one exposed port shared with charging and debugging.
- **Configuration.** `desktop/scene_config.h` separates scene values and validation from the screen. The simulator, `puck_plan` and `puck_config` use the same parser. The editor converts old scene files to version 2, previews differences and replaces just the known simulator fields. It saves a private recovery copy and exports a separate document with anonymous route labels. Connection setup stays with each device. Future administration forms should use the same validation and leave local credentials and bonds outside exported JSON.
- **Web administration.** Leave the listener disabled by default. A physical gesture can enable it for one hour with a visible expiry and an explicit off switch. Restrict access to the trusted LAN interface and subnet, enforce HTTPS with a trusted certificate, set or change a unique admin password, throttle repeated login failures, expire sessions and protect writes against CSRF. Follow [OWASP authentication](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html) and [CSRF guidance](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html). Prefer HA’s existing discovery for Denon and LG. Offer manual IP or suggested devices with a test and confirmation before saving. No network-wide probing on startup.

## Shield wake trial

On 2026-12-24 the player advertised Android TV Remote v2 and Google Cast on the LAN while the TV was reported off. The device identified itself as an NVIDIA SHIELD Android TV. Its `sif` product code points to the [2019 tube model, P3430](https://www.androidtv-guide.com/streaming-gaming/nvidia-shield-tv-tube/). The connection type was missing. The Android TV service identity and the active network interface reported different MAC addresses. Use the current neighbor entry to identify the active interface. No addresses or pairing material are included here.

| Action | Result observed on the LAN |
| --- | --- |
| Read the Cast receiver and Denon | Cast reported standby, inactive HDMI, no Cast app and an adjustable level of 7/15. Denon main zone reported standby. |
| Lower the Shield volume for the trial | A new Cast report confirmed 1/15. No mute or receiver changes were sent. |
| Send one standard Wake-on-LAN packet for the current interface | No change in the Cast flags or Denon state in 30 seconds or at the later check. This trial did not demonstrate a working wake path. |
| Request the default Cast receiver without providing media | The client returned `RequestFailed`. By the first read at 4.2 seconds, the standby flag had cleared and HDMI was active. Later reads confirmed both flags. No Cast app or media session was present. The Denon stayed in standby. |

These were manual experiments. The Cast reader makes status requests only. [Google describes Cast standby in relation to HDMI](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.CastReceiverContext#getStandbyState). The screen was unobserved, Android power was unavailable and the physical TV state remains unknown. Do not automate the empty launch or retry an apparent failure without checking for effects.

For the next trial, pair Android TV Remote with the screen visible. Check power and foreground package against the physical display, Cast flags and receiver input. In `modules/android_tv`, preview with `wake.py`. The [manual wake test](../modules/android_tv/README.md#manual-wake-test) sends one [Android wake key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_WAKEUP) only with `--send` and an explicit asleep report. Check whether the Shield's remote service accepts the key and whether the original app stays in front. Keep volume and mute with the Denon during normal operation.

## Denon standby trial

The verified AVR-X3900H answered model, main-zone state and diagnostic reads on TCP 8080 while both zones reported off. One status read took about 15 ms. The optional diagnostic query took about 280 ms. This is a small sample. Signal fields remained populated with the receiver off and are hidden in standby. No Wake-on-LAN packet is necessary to read this installation. Waking it is a separate, unverified action.

Each of the two HA devices labeled for the left and right subs exposed two switched outlets. Confirm which channel feeds each actual load before enabling power coordination. An instantaneous zero-watt sensor reading does not prove a switch is off. Keep the existing integration unchanged.

## Information for room trials

- For the optional observer, the trusted HA origin and non-secret entity IDs for Denon main zone, LG, the Shield media player and remote, Roku, Panasonic and each Tapo. Set a token locally only when using the observer.
- Actual Denon input names, LG model and HDMI port, eARC/CEC settings, player wiring, Panasonic model and Tapo model numbers. Record which devices should remain on between scenes.
- A comfortable maximum dB setting, desired step size, and whether preserving overnight rotation wake justifies higher standby use. Establish a wired runtime and battery baseline before adding a dock.

For the first direct Windows trial, identify the Denon host and main zone. Compare read-only observations with the front panel and save redacted responses before enabling any commands. The other devices and HA mappings can wait for their own trials.
