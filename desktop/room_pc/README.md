# Media Puck with live equipment

Double-click **Media Puck** or run `.\run.ps1 -Firmware -LiveRoom`. **Media Puck - Share Webmin** opens the same running puck to signed-in browsers on your home Wi-Fi. Opening the page reads equipment. Using the controls can change volume, switch sources and start playback.

## Editing code while the room runs

The [source watcher](source_watch.py) checks the first-party source directories every 1.5 seconds and waits for two matching checks. Save a Webmin script, stylesheet or HTML file to refresh open dashboards on their next poll. Changes to the room's Python code or the live firmware restart the room and its P4. Compiled changes rebuild the affected targets first, using the tool paths from the last `-LiveRoom` build. A new `hardware/build-live/board-merged.bin` also restarts the emulator.

The [host](live_host.py) keeps the Wi-Fi listener, browser sessions and sign-in limits. Reload waits for input, pairing, recording and scene work to finish. A room restart ends setup approval and clears temporary screen state. Save any edits in the browser before changing source. If a build fails, the current room stays available. Check `build/desktop/room_pc/reload.log` and save the corrected source to retry.

The watcher ignores `pc_usb`, private settings, tests and generated build trees apart from the live image. Use **Reload settings** for configuration changes. If you change the launcher or watcher itself, run `.\desktop\room_pc\.venv\Scripts\pythonw.exe -B .\desktop\room_pc\server.py --replace` from the repo root. This replaces the host process and ends browser sessions. While sharing, Windows asks for the new firewall rule before the old host exits.

## What runs on the P4

ESP-EMU boots the P4 ROM, ESP-IDF bootloader and live build of `media_puck.bin`. The [firmware](../../hardware/main/live_transport.cpp) runs LVGL, applies the public wheel configuration, displays [equipment readings](../../modules/live_room/readings.cpp) and translates [dial input](../../modules/live_room/dial.cpp) into equipment requests. The browser opened by the shortcut displays the 466 x 466 RGB565 panel. A click drives the touch controller and a turn pulses a GPIO pin. Expand **ESP32-P4 emulator** to see the frame, touch and knob counters.

Webmin renders SVG commands from that same chip and sends completed gestures to it. Opening another browser keeps the current page. One [emulator process](../firmware/emulator/live.mjs) serves the room. `puck_room.exe` is a native comparison tool. The live launcher has no native fallback.

The [firmware pairing menu](../../modules/live_room/pairing_menu.cpp) selects the device, shows search results and requests confirmation. The [host adapter](equipment/dial_pairing.py) runs Wi-Fi discovery and the device protocols. Addresses, device keys and tokens stay on the host. The [UART adapter](emulator/p4.py) carries the public display data and requests. The [offline exercises](../firmware/README.md) for mock equipment and updates are separate builds.

## Find Webmin and identify the build

On the dial, open **Settings > Network info**, just below **Pair equipment**. You can see the connected Wi-Fi name, a four-bar signal icon when Windows reports reception, and the puck's IPv4 address. With [LAN sharing](#share-on-the-home-wi-fi) active, open the full HTTPS address shown on the dial from the same Wi-Fi and sign in with your Webmin password. Opening this page leaves sharing unchanged. **Back** returns to the same spot in Settings.

The last line identifies the firmware running on the P4. In `Build 2026-12-26 | #5 | ff691a1d+` the date is the build machine's local date, `#5` counts all commits through that revision (including the first), and `ff691a1d` is the short Git ID. A trailing `+` marks a checkout with uncommitted changes. A shallow checkout shows `#?`. A source archive without revision information shows `Git unavailable`.

## Connect the room

On the dial, open **Settings** and scroll to **Pair equipment**. The **Pair equipment** button above the dial opens the same menu. You can keep using the room during setup. A browser connected over LAN confirms the Webmin password before searching or changing connections. **Lock setup** hides the forms and cancels pending requests from that browser.

1. **Denon receiver** searches for receivers. Choose the model and check the last number of its IP address. Choose **Verify and save**. A receiver with network standby enabled may answer while off.
2. **LG TV** searches for TVs. Turn the TV on, choose the right address, tap **Pair TV** and approve on the TV within two and a half minutes. **Cancel** leaves the previous connection intact.
3. **NVIDIA Shield** opens the Android TV form on this page. Select the Shield, choose **Request code** and enter the six characters from the TV within two minutes. Choose **Pair Shield**.
4. **Home Assistant** opens the server and device form on this page. Follow [Connect Home Assistant](#connect-home-assistant) below.

**Open device form** lets you enter an address manually or compare a changed address with the saved one. You can also choose **Scan for devices** above the dial to search all four groups. **Retry** searches just one group. Choose **Enter address** if nothing replies. The [scanner](equipment/discovery.py) reads announcements and checks Denon model information. Selecting a search result alone never changes a connection or sends a token.

### Check the connection

A saved pairing survives closing the browser and restarting the puck. Check the **Read** time on the device card. Compare the LG input or app and the Shield app ID with what is on screen. If a device is unavailable, check its power and address before pairing again.

**Quit Media Puck** and **Forget connection** are available only in the browser opened by the Media Puck shortcut on the host computer. The LAN page has **Sign out** instead. Neither is a step in pairing.

### Reconnect after an address change

If a saved device stops responding, choose **Find again** on its card. If setup is locked, confirm your Webmin password. The search covers just that device type. Select a result or enter the address manually. Check it against the device's network settings, especially if two devices share a name or model.

When you submit a different address, compare **Saved address** and **Proposed address**. **Cancel** keeps the current connection. Saved addresses are visible in the browser opened by the shortcut and in the Webmin browser that confirmed its password.

- **Denon** checks the selected receiver's model before saving. A different receiver needs a [new volume limit](#use-the-dial) even if its model matches.
- **LG TV** and **Shield** need fresh approval on the TV or a new Shield code. Their saved keys stay at the original address.
- **Home Assistant** requires you to enter a token for a different server address, including a change of scheme or port. Check the assignments before saving.

A failed check leaves the saved address in place. If another tab changes it first, review the updated addresses and try again.

### Check Denon scene inputs

With the Denon saved and room updates running, open **Denon receiver > Check scene inputs** on the room page. Choose **Read inputs** to take a main-zone snapshot. The check works in network standby on the tested AVR-X3900H. It makes no power, input or volume changes.

- **Requested** comes from the loaded `scenes.jsonc`. **Denon label** shows the name on the receiver. Renaming an input does not change which source a scene requests. **Other inputs** lists sources unused by scenes.
- **Hidden** means the receiver hides that source. **Visibility unknown** means it supplied no usable flag. **Not listed** means the scene's input did not match a recognized main-zone source. **None** means the scene leaves the input alone.
- Under **Denon input**, **HDMI 3** means the receiver assigns that input to connector 3. **No HDMI assigned** means the receiver explicitly shows a dash. A missing HDMI line means no assignment was reported, as with Bluetooth or an unavailable [Web Control menu](../../modules/denon/README.md#assigned-hdmi-inputs).
- Compare **Setup > Inputs > Input Assign** with the cables before changing a scene. The assignment alone cannot confirm which player is attached. After reloading settings or changing a connection, choose **Read inputs** again.

### Check Denon audio settings

With room updates running, open **Denon receiver > Check audio settings** on the room page. Each click reads the saved receiver once. Opening the panel, resetting the comparison or saving a report sends no command.

For a read-only signal check, wait for a steady soundtrack, choose **Read original** and then **Save report**. Compare the codec, input channels, sample rate, listening mode and both HDMI paths with [Denon's INFO screen](https://manuals.denon.com/AVRx3900H/na/en/GFNFSYcsmwwkkn.php). Check the incoming channels against the input signal diagram. The active speakers can differ after processing. A missing range is unknown, even at 4K. Choose **Start over** for each new soundtrack.

To test a setting as well, follow these steps.

1. Wait until the receiver is in use at a comfortable level. Keep the same input and soundtrack. Choose **Read original** and compare the values with the receiver menu. Note the listening mode, especially if Auto has selected a decoder by name.
2. Change one available setting using the Denon menu or a [fixed compression button](../../modules/page_config/README.md#equipment-buttons). Choose **Read change**. The middle column highlights differences.
3. Restore the original value yourself, then choose **Check restore**. Confirm on the receiver even if a read failed. If the receiver, input, codec, channel layout or sample rate changes, return to the original setup before restoring. **Start over** clears the readings in this tab.
4. **Save report** downloads `denon-audio.local.json` with the model, source, format, reading times, settings and compression restrictions. It omits the receiver address and session identifier. The report records observations only. It cannot tell which remote made a change.

Try PCM and a compatible Dolby or DTS soundtrack in separate runs. The receiver can still show a saved compression level on PCM. **Puck compression options** shows what the controller will offer for that signal. Verify availability in the receiver menu before testing a change. Dynamic Volume is separate from compression.

### Check LG picture settings

After [pairing](#connect-the-room), open **LG TV > Check picture settings** on the room page. The check reuses the live webOS connection. It reads only when you press a button. It cannot wake the TV, pair, set a value or restore a change for you.

1. Pick one group. Select the signal shown on the LG, or leave **Unknown**. Keep the same player, input, app, picture preset and signal for all three readings.
2. Choose **Read original**. Compare the rows with the LG menu. In **Add TV menu notes**, enter the actual preset, setting name and available choices or range. A row name is a candidate. **Not reported** and **Denied** leave its value unknown.
3. Note the original value on the TV. Change one setting with its remote, then choose **Read change**. Return it to its original value with the remote and choose **Check restore**. If the source changed, return to the original setup before restoring. Confirm on the TV even if a read failed.
4. **Save report** downloads JSON in this browser. It includes the model, app and input IDs, receiver observations, your signal selection, notes and the readings. Check the file before sharing it. **Start over** clears this comparison. Neither operation changes your room files.

Try the AVR HDMI input and a built-in TV app in separate runs. Denon HDMI in/out describe the receiver path. A player can already be scaling the source. A matching readback of a manual change does not establish permission to write it from the puck. See [the LG reader](../../modules/lg_webos/README.md#picture-observations).

### Connect Home Assistant

1. Select the suggested server or enter its address and port. If you have no saved server or recent scan, opening the form looks for [Home Assistant announcements](https://github.com/home-assistant/core/blob/dev/homeassistant/components/zeroconf/const.py) on the configured Wi-Fi. Use **Find Home Assistant** to try again. A scan leaves any saved or typed address intact.
2. Choose **Open Home Assistant security settings**. In your profile under **Security**, create a [long-lived access token](https://www.home-assistant.io/docs/authentication/) named `Media Puck`. Paste it into **Access token** in the setup form. Webmin and the USB entry file accept the same [token characters and length](../../modules/ha_client/README.md#read-and-control-an-entity). Paste the whole token without spaces or line breaks. Webmin requires a token and a local IPv4 address. In the browser opened by the Media Puck shortcut you can also use a trusted HTTPS hostname or reuse a token saved for that exact server.
3. Choose **Find devices**. Prefer HTTPS. If you allow HTTP on the local subnet, the PC sends the token unencrypted on every request to Home Assistant, even when the browser uses HTTPS to connect to Webmin.
4. Choose a different entity for each role or leave it **Unlinked**. Receiver-protected roles require `switch.*`. Other switch roles can use `light.*` too. Lighting roles list only `scene.*`. Review what each scene controls in Home Assistant.
5. For **Plug A** and **Plug B**, match the full ID below each selection to the wired outlet channel in Home Assistant. Names and matching power states alone cannot identify a channel. **Check states** refreshes the selected readings without switching anything, saving changes or restarting the five-minute countdown. If the wiring is unclear, choose **Cancel**.
6. Choose **Save connections** within five minutes. The puck reads the selected entities again before saving the server and links in `home_assistant.jsonc`. The token stays in the protected Windows profile. Compare the fresh outlet readings with Home Assistant.

## Use the dial

Volume and mute start disabled. After verifying the receiver, open **Denon receiver > Volume limit**. In LAN Webmin, choose **Unlock setup** and confirm your password if prompted.

1. Compare the main-zone dB reading with the receiver. Choose a maximum you have checked in this room.
2. Enter that maximum in dB, from -79.5 to 0 in 0.5 dB steps. Choose **Save limit** and confirm the receiver and value. Saving sends no volume or mute command.
3. Choose **Disable volume and mute** to return to display only. Replacing or forgetting the receiver through setup clears its limit. A failed connection check keeps the existing limit.

The form writes `volume_ceiling_db` in [`pc_usb/room.jsonc`](#edit-the-usb-settings) and updates the running dial. You can also edit the file and choose **Reload settings**. A missing field or `null` disables both controls. If the file changed outside Webmin, reload before saving. The simulator's volume range is independent.

- On Home, drag the rim or scroll over the dial to adjust volume by 0.5 dB per step. Each command moves at most 3 dB. Tap the speaker for explicit mute or unmute. The receiver must be on and report the input, volume and mute state. If another remote takes it above the ceiling, you can still mute. Lower it on the receiver before using the dial again.
- **Equipment log** shows the requested level and what the Denon reported. The puck checks the main zone immediately and can repeat the read twice within 1.2 seconds. A changed source, external adjustment, missing reply or timeout discards queued turns. The puck never repeats a volume or mute write. Check the receiver before turning again.
- Assign [compression buttons](../../modules/page_config/README.md#equipment-buttons) in [Edit buttons](#edit-buttons). A fixed button or a level selected from the DRC list requests Denon Dynamic Compression over HTTP. The button leaves power, input, volume, mute, Audyssey, Loudness Management and scene files alone. **Equipment log** below the dial shows the latest 32 lines from the firmware. The first write counts toward `scene_worker.max_attempts` in `room.jsonc`. The firmware waits `timeout_ms` between attempts and checks the setting again before retrying. A changed input, mode or codec cancels the goal.
- To [bind a lamp](../../docs/button-actions.md#bind-a-lamp), add its role to `room.jsonc`, reload, then connect it above. Choose **Home Assistant > Power** in **Edit buttons** for separate On and Off targets. An enabled tap controls real equipment. Check **Equipment log** for confirmation. A role used only by buttons can stay out of every scene.
- To [bind a lighting scene](../../docs/button-actions.md#bind-a-lighting-scene), declare the role in `room.jsonc`, reload and link it above. **Home Assistant > Activate lighting scene** sends one request per enabled tap. If the reply is uncertain, check the lights before tapping again.
- **[Scenes](#run-a-scene)** runs the selected `scenes.jsonc` entry. A tile, Home shortcut or keyboard binding can change real receiver power, input, audio settings and linked outlets.
- On the Shield input, tap **Play / Pause** at the center. The Shield reports the foreground app but cannot tell the puck whether it is playing. Until an app is reported, Shield navigation remains available and playback keys are disabled. **Keypad** opens the player controls. Back and Home go to the player. **Done** closes the keypad. Selecting or playing something can start audio.
- The puck [checks the Denon input](../../docs/player-navigation.md#decide-once-per-press) before sending a player key. A change or a one-second timeout cancels that press. Check **Equipment log**, then press again when the right source is visible. The direct remotes on the TV and Shield cards work independently of the Denon.
- With **Follow player** selected, check the destination and click **Use PC keys**. On Home or the keypad, arrows move, Enter selects, Esc goes back and Home opens the player launcher. Tab or click away to stop. The live [player route](../../docs/player-navigation.md) currently supports Shield over Android TV Remote. **Off** disables plain navigation and saves the choice in `pages/keypad.jsonc`. Starting the browser never activates key capture.
- When a menu can scroll, the mouse wheel over the screen moves just the list, even at the top or bottom. Over the rim, or anywhere on a page with no scroll range, it turns the knob. In **Settings**, the browser moves the rows and scrollbar immediately and sends the distance to the puck in the background. You can also swipe and lift over the rim. Webmin sends one gesture on release. Three knob steps move one row. Tapping an option saves it to `display.jsonc`.

### Run a scene

1. Check the [scene targets](../../docs/json-controls.md#current-scene-coverage), Denon inputs and linked outlets first. The factory scenes require both subwoofer links. A live tap can power equipment on or off. Use the [offline demo](../firmware/README.md#rehearse-a-blocked-shutdown) to practice with simulated devices.
2. Open **Scenes** and tap a tile. Home shows the current step. **Equipment log** records requests, retries and the reason for a block. A check mark follows a confirmed selection. A manual input change releases it.
3. While a scene runs, open **Scenes** and tap **Cancel** to stop further steps, even while a device is replying. A command already sent may still take effect. Check **Equipment log** for the device and request. If you select another tile, the puck waits for the outstanding request to finish or time out and reads the room again before acting.
4. **All off** checks both subwoofer outlets, waits the configured lead time and rechecks both before Denon standby. **Retry off** starts a fresh check after a blocked shutdown. The [center actions](../../modules/page_config/README.md#scene-picker) are in `pages/scenes.jsonc`.

**Outlet feedback.** If only Plug B stops replying, Webmin shows Plug B as unknown and keeps showing the current reading for Plug A. If a protected outlet turns on or stops reporting after **All off** finishes, the puck withdraws confirmation and names the outlet. It waits for you to select **Scenes > Retry off** before sending any more shutdown commands. A retry checks both outlets again and switches off only those still on.

**Shield power.** A check mark confirms the room settings requested by the scene. If the Shield reports standby on its assigned input, Home says **Wake Shield**. Use its remote. **Check Shield** means no current power reading is available. Both prompts clear when the player reports that it is awake. The puck sends no automatic wake or playback command.

**TV power is read-only.** The LG must already report the requested power state, or the scene must leave TV power alone. An unreachable TV has unknown power. A known mismatch shows **TV power unavailable**. The puck treats TV and receiver power as potentially linked until [room checks](../../docs/backlog.md#sources-and-display) establish the HDMI behavior.

The P4 runs the [same worker](../../modules/room_sim/scenes/scene_run.cpp) as rehearsal. The [host](equipment/scenes.py) collects fresh reports and sends one absolute command at a time. Scene feedback expires after five seconds. A normal screen refresh cannot renew it. A Denon setting unavailable for the current signal is logged as skipped. A setting already sent still needs readback.

### Edit buttons

To move the source name on Home, change `readouts.source` in `pc_usb/pages/home.jsonc` to `[17, -94, 162]` and choose **Reload settings**. In Webmin the same field is `home.readouts.source` under **Edit buttons > Edit JSON**. [Readouts and list layout](../../modules/page_config/README.md#readouts-and-list-layout) also covers hiding a field, changing row height and moving a menu exit.

To put pairing first, open **Settings** in the editor and set **Section 1** to **Pair equipment**. The display options keep their own order. In **Menus**, set **Pair equipment > Back** to **Close** to leave pairing in one tap. [Section names and menu actions](../../modules/page_config/README.md#settings-and-generated-menus) are also editable in `pages/settings.jsonc` and `pages/menu_pairing.jsonc`.

Choose **Home > By device > Scene shortcuts** to bind a specific scene by ID. The binding follows the scene through picker reordering. In **Scenes**, [fixed tiles](../../modules/page_config/README.md#scene-picker) use the same IDs. Numbered tiles follow list order. In **Keypad**, move navigation commands among the nine circles. Choose **Back on puck** for Done to return to the previous page. **Player Home** sends a key to the current player. **Edit JSON** also controls [placement and sizes](../../modules/page_config/README.md#player-keypad) in `pages/keypad.jsonc`.

On the room page, choose **Edit buttons** beside the dial. Try **Home > By device > Denon > Dynamic Compression > Medium**. Enter an optional label such as `Quiet` and choose **Bind to > Right**. Or start at **Right** to see only actions that fit there. The center only accepts playback controls.

- Pick **Choose on tap** under **Dynamic Compression** to save one **DRC** button. Tap it to see the current level, turn or drag to scroll and tap a level to send it. **Back** leaves the receiver alone. Input, decoder or format changes close the list. The same binding uses `"choose": true` in place of `"value"` in `pages/home.jsonc`.
- Selecting a position edits that button in the draft. **Move to** swaps both complete bindings. **Clear button** removes an optional tap. To replace the last Scenes exit, move it first.
- Check the current level or the reason a control is unavailable when you open the picker. A disconnected receiver keeps its buttons. Player controls follow the active source. An IR catalog button only logs a preview.
- **Edit JSON** and **Show form** edit the same draft. **Preview draft** shows the four room pages without controlling equipment. [Scenes](../../modules/page_config/README.md#scene-picker) supports movable tiles and navigation bars. [Modes](../../modules/page_config/README.md#special-modes) edits other profiles outside the room preview. **Cancel** discards the draft. Use **Restore defaults > Home** for just the entry page or choose another page, menu or shortcut list. **All pages and shortcuts** replaces the entire layout in the draft. Scene definitions and pairings stay in place. Choose **Show form** first for a partial reset from the JSON editor.
- Open **Shortcuts > Add shortcut** to [assign a key](../../docs/keyboard-shortcuts.md#assign-a-shortcut). Use **Choose manually** on a phone or **Listen** followed by **Use PC keys**. Review the action and tap **Save shortcut**. Hold Ctrl with **Use PC keys** active to see assignments. Restoring factory pages clears shortcuts and keeps device pairings.
- **Apply buttons** writes the changed files in `pc_usb/pages/` and refreshes the live dial. If someone changes the buttons, scene definitions or device assignments during an edit, cancel and reopen the draft. After an external file edit, [reload settings](#edit-the-usb-settings) first.

### Watch the room

Media Puck follows saved connections automatically. **Pause updates** stops polling and disconnects the remotes. Select **Refresh** to retry after a device comes online or credentials change. Each device gets up to three attempts. Readings expire after 30 seconds. Unreachable equipment has unknown power. A remote key sends one command. Scene setters have their own shorter feedback window and retry limit. Reconnecting never restarts a scene.

The live dial shows the incoming codec, conventional channel count (such as 5.1), sample rate and HDMI input format when reported. The receiver card lists the exact input channels and listening mode separately. It shows the resolution and dynamic range for each HDMI direction when available. If diagnostics drop out, the main zone can still update. An expired reading, a missing receiver and a receiver in standby have distinct displays.

### Record receiver readings

With room updates running, open **Denon receiver > Record receiver readings** in Webmin and choose **Start**. The recorder waits up to ten minutes for the next fresh reading with the main zone on. It uses the normal receiver checks. It sends no extra requests, changes no controls and records no audio.

While watching the Denon INFO screen, note the input and try one manual change, such as mute. The recorder keeps up to one minute of readings. Failed checks appear as unavailable. Recording stops early if the receiver enters standby, room updates pause or the receiver reaches its retry limit. Choose **Finish now** to stop sooner.

- **Download P4 review** gives you a standalone HTML file. Open it to step through the dial readings and save INFO screen notes. A separate emulated P4 renders the review with factory settings while the live dial keeps running.
- **Save JSONL** downloads `receiver.local.jsonl` for [native replay](../../README.md#record-a-receiver-check). Keep both downloads private. Custom inputs become labels like `Input 1`, but factory source names, formats, listening mode, mute and volume can still appear.

The recording stays in memory for the session that started it. Download before signing out, replacing or forgetting the receiver, or closing Media Puck. Choose **Discard** to clear it and start another check.

### Review Denon readings on the emulated P4

For a short [native receiver recording](../../README.md#record-a-receiver-check), use the [live build tools](#install-and-check) from the repo root. Try the synthetic example first.

```powershell
.\desktop\room_pc\.venv\Scripts\python.exe -B -m desktop.room_pc.emulator.denon_review denon.example.jsonl build\sample-review.html
```

Open `build\sample-review.html` in a current browser. Reading 3 has stereo PCM. Selecting BD clears the old signal at reading 5. Reading 6 shows Dolby Digital 5.1 with HDR10 in and SDR out. Reading 9 switches to PCM 2.0 with the same Dolby Surround listening mode. Neither range is reported anymore. Reading 10 loses the receiver. These are simulated examples.

For your own session, substitute `receiver.local.jsonl` and choose a new HTML filename under `build`. The tool uses the native replay parser and a separate instance of the live P4 firmware with factory defaults. It captures the 466 x 466 panel at each completed read. The timeline steps between samples. It does not simulate network delays between them or reopen your live room, settings or connections. Standby hides the last source and level.

Use **INFO screen notes** to flag differences at a particular reading. **Save notes** downloads only the marked readings, including the elapsed time, read duration and note. Closing the tab discards unsaved notes. Keep reports and notes private.

## Choose remote layouts

Open **Remote layouts** to select the receiver, TV, Blu-ray or Shield handset. Tap an illustrated key to see its assignment and edit it. Preview taps send no commands. Choose **IP only**, **IP first, IR backup** or **IR only** for each handset. For IR, select a Home Assistant transmitter and enter the device and button names. See [control method](../../docs/full-remotes.md#control-method) for examples and the ESPHome adapter. **Use defaults** selects the Denon, LG C6H and Shield layouts and clears button overrides. Choose **Save layouts** to apply. A changed selection or binding restarts the emulated dial. Your pairings and Webmin session stay in place.

Use **Full remotes** to send live presses. Scroll the image and tap a key. The outline and overlay show which key and transport were used. A lost response never causes the same press to be repeated over IR.

The [layout guide](../../docs/full-remotes.md#choose-a-handset) covers `pc_usb/room.jsonc`, the live files and templates under `pc_usb/remotes/`, and adding a private layout. Each profile uses a self-contained `face.svg`. Private photos are only used to trace outlines. If the artwork cannot load, check its digest, dimensions and matching profile revision.

## Edit the USB settings

In the browser opened by the Media Puck shortcut, choose **USB settings > Open folder**. The folder is `pc_usb` at the root of your checkout. Git ignores it. The first launch imports your previous four PC settings files if present. After that, the live files here are the working copies. Reloading the browser alone does not restart the host.

1. Edit any live file with a text editor. Use UTF-8 JSON with `//` or `/* ... */` comments and no trailing commas.
2. Choose **Reload settings** in that browser. This takes the place of ejecting the USB drive. Changes to related files are checked together.
3. To reset one section, copy its read-only template over the matching live file. The next reload makes the live copy writable again and repairs missing or edited templates. The Home Assistant template follows the current switch roles.

| Working copy | Template | Contents |
| --- | --- | --- |
| `display.jsonc` | `display.template.jsonc` | Theme, fonts, timers and format visibility |
| `pages/<name>.jsonc` | `pages/<name>.template.jsonc` | Button actions, Settings sections and menus |
| `pages/setup/<name>.jsonc` | `pages/setup/<name>.template.jsonc` | [Local setup and review](../../src/defaults/README.md#maintenance-buttons) button positions and sizes |
| `scenes.jsonc` | `scenes.template.jsonc` | Ordered scenes, players and scene targets |
| `room.jsonc` | `room.template.jsonc` | [Live Denon ceiling](#use-the-dial), switch roles, groups and timing. |
| `home_assistant.jsonc` | `home_assistant.template.jsonc` | Server URL and switch entity IDs |

Start with [Home](../../src/defaults/README.md#edit-one-page). Edit `pc_usb/pages/home.jsonc` or copy `home.template.jsonc` over it to reset Home. Each file contains just its own page. `pages/scenes.jsonc` is the picker layout. The root `scenes.jsonc` defines equipment targets. Save related edits before reloading so the puck can check the links together.

The live room checks and keeps `pages/setup/` edits on disk. Its dial has no firmware installation panel. To test a local review, open [the updates simulator](../firmware/README.md#usb-wheel-settings), choose the same setup file and use **Open .jsonc...** to import the edited copy. The simulator has its own virtual drive.

The PC uses the [firmware JSONC reader and writer](../../modules/wheel_files/wheel_files.cpp). A Settings tap on the PC or Webmin immediately writes `display.jsonc`. Saving or forgetting Home Assistant updates `home_assistant.jsonc`. A menu save regenerates the edited file with the standard comments. Other files are left alone. If you edited the same file externally, reload before using the menu. A rejected reload keeps the running layout and leaves the file available for correction.

The two one-use forms are ordinary JSON. They return to their blank templates on startup or reload, even for rejected edits. For a new HTTPS server supply `home_assistant_token_entry.json` along with the server and IDs. A saved token only works for the original server. The PC uses Windows networking. You can leave `wifi_password_entry.json` blank. A filled form stores a protected credential for the configured SSID and does not change Windows Wi-Fi or move Webmin to another network.

### Private PC files

The Windows profile at `%LOCALAPPDATA%\MediaPuck` holds `room.local.json` (pairings, protected credentials and a backup of the Home Assistant links), `webmin.local.json` (password verifier) and the HTTPS identity. Keep that folder private. The old plain wheel files there are no longer read after migration. The [standalone P4 simulator](../firmware/README.md) remains available separately.

## Share on the home Wi-Fi

Double-click **Media Puck - Share Webmin** and review the PowerShell UAC prompt. Only the firewall helper requests elevation. The shortcut reuses your saved password. On the first launch without a password, reveal and save the generated one in the local tab. The PC stores only its verifier. Use **Change Webmin password** to set a replacement and sign other browsers out.

On another device, open the HTTPS address shown under **LAN Webmin** and compare the certificate fingerprint before signing in. The PC checks the client IP and the configured Wi-Fi. The [firewall rule](webmin-firewall.ps1) limits TCP 18443 to this program, Wi-Fi adapter, profile, address and IPv4 subnet. Leave reverse proxies off this address. Failed logins are throttled. Browser sessions expire after 15 minutes without an authenticated request. An open dashboard keeps its session active.

Closing the tab leaves sharing on. **Stop sharing**, **Quit Media Puck** or a failed or changed Wi-Fi check closes it. After quitting the launcher, use the shortcut to share again. Automatic reloads keep sharing active. With sharing off, the PC host stops after 30 minutes without an authenticated browser request. Forcing the elevated helper to close can leave its `MediaPuck-Webmin-<guid>` rule behind.

## Code layout

[server.py](server.py) starts the room or reopens the running instance. Only the launcher adjusts the Python search path.
[portal.py](portal.py) serves the browser files, handles sign-in and checks access before dispatch.
[app.py](app.py) connects the dial and equipment to the room, pairing and local settings requests.

Run the tests from the repository root.

| Folder | Responsibility |
| --- | --- |
| [equipment](equipment/) | Denon, LG, Shield and Home Assistant transports, discovery, pairing and monitoring |
| [emulator](emulator/) | P4 process, serial messages, frames and input |
| [storage](storage/) | Per-user secrets, host profile and USB files |
| [native](native/) | C++ utilities for the USB format and dial comparison |
| [web](web/) | Host pages and browser controls |
| [Host tests](../../tests/desktop/room_pc/) | Pairing, monitoring, Webmin and emulated device checks |

## Install and check

Use the Windows CMake build, Python 3.12 or newer, and Git for Windows OpenSSL. Use the [firmware build environment](../firmware/README.md#build-and-check) with ESP-IDF 6.1, the Waveshare SDK, Node.js 24 and `ESP_EMU_DIR` pointing at ESP-EMU 1.5.0. From the repository root run

```powershell
.\third_party\setup.ps1 -Clients
cmake --build build --config Release --target puck_config puck_usb puck_receiver
.\desktop\firmware\build.ps1 -LiveRoom
.\desktop\room_pc\install.ps1
.\desktop\room_pc\.venv\Scripts\python.exe -B -m unittest discover -s tests/desktop/room_pc -v
```

The live build records Node and ESP-EMU paths in `build/desktop/room_pc/emulator.local.json` for the shortcut. It also saves the SDK and tool paths for automatic builds in `build/desktop/room_pc/rebuild.local.json`. Run the live build again after moving the tools. The tests use temporary profiles, loopback listeners and test devices. They do not change Windows Firewall or control the room.
