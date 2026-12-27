# Media Puck with live equipment

Double-click **Media Puck** or run `.\run.ps1 -Firmware -LiveRoom`. **Media Puck - Share Webmin** opens the same running puck to signed-in browsers on your home Wi-Fi. Opening the page reads equipment. Using the controls can change volume, switch sources and start playback.

## Editing code while the room runs

The [source watcher](source_watch.py) checks the first-party source directories every 1.5 seconds and waits for two matching checks. Save a Webmin script, stylesheet or HTML file to refresh open dashboards on their next poll. Changes to the room's Python code or the live firmware restart the room and its P4. Compiled changes rebuild the affected targets first, using the tool paths from the last `-LiveRoom` build. A new `hardware/build-live/board-merged.bin` also restarts the emulator. Automatic and manual runs of [build.ps1](../firmware/build.ps1) in the same checkout wait for each other while updating the shared ESP-IDF components and firmware image.

The [host](live_host.py) keeps the Wi-Fi listener, browser sessions and sign-in limits. Reload waits for input, pairing, recording and scene work to finish. A room restart ends setup approval and clears temporary screen state. Save any edits in the browser before changing source. If a build fails, the current room stays available. Check `build/desktop/room_pc/reload.log` and save the corrected source to retry.

The watcher ignores `pc_usb`, private settings, tests and generated build trees apart from the live image. Use **Reload settings** for configuration changes. If you change the launcher or watcher itself, run `.\desktop\room_pc\.venv\Scripts\pythonw.exe -B .\desktop\room_pc\server.py --replace` from the repo root. This replaces the host process and ends browser sessions. While sharing, Windows asks for the new firewall rule before the old host exits.

## What runs on the P4

ESP-EMU boots the P4 ROM, ESP-IDF bootloader and live build of `media_puck.bin`. The [firmware](../../hardware/main/live_transport.cpp) runs LVGL, applies the public wheel configuration, displays [equipment readings](../../modules/live_room/readings.cpp) and translates [dial input](../../modules/live_room/dial.cpp) into equipment requests. The PC shortcut and LAN Webmin both use the [SVG renderer](../../modules/local_admin/web/dial_svg.js) for the interactive dial. The firmware supplies the layout, text, artwork positions and button feedback. The browser moves the artwork during a drag while the firmware confirms the final position.

Clicks from the shortcut drive the emulated touch controller and turns pulse a GPIO pin. LAN Webmin sends completed gestures to the same running puck. Opening another browser keeps the current page. One [emulator process](../firmware/emulator/live.mjs) serves the room. `puck_room.exe` is a native comparison tool. The live launcher has no native fallback.

Expand **ESP32-P4 emulator** for frame, touch and knob counters. On the PC shortcut this also shows the actual 466 x 466 RGB565 display below the controls. Use this read-only view to check the panel fonts, colors and clipping. Closing it stops panel reads.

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

### Check the TV end of the route

With the LG paired, open **LG TV > Compare TV and receiver inputs** in Webmin. This check uses the existing room updates. It sends no commands and needs no additional pairing. The Denon and Shield appear if you have connected them.

1. Open a built-in TV app. Choose **Mark start**, then switch to the receiver's HDMI port with the LG remote. Check the LG input ID, app and sound output against the TV.
2. Choose **Start over** and **Mark start** on that HDMI port. Switch sources with the Denon remote. Look for a change in the Denon input while the LG port stays the same. A Shield app can remain open after you switch away.
3. Wait for each device's check time to advance. **Latest** highlights changes between known values. A lost connection leaves power unknown. Note any changes you see on the equipment, including other devices switching power or inputs.

**Save report** downloads `room-routes.local.json` with the two sets of readings, including app IDs and check times. Keep this file private. Closing the comparison or reloading the page clears the starting values in this tab.

Find the [LG port ID](../../docs/full-remotes.md#select-an-lg-tv-input) for the receiver. Add [`tv.input`](../../docs/json-controls.md#check-the-lg-input) to the relevant scenes in `pc_usb/scenes.jsonc`, then choose **Reload settings**. The dial waits for the TV to show that input before running the scene's **After routing** groups. If a TV app is open, use the LG remote to select the port. Retry the scene if it already timed out.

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
- On the Shield input, tap **Play / Pause** at the center. Android TV Remote reports the foreground app. For playback timing, [watch an existing Cast session](#watch-cast-on-the-shield). Until an app is reported, Shield navigation remains available and playback keys are disabled. **Keypad** opens the player controls. Back and Home go to the player. **Done** closes the keypad. Selecting or playing something can start audio.
- The puck [checks the Denon input](../../docs/player-navigation.md#decide-once-per-press) before sending a player key. A change or a one-second timeout cancels that press. Check **Equipment log**, then press again when the right source is visible. The direct remotes on the TV and Shield cards work independently of the Denon.
- With **Follow player** selected, check the destination and click **Use PC keys**. On Home or the keypad, arrows move, Enter selects, Esc goes back and Home opens the player launcher. Tab or click away to stop. The [player route](../../docs/player-navigation.md) follows Shield over Android TV Remote, the [Blu-ray handset](../../docs/player-navigation.md#blu-ray-navigation-over-ir) or [Roku keypad](../../docs/player-navigation.md#roku-navigation-over-ir) over IR. **Off** disables plain navigation and saves the choice in `pages/keypad.jsonc`. Starting the browser never activates key capture.
- When a menu can scroll, the mouse wheel over the screen moves just the list, even at the top or bottom. Over the rim, or anywhere on a page with no scroll range, it turns the knob. In **Settings**, the browser moves the rows and scrollbar immediately and sends the distance to the puck in the background. You can also swipe and lift over the rim. Webmin sends one gesture on release. Three knob steps move one row. Tapping an option saves it to `display.jsonc`.

### Watch Cast on the Shield

1. While casting to the paired Shield, select its Denon input. Wait for room updates to show the Shield app and the matching input.
2. In Webmin, open **NVIDIA Shield > Watch Cast**. The PC uses the [optional Cast reader](../../modules/cast_status/README.md#setup-and-offline-checks) in its own environment. It asks the saved Shield for status without waking it or launching an app.
3. Check Home for the percentage and playback time. Pause or seek with your usual remote to compare the next reading. The Shield card shows Cast state and any explicit codecs. The dial keeps the Denon's audio and HDMI readings. Center taps still use Android TV Remote.
4. Choose **Stop watching Cast** to clear the clock. Changing the input, app or connection ends the watch. Start it again when the Shield is selected.

The reader waits two seconds between checks. It drops timing after six seconds without a fresh sample and stops after three consecutive connection failures. The rest of the room keeps updating. Live streams, unknown durations and native apps without Cast timing leave the progress bar blank. The watch doesn't store titles or resume automatically.

### Run a scene

1. Check the [scene targets](../../docs/json-controls.md#current-scene-coverage), Denon inputs and linked outlets first. The factory scenes require both subwoofer links. A live tap can power equipment on or off. Use the [offline demo](../firmware/README.md#rehearse-a-blocked-shutdown) to practice with simulated devices.
2. Open **Scenes** and tap a tile. Home shows the current step. **Equipment log** records requests, retries and the reason for a block. A check mark follows a confirmed selection. A manual input change releases it.
3. While a scene runs, open **Scenes** and tap **Cancel** to stop further steps, even while a device is replying. A command already sent may still take effect. Check **Equipment log** for the device and request. If you select another tile, the puck waits for the outstanding request to finish or time out and reads the room again before acting.
4. **All off** checks both subwoofer outlets, waits the configured lead time and rechecks both before Denon standby. **Retry off** starts a fresh check after a blocked shutdown. The [center actions](../../modules/page_config/README.md#scene-picker) are in `pages/scenes.jsonc`.

**Player controls.** During a scene change, the dial pauses playback and navigation buttons that follow the selected player, including keyboard shortcuts for those actions. The puck discards these presses. When the scene finishes or you cancel, check the current player and press again. The separate TV and Shield cards still address those devices directly.

**Outlet feedback.** If only Plug B stops replying, Webmin shows Plug B as unknown and keeps showing the current reading for Plug A. If a protected outlet turns on or stops reporting after **All off** finishes, the puck withdraws confirmation and names the outlet. It waits for you to select **Scenes > Retry off** before sending any more shutdown commands. A retry checks both outlets again and switches off only those still on.

**Shield power.** A check mark confirms the room settings requested by the scene. If the Shield reports standby on its assigned input, Home says **Wake Shield**. Use its remote. **Check Shield** means no current power reading is available. Both prompts clear when the player reports that it is awake. The puck sends no automatic wake or playback command.

**TV power is read-only.** The LG must already report the requested power state, or the scene must leave TV power alone. An unreachable TV has unknown power. A known mismatch shows **TV power unavailable**. The puck treats TV and receiver power as potentially linked until [room checks](../../docs/backlog.md#sources-and-display) establish the HDMI behavior.

The P4 runs the [same worker](../../modules/room_sim/scenes/scene_run.cpp) as rehearsal. The [host](equipment/scenes.py) collects fresh reports and sends one absolute command at a time. Scene feedback expires after five seconds. A normal screen refresh cannot renew it. A Denon setting unavailable for the current signal is logged as skipped. A setting already sent still needs readback.

### Save a scene report

After selecting a scene on the live emulator, open **Equipment log > Save scene report** in Webmin. The browser downloads `scene-report.local.json`. You can save while a scene is waiting or after Cancel. Saving reads the history already in memory and leaves the equipment alone.

- Each selection starts a `run`. The `slot` is the position in `scenes.jsonc` starting at 1. All off uses 0. Switch numbers start at 1 in alphabetical order by switch ID in `room.jsonc`. The defaults use 1 for Plug A and 2 for Plug B.
- `elapsed_ms` measures time on the host from the first selection. A `poll` records what the [P4 worker](../../modules/live_room/scene_report.cpp) saw and decided. During All off, look for both switches at `off`, the `lead` countdown, a Denon standby request, then an off reading and `confirmed`. An unavailable reading stays `unknown`.
- A `request` phase means the puck chose an action. A separate `delivery` event records the adapter reply. Even `sent` still needs readback. A reply after cancellation keeps the original run number. A manual input change can produce `withdrawn` after confirmation.
- The [history](emulator/scene_history.py) holds the latest 256 events across scenes. `dropped` counts earlier events that no longer fit. Save before restarting the room or reloading settings. Reports include power states, input matches and timing. They omit addresses, credentials, app IDs, device labels and raw logs.

### Edit buttons

To add an optional [Favorites page](../../modules/page_config/README.md#favorites), choose **Home > Right > On puck > Favorites**. In **Favorites**, name the page and choose up to four actions. The center takes you back. Changes go to `pc_usb/pages/favorites.jsonc`. You can also open the page from a [keyboard shortcut](../../docs/keyboard-shortcuts.md) and leave Home unchanged.

To [change a button for just one scene](../../docs/json-controls.md#change-home-buttons-by-scene), choose **Home > Home for**, then choose the scene. **Default** edits the shared layout. Preview the scene before applying. The same changes appear under `by_scene` in `pc_usb/pages/home.jsonc`.

For [Blu-ray over IR](../../docs/player-navigation.md#blu-ray-playback-and-chapter-keys), try **Play** in the center of the Blu-ray scene and **Pause** under **Keypad > Transport**. The combined Play/Pause needs playback status that the IR remote cannot provide.

To [bind an installed remote key](../../docs/full-remotes.md#bind-a-remote-key-to-home-or-a-shortcut), choose **Home > Right** and a group such as **LG TV keys**. The action menu shows the current assignment. Editing that key in **Remote layouts** also changes what the Home button does.

To move the source name on Home, change `readouts.source` in `pc_usb/pages/home.jsonc` to `[17, -94, 162]` and choose **Reload settings**. In Webmin the same field is `home.readouts.source` under **Edit buttons > Edit JSON**. [Readouts and list layout](../../modules/page_config/README.md#readouts-and-list-layout) also covers hiding a field, changing row height and moving a menu exit.

To change [Network info](../../modules/page_config/README.md#network-info), open **Edit buttons > Network**. Try Back X `48`, Back Y `148`, width `144` and height `44`. Choose **Preview draft** to check the new position against the current connection. The Settings exit stays put. Edit the remaining captions and readouts in **Edit JSON** or `pc_usb/pages/network.jsonc`.

To change the [timer choices](../../modules/page_config/README.md#timer-choices), open **Edit buttons > Settings** or edit `pc_usb/pages/settings.jsonc` and choose **Reload settings**. The dial saves each timer tap in `pc_usb/display.jsonc`. Restoring the Settings page leaves the active times alone.

To put pairing first, open **Settings** in the editor and set **Section 1** to **Pair equipment**. The display options keep their own order. In **Menus**, set **Pair equipment > Back** to **Close** to leave pairing in one tap. [Section names and menu actions](../../modules/page_config/README.md#settings-and-generated-menus) are also editable in `pages/settings.jsonc` and `pages/menu_pairing.jsonc`.

Choose **Home > By device > Scene shortcuts** to bind a specific scene by ID. The binding follows the scene through picker reordering. In **Scenes**, [fixed tiles](../../modules/page_config/README.md#scene-picker) use the same IDs. Numbered tiles follow list order. In **Keypad**, move navigation commands among the nine circles. Choose **Back on puck** for Done to return to the previous page. **Player Home** sends a key to the current player. **Edit JSON** also controls [placement and sizes](../../modules/page_config/README.md#player-keypad) in `pages/keypad.jsonc`.

On the room page, choose **Edit buttons** beside the dial. Try **Home > By device > Denon > Dynamic Compression > Medium**. Enter an optional label such as `Quiet` and choose **Bind to > Right**. Or start at **Right** to see only actions that fit there. The center only accepts playback controls.

- Pick **Choose on tap** under **Dynamic Compression** to save one **DRC** button. Tap it to see the current level, turn or drag to scroll and tap a level to send it. **Back** leaves the receiver alone. Input, decoder or format changes close the list. The same binding uses `"choose": true` in place of `"value"` in `pages/home.jsonc`.
- Selecting a position edits that button in the draft. **Move to** swaps both complete bindings. **Clear button** removes an optional tap. To replace the last Scenes exit, move it first.
- Check the current level or the reason a control is unavailable when you open the picker. A disconnected receiver keeps its buttons. Player controls follow the active source. An IR catalog button only logs a preview.
- **Edit JSON** and **Show form** edit the same draft. **Preview draft** shows Home, Favorites, Scenes, Handsets, Viewer, Keypad, Settings and Network without controlling equipment. Use [Handsets](../../docs/full-remotes.md#change-the-picker) to swap remotes or split the dial between two devices. **Home > Full remote** can open one handset directly. [Scenes](../../modules/page_config/README.md#scene-picker) supports movable tiles and navigation bars. [Modes](../../modules/page_config/README.md#special-modes) edits other profiles outside the room preview. **Cancel** discards the draft. Use **Restore defaults > Home** for just the entry page or choose another page, menu or shortcut list. **All pages and shortcuts** replaces the entire layout in the draft. Scene definitions and pairings stay in place. Choose **Show form** first for a partial reset from the JSON editor.
- Open **Shortcuts > Add shortcut** to [assign a key](../../docs/keyboard-shortcuts.md#assign-a-shortcut). Use **Choose manually** on a phone or **Listen** followed by **Use PC keys**. Review the action and tap **Save shortcut**. Hold Ctrl with **Use PC keys** active to see assignments. Restoring factory pages clears shortcuts and keeps device pairings.
- **Apply buttons** writes the changed files in `pc_usb/pages/` and refreshes the live dial. If someone changes the buttons, scene definitions or device assignments during an edit, cancel and reopen the draft. After an external file edit, [reload settings](#edit-the-usb-settings) first.

### Watch the room

Media Puck follows saved connections automatically. **Pause updates** stops polling and disconnects the remotes. Select **Refresh** to retry after a device comes online or credentials change. Each device gets up to three attempts. Readings expire after 30 seconds. Unreachable equipment has unknown power. A remote key sends one command. Scene setters have their own shorter feedback window and retry limit.

**After a Wi-Fi loss**, reconnect to the home network and choose **Resume updates** in the local dashboard. Local pages and Settings still work offline. A command already sent may have taken effect. Check the new readings before pressing a button again. The puck discards old taps and queued turns, even when the same readings return. To continue a blocked shutdown, choose **Scenes > Retry off**. This starts a new check of both outlets. To reopen [LAN Webmin](#share-on-the-home-wi-fi), start sharing again.

The live dial shows the incoming codec, conventional channel count (such as 5.1), sample rate and HDMI input format when reported. The receiver card lists the exact input channels and listening mode separately. It shows the resolution and dynamic range for each HDMI direction when available. If diagnostics drop out, the main zone can still update. An expired reading, a missing receiver and a receiver in standby have distinct displays.

### Record receiver readings

With room updates running, open **Denon receiver > Record receiver readings** in Webmin and choose **Start**. The recorder waits up to ten minutes for the next fresh reading with the main zone on. By default it uses only the normal receiver checks. The [optional HEOS comparison](#compare-heos-playback) opens a second read-only connection. Neither mode records audio or changes any controls.

While watching the Denon INFO screen, note the input and try one manual change, such as mute. The recorder keeps up to one minute of readings. Failed checks appear as unavailable. Recording stops early if the receiver enters standby, room updates pause or the receiver reaches its retry limit. Choose **Finish now** to stop sooner.

- **Download P4 review** gives you a standalone HTML file. Open it to step through the dial readings and save INFO screen notes. A separate emulated P4 renders the review with factory settings while the live dial keeps running.
- **Save JSONL** downloads `receiver.local.jsonl` for [native replay](../../README.md#record-a-receiver-check). Keep both downloads private. Custom inputs become labels like `Input 1`, but factory source names, formats, listening mode, mute and volume can still appear.

The recording stays in memory for the session that started it. Download before signing out, replacing or forgetting the receiver, or closing Media Puck. Choose **Discard** to clear it and start another check.

### Compare HEOS playback

1. With the [optional HEOS reader](../../modules/heos/README.md#setup-and-offline-checks) installed, open **Denon receiver > Record receiver readings**. Check **Compare HEOS playback** and choose **Start**. Once the main zone reports On, the recorder looks for exactly one HEOS player reporting the saved Denon IP. If the player is missing, ambiguous or disconnects, normal receiver recording continues.
2. During an existing HEOS session, switch to Bluetooth with the usual remote. Watch the phone while pausing, changing tracks or locking it. Choose **Finish now**, then **Download P4 review**.
3. Step through the readings. **HEOS changes** lists events received between the displayed Denon poll and the next one. Times are seconds from the start of the recording. **Source** is the HEOS source ID. **Media** starts at 0 and advances when HEOS reports new media. A Play event can still show the old source ID. Compare the next media report and position with the phone before drawing conclusions.

The comparison stays separate from dial controls and the Phone clock. **Save JSONL** includes the same events under `heos` on each receiver row. Track titles, artists, HEOS player names, player IDs and addresses stay out of the export. The check applies to one recording. Finish, discard or pause room updates to stop it.

### Review Denon readings on the emulated P4

For a short [native receiver recording](../../README.md#record-a-receiver-check), use the [live build tools](#install-and-check) from the repo root. Try the synthetic example first.

```powershell
.\desktop\room_pc\.venv\Scripts\python.exe -B -m desktop.room_pc.emulator.denon_review denon.example.jsonl build\sample-review.html
```

Open `build\sample-review.html` in a current browser. Reading 3 has stereo PCM. Selecting BD clears the old signal at reading 5. Reading 6 shows Dolby Digital 5.1 with HDR10 in and SDR out. Reading 9 switches to PCM 2.0 with the same Dolby Surround listening mode. Neither range is reported anymore. Reading 10 loses the receiver. These are simulated examples.

For your own session, substitute `receiver.local.jsonl` and choose a new HTML filename under `build`. The tool uses the native replay parser and a separate instance of the live P4 firmware with factory defaults. It captures the 466 x 466 panel at each completed read. The timeline steps between samples. It does not simulate network delays between them or reopen your live room, settings or connections. Standby hides the last source and level.

Use **INFO screen notes** to flag differences at a particular reading. **Save notes** downloads only the marked readings, including the elapsed time, read duration and note. Closing the tab discards unsaved notes. Keep reports and notes private.

## Choose remote layouts

Open **Remote layouts** to select the receiver, TV, Blu-ray or Shield handset. On handsets with app shortcuts, **Hide app buttons like Netflix** starts checked. Clear it to show those keys on the puck and in Webmin. Tap an illustrated key to see its assignment and edit it. Preview taps send no commands. [Undo button edit](../../docs/full-remotes.md#undo-a-button-edit) restores one saved assignment and its IR backup while leaving other edits intact. Choose **IP only**, **IP first, IR backup** or **IR only** for each handset.

- On any handset in either IP mode, open **Assignment**. Choose **TV inputs** to [select an LG port](../../docs/full-remotes.md#select-an-lg-tv-input) or **Receiver inputs** to [select a Denon source](../../docs/full-remotes.md#select-a-denon-input). You can also [control Denon volume or mute](../../docs/full-remotes.md#use-the-denon-for-volume) or [set compression](../../docs/full-remotes.md#set-denon-compression) with **Denon DRC**. The editor shows the current compression level or restriction.
- The [Denon menu keys](../../docs/full-remotes.md#denon-menu-keys) work directly over IP. Assign **Open Setup** and **Close Setup** to separate keys if desired.
- On the LG layout, open **Assignment > More keys** for [TV wheel, CC and playback controls](../../docs/full-remotes.md#assign-an-lg-wheel-or-tv-key). For example, assign the channel rocker to the two TV wheel directions while keeping the puck knob for scrolling the drawing.
- For the Shield, try [assigning a shortcut](../../docs/full-remotes.md#assign-a-shield-shortcut) to **Programmable menu**. Choose **Android Menu**, **Android Settings**, **Toggle captions** or a separate playback or skip key. This changes the puck and Webmin only.
- For IR, select a Home Assistant transmitter. Use [Read IR keys](../../docs/full-remotes.md#read-installed-ir-keys) to pick installed device and command names on a `puck_ir` emitter, or enter names manually. See [control method](../../docs/full-remotes.md#control-method) for examples.

**Use defaults** selects the Denon, LG C6H and Shield layouts and clears button overrides. Choose **Save layouts** to apply. A changed selection or binding restarts the emulated dial. Your pairings and Webmin session stay in place.

On the round Home screen for any scene, tap [**Full remote**](../../docs/full-remotes.md#scene-remote-picker) and choose a quadrant. Turn the knob or drag to scroll. Tap **1x** to zoom. [Swap Back and zoom](../../docs/full-remotes.md#move-the-viewer-controls) under **Edit buttons > Handsets > Viewer buttons** or edit `pages/handset.jsonc`. In **Remote layouts**, adjust **Smallest button at 1x (px)** to change how many keys fit on the round screen. The [default](../../docs/full-remotes.md#scrolling-zoom-and-feedback) is 58 px. **Back** on the remote or in the center of the picker returns to the scene without reselecting it.

Tap the handset icon on an equipment card or open [**Full remotes**](../../docs/full-remotes.md#using-the-remote) to send live presses. A plus on the icon opens the layout picker. The Blu-ray card appears once you choose a handset. Pinch or tap **Fit** to zoom up to 2x. Drag to pan or use the mouse wheel to scroll. The dial and Webmin [share the view](../../docs/full-remotes.md#remembering-a-view) for each handset, including after a restart. Release on the same key to send once. The outline and overlay show the key and transport. A lost response never causes the same press to be repeated over IR.

The [layout guide](../../docs/full-remotes.md#choose-a-handset) covers `pc_usb/room.jsonc`, the live files and templates under `pc_usb/remotes/`, and adding a private layout. Each profile uses a self-contained `face.svg`. Private photos are only used to trace outlines. To [repair one stock handset](../../docs/full-remotes.md#repair-one-handset), check **Restore factory drawing and button map**, preview it and choose **Save layouts**. This preserves your assignments. For a private layout, check its digest, dimensions and matching profile revision. The emulated P4 can reopen its last installed remotes after a failed file edit if the room's remote settings still match.

## Edit the USB settings

In the browser opened by the Media Puck shortcut, choose **USB settings > Open folder**. The folder is `pc_usb` at the root of your checkout. Git ignores it. The first launch imports your previous four PC settings files if present. After that, the live files here are the working copies. Reloading the browser alone does not restart the host.

1. Edit any live file with a text editor. Use UTF-8 JSON with `//` or `/* ... */` comments and no trailing commas.
2. Choose **Reload settings** in that browser. This takes the place of ejecting the USB drive. Changes to related files are checked together.
3. To reset one section, copy its read-only template over the matching live file. The next reload makes the live copy writable again and repairs missing or edited templates. The Home Assistant template follows the current switch roles.

| Working copy | Template | Contents |
| --- | --- | --- |
| `display.jsonc` | `display.template.jsonc` | Theme, fonts, timers, format visibility and `remote_min_button_px` |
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

The Windows profile at `%LOCALAPPDATA%\MediaPuck` holds `room.local.json` (pairings, protected credentials and a backup of the Home Assistant links), `webmin.local.json` (password verifier), `remote-views.local.json` (last zoom and position per handset) and the HTTPS identity. Keep that folder private. The old plain wheel files there are no longer read after migration. The [standalone P4 simulator](../firmware/README.md) remains available separately.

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

### Check dial redraws

Run `cmake --build build --config Release --target live_display` and `ctest --test-dir build -C Release -R live_display --output-on-failure`. The [test](../../tests/desktop/live_display.cpp) counts LVGL refresh requests and completed full-screen flushes. It compares RGB565 pixels and Webmin commands on the same steps, including a held press when two pairing results look identical.

The [live dial](../../modules/live_room/dial.cpp) keeps the last Webmin drawing commands and always updates its tap targets. A change to an invisible device ID alone needs no repaint. Physical touches still update the display between requests. An open [handset](../../docs/full-remotes.md#drag-measurements) tracks its own outline and feedback.

Each cell shows the median and 95th percentile in emulated milliseconds over 20 unchanged requests per page. ESP-EMU 1.5.0 ran the factory configuration with empty equipment readings. The merged images have SHA-256 prefixes `c1db0cbcdc16` and `9f2376e7100b`. The [host](../firmware/emulator/live.mjs) sampled `chip.emulated_us()` before the request and after the UART reply, excluding the fixed 80 ms scanout allowance. These timings do not predict panel latency on the board.

| Page | Before | After |
| --- | ---: | ---: |
| Home | 147.0 / 147.0 | 8.4 / 8.5 |
| Settings | 33.0 / 33.0 | 8.5 / 8.5 |
| Remote picker | 37.0 / 37.0 | 4.0 / 4.0 |
| Shield 2019 | 4.0 / 4.0 | 4.0 / 4.0 |
| Denon RC-1262 | 4.0 / 4.0 | 4.0 / 4.0 |

To repeat, use an isolated emulator with the factory wheel and remote pack. Send `{"readings":{}}` directly over its input pipe. A normal dashboard poll can skip this request entirely. Start each handset at the top at 1x with app keys hidden. Time the first open separately, then use `touch 233 270 233 190` and a three-detent turn, returning to the top between inputs.

| Page | First open | 80 px swipe | Three detents |
| --- | ---: | ---: | ---: |
| Settings | 32.5 | 33.0 | 33.0 |
| Shield 2019 | 182.5 | 136.5 | 136.5 |
| Denon RC-1262 | 311.4 | 185.5 | 186.0 |

The second table gives emulated milliseconds for one first open and median gesture times on the updated image. The first open includes loading the artwork on each handset. Both images redrew all the artwork on a scroll. See [the later measurements with cached rows](../../docs/full-remotes.md#drawing-moving-handsets). Across all 165 steps, including reverse gestures and emulated touch input, both builds produced identical panel pixels and Webmin commands.
