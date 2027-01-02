# Full equipment remotes

The [offline library](../modules/image_remote/README.md) has six illustrated layouts for four kinds of equipment. Build `remote_gallery` and open `build/remotes.html` to inspect the keys. The [profile reader](../rust/app/config/src/handsets.rs) and gallery work independently of the puck. In the [standalone emulator](#standalone-emulator), edit the files through **USB settings** on the local panel. Webmin includes a [Webmin layout editor](#choose-a-handset). Open **Full remote** on the [round display](#scene-remote-picker) for any scene, or use the equipment cards in Webmin.

## Choose a handset

In [Webmin](live-room.md#connect-the-room), unlock setup and open **Remote layouts**. Choose the equipment. If it has no saved handset and only one layout matches, the picker selects it with **IP only**. With multiple matches, choose the handset yourself. Choose **None** to leave the device without a remote. Scroll the picture and tap a key to edit it. The highlighted outline and the Button list select the same region. Choose a handset action, [Shield shortcut](#assign-a-shield-shortcut), [LG wheel or TV key](#assign-an-lg-wheel-or-tv-key), [LG input](#select-an-lg-tv-input), [Denon input](#select-a-denon-input), [Denon volume control](#use-the-denon-for-volume) or [Denon compression level](#set-denon-compression). You can also disable the key or choose **Original** to remove the override. No preview tap operates equipment.

Choose [**Roku keypad**](player-navigation.md#roku-navigation-over-ir) to assign the seven player navigation keys to learned IR commands. These assignments control **Keypad** and keyboard navigation. They do not add a pictured handset to **Full remotes**. Saving just the Roku keys leaves the artwork and running dial in place.

Open **Hide buttons** to choose which groups to hide. Check a group to remove its keys from both the drawing and the button list. **Save layouts** applies the change on the dial and in Webmin. Entirely hidden rows close up automatically. A row with any visible key keeps its height. Branding and model text move up to leave a small margin below the last row, even with all keys visible. Hidden keys keep their overrides and learned IR names. Keep at least one key visible.

In `room.jsonc`, set `"hide_tags": ["app_shortcut", "voice"]` in a handset selection to hide either group. Omitting the setting hides only app shortcuts. Use `"hide_tags": []` to show all keys. See the [authoring quick reference](../modules/image_remote/AUTHORING.md) for all tags and profile fields.

**Save layouts** writes the selections to `room.jsonc` on the settings volume. A changed pack restarts the emulated dial while Webmin stays open. **Cancel** discards the draft. **Use defaults**, then **Save layouts**, selects the three factory handsets, clears overrides and turns off Roku navigation. Existing room files without `remotes` start with no selections. The defaults leave Disc unset until you choose a player. Choose the UB420 or UB450 by its model number. The confirmed TV is the 83-inch LG C6H. Check its regional buttons against the US MR26GA illustration.

For direct edits, open the [puck volume](#handsets-on-the-p4-usb-drive). In `remotes/<id>/`, edit `profile.jsonc` or add a [vector drawing from a trace](../modules/image_remote/README.md#trace-a-real-handset). The image and profile must agree on dimensions and SHA-256. A conflicting edit to `room.jsonc` blocks a Webmin save until reload.

### Undo a button edit

In **Remote layouts**, the **Button** list marks unsaved assignments and IR commands with **(edited)**. Select a marked button to see what **Undo button edit** will restore. Undo brings back both the action and its IR command from when you opened the editor. Other edits stay in place.

For example, changing Play to a receiver input clears its IR backup. Undo restores Play and the saved command, even if the emitter no longer lists that name. If you changed the IR puck or device name, select the saved pair first. Both fields apply to every button on that handset.

**Original** selects the action from the layout file. **Undo button edit** can bring back a custom assignment. A different handset or revision starts from its own original buttons. **Save layouts** makes your choices the starting point for the next edit. **Cancel** discards all unsaved changes.

### Repair one handset

In Webmin, open **Remote layouts** and choose the equipment and handset. A damaged stock layout appears as **Needs repair**. For any edited or damaged stock layout, check **Restore factory drawing and button map**. Review the factory preview, choose **Save layouts** and confirm. Uncheck the box to undo the preview or choose **Cancel** to leave the files alone.

This replaces `face.svg` and `profile.jsonc` for the checked layouts. Copy those files elsewhere first if you want to keep your edits. The room's button overrides, IP and IR choices, other handsets, private folders and pairing records stay in place. If a custom assignment refers to a button the original layout lacks, resolve that assignment before restoring. A file changed during preview requires reopening the editor. **Use defaults** resets the room's selections and overrides separately.

The P4 keeps the [approved pack in flash](#storage-and-rendering). An incomplete or mismatched edit leaves that pack active. Keep a backup of private layouts. Only factory models have embedded originals.


## Using the remote

In Webmin, tap the handset icon on the Denon, LG, Shield or Blu-ray card. A plus on the icon opens **Room tools > Remote layouts** for equipment without a handset. Choose the Blu-ray layout there to add its card. **Full remotes** also opens the viewer and lets you switch handsets from the list at the top.

Drag or use the mouse wheel to scroll. The bar on the right shows your position. Pinch to zoom, or tap **Fit** to cycle through **1.5x**, **2x** and **Fit**. When enlarged, drag in any direction. Switch handsets or choose **Close** and reopen to return to the same spot. Each handset keeps its own view across Webmin reloads and puck restarts.

A button lights on contact. Release on the same button to send one press. A brief overlay and the firmware log report **API sent**, **IR sent**, an uncertain reply or the reason the key is unavailable. Sent means the client submitted one press or Home Assistant accepted the request. It does not confirm that the equipment reacted.

The [Webmin viewer](../modules/local_admin/room/remote_view.js) loads the installed SVGs once per revision through the authenticated room API. Polls carry the available equipment names, revision and saved views. A tap sends the original image coordinates, layout revision and the frame version from the start of the press. The [firmware](../rust/app/controller/src/live/panel.rs) checks the polygon and selects one route. The editor and offline gallery remain previews. The settings below apply to the full remotes. The scene worker, dial and keyboard shortcuts keep their own controls.

### Control method

Choose the handset first in **Remote layouts**, then set **Control** for that piece of equipment.

| Choice | JSON mode | What a tap does |
| --- | --- | --- |
| IP only | `ip_only` | Use an equivalent direct API key on the connected device. This is the default. |
| IP first, IR backup | `ip_first` | Use IP for a supported connected key. If no API is available before sending, try its named IR assignment. |
| IR only | `ir_only` | Use only the named IR assignment on the selected emitter. |

On either Panasonic layout, the [player keypad and keyboard](player-navigation.md#blu-ray-navigation-over-ir) reuse the IR commands on the original arrows, OK, Return and Home. To map one, keep its navigation assignment and set **IR command**. Choosing **Learned IR key** replaces the navigation action and makes that key specific to the handset.

Home, Favorites, the keypad and keyboard shortcuts can also reuse [Play, Pause and the two Skip buttons](player-navigation.md#blu-ray-playback-and-chapter-keys). Keep **Original** and set **IR command** on each one you want to share.

**Remote changed** means the puck canceled the press. Wait for pairing to finish and check the current app and connection before tapping again. An assigned IR backup can still work when the device was already offline. For keys targeting the Shield, an app switch, sleep or reconnect during a press cancels it even when the same app comes back. This check also applies when the key would use IR.

For either IR mode, choose **Find IR pucks** and select a Home Assistant entity. Each handset can use a different transmitter. [Read installed IR keys](#read-installed-ir-keys) on an ESPHome emitter or enter the exact **Device name** by hand. Tap a button and choose or type its **IR command**. For a custom key with no API equivalent, first choose **Learned IR key** under **Assignment**. Changing an assignment clears its old IR backup. Choose **No IR command** or clear the field to remove a backup.

- For a [learned remote](https://www.home-assistant.io/integrations/broadlink/#sending-commands), pick a `remote.*` entity that supports named IR commands. The picker lists candidates. Other entities in that domain can control players without any IR transmitter.
- For an [ESPHome infrared emitter](https://www.home-assistant.io/integrations/infrared/), select the `infrared.*` emitter and install the optional [puck_ir adapter](../modules/closet_ir/home_assistant/README.md) in Home Assistant. A receiver-only sensor is excluded. The closet Athom uses this path.

Example `remotes` entries in `room.jsonc` for two different emitters follow. Replace the example entity IDs, TV port ID and command names with your own. The SSID, server and token stay in the existing enrollment settings.

```json
{
  "remotes": {
    "tv": {
      "profile": "lg-ai-mr26ga-us",
      "revision": 1,
      "mode": "ip_first",
      "ir": {
        "destination": "remote.living_room",
        "device": "LG",
        "commands": { "home": "Home", "guide": "Guide" }
      }
    },
    "disc": {
      "profile": "panasonic-n2qayb001206",
      "revision": 1,
      "mode": "ip_first",
      "overrides": {
        "tv_input": { "action": { "action": "tv.input", "value": "HDMI3" } }
      },
      "ir": {
        "destination": "infrared.closet",
        "device": "disc",
        "commands": { "play": "play", "pause": "pause" }
      }
    }
  }
}
```

Device and command names are case-sensitive. Use up to 64 letters, digits, spaces, dots, underscores or hyphens. The key on the left in `commands` is the button ID from the profile. Key labels may differ. `ip_only` ignores saved IR settings. The gallery does not guess IR codes. Power, Quick Select, level, mute, compression, input controls, LG wheel steps, TV CC and the Shield captions toggle have no IR bypass. Receiver input, mute, volume and compression use the existing Denon checks. In this example the UB420 layout sends Play and Pause to the closet emitter. Its TV input button selects HDMI3 directly on the LG.

### Read installed IR keys

In Webmin, open **Remote layouts**, choose **IR only** or **IP first, IR backup** and select an `infrared.*` emitter. With [puck_ir 0.2.1](../modules/closet_ir/home_assistant/README.md#upgrade-from-010) installed, tap **Read IR keys**. This reads the key file for that emitter without sending a command or changing any assignments.

1. Choose **Device name**. This applies to every IR button on the handset.
2. Tap a button on the drawing and choose an **IR command**. Repeat for other buttons. Protected buttons keep IR disabled.
3. Review any **(not listed)** names. These stay intact until you change them. **Type names** switches back to manual entry with your edits in place. Use manual entry for `remote.*` transmitters.
4. Choose **Save layouts**. The room file stores the selected names. The waveforms stay on Home Assistant.

The list shows the Home Assistant version and flags an offline emitter. You can edit names while the emitter is offline. Only a live test can confirm line of sight and the effect on your equipment.

If **Read IR keys** fails, your existing assignments stay in place. Check the reported problem before trying again.

| What Webmin reports | What to check |
| --- | --- |
| Check the Home Assistant token | Verify the saved Home Assistant login. |
| Access denied or the account cannot control the emitter | Check the account's control permission for the selected entity. |
| Home Assistant does not list the ID as an emitter | Check the exact entity ID and select the transmitter. A receiver can only listen. |
| No IR keys configured | Check the [key file and emitter mapping](../modules/closet_ir/home_assistant/README.md#install-an-esphome-emitter) on Home Assistant. |
| Check the device and key names | Check every name in that file. Each needs 1 to 64 ASCII letters, digits, spaces, dots, underscores or hyphens. Remove leading and trailing spaces. One invalid name prevents loading the list. |

After fixing the problem, tap **Read IR keys** again. This check sends no command. Before relying on a new assignment, confirm the physical emitter and observe the result of a single harmless key press on the intended device.

### Set up a Panasonic Blu-ray handset

Choose the layout that matches the labels on the supplied remote. Check the player's remote mode before assigning learned keys. The P4 uses IR for these player commands. Choose **IR only** or **IP first, IR backup**. The latter also lets the UB420's TV Input key [select a reported LG port](#select-an-lg-tv-input). In **IP only**, **Disc keys need IR** means the player buttons are inactive.

| Function | UB420 (N2QAYB001206) | UB450 (N2QAYA000217) |
| --- | --- | --- |
| Home and Return | `home` and `back` | `home` and `back` |
| Disc menus | Separate `top_menu` and `popup_menu` | One `disc_menu` |
| Closed caption setup | `cc` | `cc` |
| Chapter skip | `previous` and `next` | `previous` and `next` |

Keep Home, Return and the disc menus separate. Verify CC on the player and check disc subtitles independently. If a chapter skip reports **Uncertain**, check the chapter before pressing again. Selecting the Blu-ray input on the receiver supplies no evidence about player power or playback.

Power and Open / Close start disabled. To use the tray manually, select **Open / Close**, choose **Learned IR key** and assign a verified command. If a room file reassigns that position to a different player action, the puck ignores any leftover tray command. It cannot identify the effect of a waveform assigned to a different button.

The [Panasonic replay](../tests/standalone/check_panasonic.mjs) uses both layouts and local Denon and Home Assistant peers. Run the standalone suite with `--case panasonic`. Confirm physical effects on the actual player separately.

### Select an LG TV input

You can select a port on the paired LG from any handset, even with no LG layout selected. Turn the TV on and open **Remote layouts** in Webmin.

1. Choose a handset and select **IP only** or **IP first, IR backup**. Use the latter for [a Panasonic player with learned IR commands](#control-method).
2. Tap the key to assign. Try **TV input** on the UB420 or **Custom key (heart)** on the LG C6H.
3. Under **Assignment > TV inputs**, choose the port carrying the receiver. Choose **Save layouts**. To remove the override later, choose **Original** for that button and save again.

This changes the puck and Webmin only. A tap leaves the physical remote's programming alone and does not start a scene. In **IR only** mode the assignment stays saved and inactive.

The list uses the connected TV's external inputs. For example, **LG HDMI3 - Receiver** identifies port `HDMI3` even if two ports share the same label. Use this same ID in a [scene check](json-controls.md#check-the-lg-input) to wait for the port without switching it. Reopen the editor to refresh the list. If the TV is off or stops listing that ID, the assignment stays saved. It cannot send until that port is available again.

For a direct edit, merge the following into `remotes.tv` in `room.jsonc`. Use the exact port ID from your TV. This example assumes the MR26GA layout.

```json
{
  "overrides": {
    "heart": { "action": { "action": "tv.input", "value": "HDMI3" } }
  }
}
```

A tap checks the current TV input. **Already set** skips the write. Otherwise the puck requests the port once and waits up to three seconds for webOS to report it. You can still turn the dial on Home to adjust Denon volume during that wait.

- **Confirmed** (log entry **API confirmed**) means the TV reported the requested port. An acknowledgement alone leaves the request pending.
- **Request refused** (**API refused**) means the TV explicitly rejected this request. The wait ends immediately.
- **Check device first** (**API uncertain**) means the puck could not verify the change. Check the screen before tapping again.

The puck never retries automatically. These LG input assignments never use IR or issue a Denon command. Check HDMI-CEC behavior in the room.

The stock **Home Hub** key requests the hub. Holding it on the puck does not select an input. To switch ports directly, assign a reported input. The wheel center sends OK, the ring sends directions and turning the puck scrolls the drawing. The pictured **Back** sends a TV key. The fixed **Close** exits the drawing locally. The puck does not emulate the microphone, motion pointer or held-button shortcuts.

**TV volume unavailable** means the puck has no LG volume or mute command, even with the TV connected. Holding Volume Down does not send mute. If your audio goes through the Denon, [assign its volume controls](#use-the-denon-for-volume) to the rocker and choose a spare button for mute. Changing the puck layout leaves the LG handset and the TV's own heart shortcut unchanged.

### Assign an LG wheel or TV key

Open **Remote layouts > LG TV** and choose either IP mode. Select a pictured button and open **Assignment > More keys**. On the C6H layout, try **TV wheel up** and **TV wheel down** on the two ends of the channel rocker. Select **Save layouts**. Choose **Original** on either button to restore just that end.

| Assignment | JSON key | What a tap sends |
| --- | --- | --- |
| TV wheel up, TV wheel down | `wheel_up`, `wheel_down` | One vertical [webOS scroll request](https://github.com/home-assistant-libs/aiowebostv/blob/main/aiowebostv/webos_client.py) over IP. Turning the puck or scrolling Webmin still moves the drawing. |
| TV CC button | `tv_cc` | One [CC key](https://github.com/home-assistant-libs/aiowebostv/blob/main/aiowebostv/buttons.py) to the TV over IP. The TV may open a menu, toggle captions or ignore it. Use the player for subtitles drawn by a Shield or disc app. |
| TV Home Hub | `home_hub` | Request Home Hub. On the MR23GN this is an optional IP assignment for the Input button. Choose a reported TV input to go directly to a port. |
| TV Info, TV Exit | `info`, `exit` | A key on the LG. The fixed Close control dismisses the remote locally. |
| TV Play, TV Pause, TV Stop, TV Rewind, TV Fast forward | `play`, `pause`, `stop`, `rewind`, `forward` | One playback key addressed to the TV. Check how each app handles it. |

**TV colors and numbers** offers `red`, `green`, `yellow`, `blue` and digits `0` through `9`. On layouts that already have these buttons, find them under **Handset keys**. The **TV inputs** group uses the paired TV's reported ports.

For the C6H, merge these entries into `remotes.tv.overrides` in `room.jsonc` to use the channel rocker for scrolling and the heart for TV captions. Remove any old IR commands for the buttons you change.

```json
{
  "channel_up": { "action": { "action": "remote.key", "key": "wheel_up" } },
  "channel_down": { "action": { "action": "remote.key", "key": "wheel_down" } },
  "heart": { "action": { "action": "remote.key", "key": "tv_cc" } }
}
```

The room checks the TV's latest power, app and input report before sending a TV key. If the input changes during a tap, **Remote changed** cancels the press. **API sent** means the library submitted the key. The [LG replay](../tests/standalone/check_lg.mjs) checks the webOS packets for both scroll directions, all four arrows, OK, Back, Home Hub, CC, Info, Exit and five playback keys. It uses temporary assignments on the shortcut strip. Run the standalone suite with `--case lg` to repeat it. Check wheel direction, step size and CC behavior on the installed TV.

### Assign a Shield shortcut

Open **Remote layouts > NVIDIA Shield** in Webmin and choose either IP mode. Tap the pictured **Programmable menu** button, pick an **Assignment** and choose **Save layouts**. The same assignments work on other Shield buttons. Choose **Original** and save to undo one change. The puck leaves the physical remote's [programmable shortcut](https://support-shield.nvidia.com/android-tv-release-notes/8.2/) alone. The pictured Menu button starts unassigned.

| Assignment | JSON key | What a tap requests |
| --- | --- | --- |
| Android Menu | `app_menu` | Send the [Menu key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_MENU) to the current app. Some apps ignore it. |
| Android Settings | `settings` | Send the [Settings key](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_SETTINGS). This can work before the player reports an app. |
| Toggle captions | `captions_toggle` | Send one [captions toggle](https://developer.android.com/reference/android/view/KeyEvent#KEYCODE_CAPTIONS). The puck cannot read the caption state or select a subtitle track. This key requires IP and never falls back to IR. |
| Play, Pause | `play`, `pause` | Send separate media keys. The stock Play / pause key still toggles. |
| Previous, Next | `previous`, `next` | Request the previous or next item. The app decides what to skip. |

For example, to put captions on Menu and skip on the two seek buttons, merge these entries into `remotes.shield.overrides` in `room.jsonc`. Clear any old IR commands for the buttons you change.

```json
{
  "menu": { "action": { "action": "remote.key", "key": "captions_toggle" } },
  "rewind": { "action": { "action": "remote.key", "key": "previous" } },
  "forward": { "action": { "action": "remote.key", "key": "next" } }
}
```

**No app reported** means the Shield is awake and the puck is waiting for the foreground app. Navigation and Android Settings remain available. The puck ignores app and text field reports while the Shield sleeps. After wake, playback needs a fresh app report and typing needs a fresh text field.

**Remote changed** cancels a press when the app or connection changes before delivery. Check the screen before tapping again. The equipment log shows both the pictured button and its assignment, for example `shield / menu -> captions_toggle - API sent`. These seven shortcuts address the paired Shield directly, even when the Denon is on a different input. Check how each app responds before relying on a shortcut.

### Select a Denon input

To switch to Blu-ray without running a scene, open **Remote layouts** and choose any handset. Use **IP only** or **IP first, IR backup**. On the LG C6H layout, for example, tap the heart and choose **Assignment > Receiver inputs > Denon Blu-ray (BD)**. Choose **Save layouts**. To undo this change, select **Original** for the same button and save again.

The picker uses the 12 source codes on the stock Denon remote. You can save one while the receiver is off. Check which input your player is connected to. The name printed on the remote can differ from your receiver's custom label.

For the same assignment over USB, merge this entry into `remotes.tv.overrides` in `room.jsonc`.

```json
{
  "heart": { "action": { "action": "receiver.input", "value": "BD" } }
}
```

A tap addresses only the Denon main zone. The receiver must be on. **Already set** skips a write when the current reading matches. A changed source before delivery cancels the press. **API sent** means the receiver acknowledged the request. If you see **API uncertain**, check the receiver before tapping again. The puck never repeats the request or sends IR for this assignment. In **IR only** mode it stays saved and inactive.

### Use the Denon for volume

In Webmin, set [Denon receiver > Volume limit](live-room.md#use-the-dial). Open **Remote layouts** and choose **NVIDIA Shield**, the LG TV or the Blu-ray player. Use **IP only** or **IP first, IR backup**. Choose the latter for a Panasonic player whose other buttons need IR.

1. Select **Volume up** in the picture or the Button list. Under **Assignment**, choose **Denon volume up**.
2. Assign **Denon volume down** to the other end. For mute, you can assign **Denon toggle mute** to a spare key such as the Shield's **Programmable menu**.
3. Choose **Save layouts**. To undo one assignment, choose **Original** for that button and save again.

Each tap targets the linked Denon main zone directly, even if the player is asleep. The receiver uses the same 0.5 dB step, volume ceiling, mute checks and readback as the dial. These assignments never use IR. In **IR only** mode, a saved receiver assignment stays inactive. Other buttons keep their own targets. Power and Quick Select remain unavailable on the stock layouts.

For a direct edit, merge these `overrides` into `remotes.shield` in `room.jsonc`. Keep any other button assignments in the same object.

```json
{
  "overrides": {
    "volume_up": { "action": { "action": "receiver.volume", "key": "volume_up" } },
    "volume_down": { "action": { "action": "receiver.volume", "key": "volume_down" } },
    "menu": { "action": { "action": "receiver.volume", "key": "mute" } }
  }
}
```

### Set Denon compression

For quieter listening, you could assign **Denon DRC - Medium** to the LG heart button and **Denon DRC - Off** to a spare key on another remote. These change Dynamic Compression on the Denon. They leave the input, scene, master volume and Audyssey Dynamic Volume alone.

1. Open **Remote layouts** and choose any handset in **IP only** or **IP first, IR backup**.
2. Tap the key in the preview. Under **Assignment**, pick **Denon DRC** with Off, Low, Medium, High or Auto. The hint shows the receiver's reported level or the current restriction. You can save a level while the receiver is off.
3. Choose **Save layouts**. To undo one binding, select **Original** for that key and save again.

For a direct edit, merge this example into `remotes.tv.overrides` in `room.jsonc` for the MR26GA.

```json
{
  "heart": { "action": { "action": "receiver.compression", "value": "medium" } }
}
```

A tap uses the same [receiver control](../rust/app/room/src/manual.rs) as the Home buttons. The puck checks the current audio format before acting. For example, PCM blocks changes, DTS blocks Auto, and Dolby requires Loudness Management. A saved level alone cannot establish support. IR cannot make these checks, so the assignment stays inactive in **IR only** mode.

**Already set** skips the write. **API confirmed** means the receiver reported the target on the same input, listening mode and codec, even if the HTTP acknowledgement was lost. **API sent** or **API uncertain** means the write is unconfirmed. Follow **Equipment log** for the outcome. Before a retry the worker reads again. A changed source cancels the request, and `scene_worker.max_attempts` bounds the total writes.

### Scene remote picker

All scenes share Home. Tap **Full remote** beside mute to open the [factory picker](../src/defaults/pages/handsets.json). Each tile stays in its assigned position even if one layout is missing.

| Position | Equipment |
| --- | --- |
| Upper left | Denon receiver |
| Upper right | LG TV |
| Lower left | Blu-ray player |
| Lower right | NVIDIA Shield |

The picker uses `room.jsonc` handset assignments. Configure them in [Remote layouts](#choose-a-handset). An unassigned quadrant shows **Not set**. A configured handset remains browsable even if its equipment is offline. With no assignments the launcher is hidden.

Turn the knob or drag the picture to scroll. Tap **1x** to cycle through **1.5x**, **2x** and **1x**. The dial and Webmin share the last position and zoom for each handset. Scroll a key toward the center if the bezel obscures it. Tap a key once and release inside its outline. The knob only scrolls in this view.

A saved position belongs to the exact drawing. Replacing the artwork or loading an older position without an image digest opens the [default view](../rust/app/controller/src/live/panel/positions.rs). Scroll or zoom once to save a position for that drawing.

Tap **Close** in the handset header or **Back** in the middle of the picker to return directly to the current scene. Opening a remote or going back sends no equipment command. The scene keeps running in the background. LG Home, for example, goes to the TV even in a Blu-ray scene.

#### Change the picker

In Webmin choose **Edit buttons > Handsets**. Selecting an occupied role swaps the two tiles. For a two-way split, put LG at the upper left and Shield at the upper right, set both lower tiles to **Hidden**, then choose **Split left / right**. Check **Preview draft** on the live dial before applying. **Reset angles** restores the four quarters. **Restore defaults > Handsets** resets just the picker.

For a file edit, change `pages/handsets.jsonc` on USB. Each tile takes a `handset.open` action or `"none"`. Use each of `receiver`, `tv`, `disc` and `shield` at most once. Labels and icons follow the role in `roles`. Icon names are `volume`, `image`, `video` and `play`. Use the same [angles and radii as Scenes](../modules/page_config/README.md#scene-picker). Hidden tiles release their space. Keep `page.back` in the center. `pages/remote.jsonc` belongs to the separate Bluetooth remote.

#### Move the viewer controls

In **Edit buttons > Handsets**, choose **Cycle zoom** for **Left** under **Viewer buttons**. Close moves to the right. Use **Preview draft > Viewer** to check both buttons, the title, scroll track and feedback area. The preview uses sample text and leaves the handset artwork out. Apply the change to use it on all full remotes. **Restore defaults > Viewer** resets just these controls. **Handsets** resets the picker separately.

For a file edit use `pages/handset.jsonc` on USB. The [factory page](../src/defaults/pages/handset.json) puts Close on the left. To swap sides, change these two fields.

```json
{
  "left": { "action": "handset.zoom" },
  "right": { "action": "page.back" }
}
```

- `regions.header_height` is measured from the top of the screen. Keep both buttons and `readouts.title` in that band. Set the title to `false` to hide it. `captions.back` sets the exit label.
- Rectangles use `center: [x, y]` from the dial center and `size: [width, height]` in even pixels. Right and down are positive. Keep `feedback` and `track` below the header and apart. To mirror the factory track to the left edge, set its center to `[-214, 0]`.
- Swapping controls leaves key assignments, [1x size](#scrolling-zoom-and-feedback) and saved views alone. The dial fits the saved position to the new window. The header, scroll strip and any visible message block key taps.

#### Open one remote directly

Choose **Edit buttons > Home > Full remote**. Select **Open picker**, a specific remote or **Hidden**. The launcher owns `regions.full_remote` above the ring. To open Shield directly, replace `full_remote` in [Home](../src/defaults/pages/home.json) with this binding.

```json
{ "action": "handset.open", "role": "shield" }
```

The same binding works in [keyboard shortcuts](keyboard-shortcuts.md#store-the-trigger-beside-the-action). Direct links work even if the picker hides the tile. They require the role to have a handset assigned. Opening the remote restores its last view without pressing a key. Use `{"action":"page.open","page":"handsets"}` to go through the picker again.

#### Bind a remote key to Home or a shortcut

On the live dial you can press one handset key without opening its picture. For example, assign the LG heart to [an HDMI input](#select-an-lg-tv-input) or [a TV command](#assign-an-lg-wheel-or-tv-key) in **Remote layouts** first. Choose **Save layouts**. The factory heart starts unassigned.

- In Webmin choose **Edit buttons > Home > Right**. Pick **LG TV keys** and **Custom key (heart)**. Check the assignment, preview the dial and choose **Apply buttons**. Keep one ring position for Scenes. The center stays available for playback.
- For [Favorites](../modules/page_config/README.md#favorites), choose **Edit buttons > Favorites > Right** and select the same key. All four outer positions are available. The center goes back.
- On the puck choose **Settings > Shortcuts > Add shortcut**. Listen for Ctrl + H or choose it manually if the browser reserves the combination. Scroll to **LG TV keys**, pick the heart, check its assignment and choose **Save shortcut**. The same menu works on the Webmin dial.

For a file edit, use this value for `right` in `pages/home.jsonc` or `pages/favorites.jsonc`. You can also use it for `bind` in a [keyboard shortcut](keyboard-shortcuts.md#store-the-trigger-beside-the-action).

```json
{ "action": "handset.press", "role": "tv", "button": "heart" }
```

Use `receiver`, `tv`, `disc` or `shield` and the button's `id` from the installed `profile.jsonc`. Both bindings follow the current assignment for that ID, including after changing profiles. Scrolling, zooming or moving the picture has no effect. A missing remote, hidden app button or disabled key leaves the binding in place and reports the problem without sending anything.

Editing, previewing and saving send nothing. **Using** the binding can send a real command. The [same handler](../rust/app/controller/src/live/panel.rs) as a picture tap checks the [control method](#control-method), connected equipment and volume limit. **IP first, IR backup** can choose a mapped IR command before sending. An uncertain API reply never triggers an IR resend. Check the equipment log for the result. The separate update rehearsal can store these bindings but has no installed handsets to operate.

## The remote database

Use a folder of versioned JSONC profiles and local images, one profile per physical handset variant. An installer can build the device list from the profiles. The library needs no server or database process. Keep three concerns separate.

| Data | Owner | Example |
| --- | --- | --- |
| Face artwork, intrinsic dimensions, printed labels, polygon vertices and default actions | Reusable handset profile | Two separately tappable ends of a volume rocker |
| Device role, profile, control mode, IR destination and overrides | Editable room settings | LG Home uses webOS first and an assigned IR command if disconnected |
| Paired clients, addresses, observed capabilities, IR approvals and private signals | Existing equipment and IR stores | Which actual TV accepts a command |

Each profile uses the **original image coordinates**. See [the profile format](../modules/image_remote/README.md#format) and the [Denon RC-1262](../modules/image_remote/profiles/denon-rc1262/profile.jsonc) for a complete example. `remote.key` names a short press. `receiver.input` names a main-zone input. `tv.input` names a port reported by the paired TV. Each key has an action or an explicit reason it is unavailable.

Use a stable button ID even if its caption is translated. Keep `remote.key` scoped to the bound device. Reuse the [existing typed equipment actions](../modules/page_config/README.md#equipment-buttons) for future settings. Count separately the controls drawn, mapped, supported by an adapter and verified on the actual device.

For example, this part of [room.json](../src/defaults/room.json) would bind the LG heart to the Settings intent. It is an example override, separate from the shipped layout and the TV's own programming.

```json
{
  "remotes": {
    "tv": {
      "profile": "lg-ai-mr26ga-us",
      "revision": 1,
      "overrides": {
        "heart": { "action": { "action": "remote.key", "key": "settings" } }
      }
    }
  }
}
```

Each override replaces the button's `action` or `unavailable` field. For example, `{"unavailable":"Disabled in this room."}` disables the button. It cannot edit geometry or embed a command. The shared [binding reader](../rust/app/policy/src/documents/profile.rs) checks the device and allowed values. The installer checks the button ID against the chosen revision. An explicit `{"action":{"action":"remote.ir"}}` override can give a custom key an IR-only assignment. [Receiver volume and mute](#use-the-denon-for-volume) and [compression](#set-denon-compression) can target the Denon from another handset.

Use `{"action":"remote.open","device":"disc"}` for a proposed page link. A device can have one selected layout and many candidate layouts. Changing a selection invalidates pending presses. Store learned frames using the current private [carrier and timings format](../rust/app/policy/src/bindings.rs) and the existing export redaction. Keep hostnames, tokens, raw command strings and executable expressions out of the shared layout.

### Making a profile

1. Read the handset part number, front and side buttons, region and remote mode. Match by handset, even when two devices share a model name. Record the picture source and reuse terms. Prefer a straight-on photo of the actual handset or a distributable illustration. Keep original private photos outside Git. Use vendor diagrams to cross-check labels.
2. Rotate, crop and remove photo metadata once before tracing. Trace outlines with [Labelme](https://github.com/wkentaro/labelme) or a similar offline polygon tool. Use the [trace importer](../modules/image_remote/README.md#trace-a-real-handset) to import saved JSON by button ID. The importer emits a labeled SVG from the outlines. Only the drawing and the JSONC profile belong in the handset folder. If a tool becomes a build dependency, pin it through [third_party](../third_party/README.md).
3. Validate unique IDs, image dimensions, in-bounds simple polygons with at least three non-collinear vertices, action names and overrides. Reject overlapping interiors. Leave shared boundaries and gaps inert. Tag the image and map as one revision so a changed crop cannot inherit stale hit regions.
4. Preview all outlines and labels over the picture, with sending disabled. Use the existing **Edit buttons** action picker to fill gaps by ID. [Beamhound](../rust/libs/ir-picker/README.md) and [OpenInfrared](ir-catalog.md) help identify signals. A signal match alone cannot identify a photograph or prove its button layout.

## Scrolling, zoom and feedback

The [round panel](../rust/app/controller/src/live/panel.rs) owns the displayed equipment and viewport. The [renderer](../rust/app/panel/src/pages/viewer.rs) draws the installed picture, outline and fixed controls from the same position used for tap coordinates. The [viewport](../rust/app/controller/src/live/panel/viewer.rs) holds the checked polygons for the open picture. The [index](../rust/libs/touch-regions/src/indexed.rs) discards distant keys cheaply. Only the [polygon test](../rust/libs/touch-regions/src/geometry.rs) can select a key. Gaps and exact edges remain inactive. Closing the picture releases its index reference and invalidates its pending press.

To tune all round-screen remotes, open **Remote layouts** in Webmin and adjust **Smallest button at 1x (px)** before choosing **Save layouts**. The same setting is `remote_min_button_px` in `display.jsonc` ([factory value](../src/defaults/display.json) 58, range 1-466). Lower it to see more keys. Raise it for larger targets. A value of 466 always starts at full width.

- Each time a handset opens, the puck measures the shorter side of each button's bounding box, including disabled keys. It centers the picture and reduces its 1x width until the smallest span reaches the target, rounding the width up. A dense layout already at or below the target stays at full width.
- The Shield D-pad's shortest span is 120 of 480 units. At 58 px the handset is 232 px wide at 1x, 348 at 1.5x and 464 at 2x. A pinch in Webmin can also set a zoom between these levels.
- Scrolling stops just beyond the first and last visible buttons. Hiding app shortcuts removes their rows from the range. Visible keys still count when disabled, since tapping them gives feedback.
- The puck leaves room for the header, curved edge and scrollbar. Panning stops on each axis once all the buttons fit. The scroll indicator disappears when all rows fit.
- A drag beyond ten pixels cancels the press. A return to the start, a turn during a press or a lost touch cannot send it later.
- Webmin outlines the key in blue on contact, even for an unpaired device or an unassigned key. The browser uses the installed button polygons. The puck checks the completed gesture and reports the result separately. A second tap while a command is pending gives visual feedback without queuing another command.
- In the round Webmin view, the browser moves the cached picture and scrollbar immediately. Back and zoom stay fixed. A drag sends one swipe on release. The [rim](../modules/local_admin/web/dial_knob.js) and wheel also scroll the picture without changing volume.
- Keep scrolling while a key or swipe is awaiting a reply. Webmin moves the picture locally, then sends only the remaining distance after a matching reply. Wait until scrolling has synced to tap a key. A rejected gesture returns to the confirmed view.
- The separate Full remotes dialog scrolls entirely on your device. One finger uses browser scrolling and momentum. Pinch to zoom or drag with the mouse.

### Remembering a view

The round screen and the **Full remotes** dialog share the zoom relative to their own 1x size and the point on the artwork under the center of the screen. At the edges, each screen stops at its own pan limits. Opening a saved view never writes those adjustments back. Moving the remote on another screen updates an open dialog on its next refresh.

The [firmware](../rust/app/product/src/board/settings.rs) saves views in the private settings on the puck. The emulator persists them with its virtual flash. Views are keyed by equipment, profile ID and layout revision. A different handset starts with its own view. Switching back restores the previous one. Scrolling leaves the editable USB files alone.

### Can we pinch?

**Webmin can.** The [browser viewport](../desktop/remotes/viewport.js) uses [Pointer Events](https://developer.mozilla.org/en-US/docs/Web/API/Pointer_events/Pinch_zoom_gestures). As the distance between fingers changes, the picture point under their midpoint follows them until a scroll limit is reached. A second finger cancels the key. Lifting one finger lets the other pan without starting a new press. The dialog sends the settled view after 250 ms of inactivity or when you leave the handset.

Run `node tests/desktop/remotes/check_viewport.mjs` to replay drags, cancellation, capture loss, a pinch and a return to one finger. In a disposable HTTPS room, also check that a tap at each zoom sends one request, changing the profile under a held press sends none and the outer page stays still.

**Plan for one finger on the puck.** [Waveshare](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) specifies the CST9217. The live build resolved [driver v2.0.0](https://components.espressif.com/components/waveshare/esp_lcd_touch_cst9217/versions/2.0.0/readme). Its [driver](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/9daffb7168b3c093a330da700988a22092294eef/display/touch/esp_lcd_touch_cst9217/esp_lcd_touch_cst9217.c#L32) limits reports to one contact. The [virtual controller](../desktop/firmware/emulator/board.mjs) also reports one. A larger generic touch buffer alone cannot fix that.

Zoom is worth testing even without pinch. On a 1.75-inch, 466-pixel face, a key 36 pixels wide spans about 3.4 mm at 1x and 6.9 mm at 2x. Flag small targets in the outline preview and check them with a fingertip.

Use the zoom button on the puck. In BOARD-02, check whether this panel and its controller firmware actually report two simultaneous moving contacts. Only if demonstrated, verify the board driver and LVGL input path, reproduce the reports in ESP-EMU and repeat the cancellation tests. Keep browser pinch independent of that outcome.

## One action per tap

Resolve the named device and button when the profile is loaded. Recheck availability and the displayed device, profile and viewport revision before sending. Keep routing and permissions outside the artwork.

1. Prefer the existing direct LAN client for a supported action. Use an explicitly assigned, tested [Athom IR button](../modules/closet_ir/README.md#build-a-private-manual-button-pack) for a gap. Preserve the existing role, command provenance and private pack checks when extending IR bindings beyond the four Home positions.
2. Choose **one** transport before dispatch. A timeout can mean the device already acted. Never resend a short key, toggle, skip or volume step over IR after a lost LAN reply. An uncertain result stays visible in the log. Existing absolute goals retain their own feedback and retry policy.
3. Keep the listening ceiling, mute rules, outlet guards and scene interlocks in force. Power, Quick Select and input keys can affect other equipment or volume. Use the safe existing path or explain why the key is unavailable. A raw IR command must never bypass a guard.
4. Keep device-local actions distinct from a room override. For example, a Shield handset volume key can explicitly target the receiver's bounded volume action. Do not infer an IR receiver on the Shield from a handset's ability to operate a TV.

## Denon button coverage

The [RC-1262 profile](../modules/image_remote/profiles/denon-rc1262/profile.jsonc) has 45 regions. An action name in the gallery describes what a key should do. Check the transport separately.

| Keys | Count | Current route |
| --- | ---: | --- |
| Source buttons except USB and Internet Radio | 12 | Main-zone input selection over IP. Check the actual receiver and its input assignments. |
| Volume up, down and mute | 3 | Main-zone IP control with a volume limit. |
| Arrows, Enter, Back, Info and Option | 8 | Direct [Denon menu keys](#denon-menu-keys) over IP or named IR commands. |
| Setup and both page keys | 3 | Original functions need IR. Open Setup and Close Setup can be assigned separately over IP. |
| USB, Internet Radio, previous, play/pause, next and HDMI Out | 6 | Named IR assignment required. Playback and tuning depend on the source. |
| Movie, Music, Game and Pure | 4 | Named IR assignment required. A discrete sound mode may differ from cycling the button. |
| Main, Zone 2, side light, power, Sleep and four Quick Select keys | 9 | Unassigned. The profile stays on the main zone. The side light belongs to the physical handset. Use room power sequencing and avoid preset recalls that can raise the level. |

The RC-1262 blocks IR on ten buttons even if an imported room file assigns a learned command. These are Power, Sleep, Zone 2, Quick Select 1 through 4, Volume Up, Volume Down and Mute. Sleep could shut down the receiver outside the room sequence. Zone 2 has no separate target or volume limit on this layout. The [firmware](../rust/app/policy/src/bindings.rs) marks these buttons for Webmin and checks them again when routing a press. A supported IP reassignment can still work in an IP mode. It cannot fall back to IR. To remove an inactive assignment, restore the original button.

The guard uses the button ID and action. The puck cannot tell what a learned waveform on another button actually does. See the [IR candidate comparison](ir-catalog.md#compare-handset-keys) before learning missing keys. Only assign commands you have checked on the intended equipment.

The [IR routing test](../tests/standalone/check_assistant.mjs) installs explicit overrides on all ten buttons. The [receiver test](../tests/standalone/check_level.mjs) checks the stock layout against a local HTTP peer. Physical button behavior, Zone 2 state and IR range still need a room check.

### Denon menu keys

In either IP mode, the four arrows, Enter, Back, Info and Option go directly to the receiver. That brings the stock RC-1262 to 23 IP assignments out of 45 regions. **Back** on the illustrated handset sends Return to the Denon. The fixed **Close** control at the edge of the screen only closes the remote.

[Denon's command table](https://assets.denon.com/DocumentMaster/UK/AVRX3000_PROTOCOL_1020__V03.pdf#page=26) lists separate commands to open and close Setup. The puck cannot see which menu is on screen. The original Setup toggle keeps its learned IR command, if assigned.

To control Setup over IP, open **Remote layouts**, select the Denon and choose an IP mode. Tap a key, choose **Open Setup**, then assign **Close Setup** to a second key. Choose **Save layouts**. If you add IR backups, use matching open and close commands. A toggle could reverse the intended result.

For example, to use the page keys for Setup, merge these entries into `remotes.receiver.overrides` in `room.jsonc`.

```json
{
  "page_up": { "action": { "action": "remote.key", "key": "setup_open" } },
  "page_down": { "action": { "action": "remote.key", "key": "setup_close" } }
}
```

Watch the TV as you navigate. **API sent** confirms an HTTP response. **API uncertain** means the press may have taken effect. The puck never retries a menu press or follows an uncertain reply with IR. The [emulator tests](../tests/standalone/check_remotes.mjs) check the requests against a local receiver. The command table covers earlier models, so the on-screen results still need checking on the AVR-X3900H.

## Equipment and handset variants

| Device | Identify and map | First control check |
| --- | --- | --- |
| Denon AVR-X3900H | Denon [lists RC-1262](https://www.denon.com/en-us/product/x-series-av-receivers/avr-x3900h/301129-01-00-101.html). Compare the [button diagram](https://manuals.denon.com/AVRX3900H/NA/en/GFNFSYaubbfivv.php) with the actual handset. Include the side light and zone selectors in the inventory. | Start with input IDs, mute and volume through [Denon](../modules/denon/README.md). Treat the backlight as handset-local. Keep Zone 2 separate and prevent Quick Select from bypassing the listening limit. |
| LG TV | Use the [US MR26GA](../modules/image_remote/profiles/lg-ai-mr26ga-us/profile.jsonc) as the reference for the 83-inch C6H. Check the regional shortcut keys and the programmable heart button. | The [P4 webOS key map](../rust/libs/player-wire/src/webos.rs) covers navigation, guide, settings, more, Home Hub, channel, numeric and color keys plus Netflix and Prime Video. Check Home Hub, Guide, 123 and Quick Settings individually. Input and mute are holds on this handset. A wheel click differs from scrolling. Do not assume voice, motion pointing or optical reach from the closet. |
| Panasonic Blu-ray | The player has yet to be purchased. The [UB420](../modules/image_remote/profiles/panasonic-n2qayb001206/profile.jsonc) has separate menu keys. The [UB450](../modules/image_remote/profiles/panasonic-n2qaya000217/profile.jsonc) uses one. Check the supplied part number and IR mode. Keep Home, Top Menu, Pop-up Menu and Return distinct. | The [current module](../modules/panasonic_bluray/README.md) is read-only. Installed panacotta 0.2 has a key API for BD and declines key sends for UB. [Model notes](https://www.home-assistant.io/integrations/panasonic_bluray/) list limited status for UB420, UB820 and UB9000. Verify the exact player and prioritize closet IR for missing keys. |
| NVIDIA Shield | The [observed player](design.md) suggests the [2019 remote](../modules/image_remote/profiles/shield-2019/profile.jsonc). Confirm the actual handset and programmable key. | Reuse [Android TV Remote](../modules/android_tv/remote_keys.py) for navigation and media. Preserve app and connection checks. Verify menu, wake and app shortcuts separately. Treat voice and handset-only features as unavailable until supported. |

## Handsets on the P4 USB drive

The [firmware](../rust/app/storage/src/handsets.rs) publishes one editable pair for each of the six stock layouts. The checkout contains the factory sources. A typical device has these settings files among others.

```
room.jsonc
remotes/
  lg-mr23gn-us/
    face.svg
    profile.jsonc
```

[The source directory](../modules/image_remote/profiles/lg-mr23gn-us/) supplies the factory pair. The map includes [protocol commands and pinned IR candidates](../modules/image_remote/README.md#protocols-and-buttons). The room selects the profile and revision and owns emitter names, routing and personal edits. The approved pack is generated from that combination.

### Standalone emulator

Open **USB settings** on the local ESP-EMU panel. Choose **File on puck** to inspect a file, edit the text or use **Replace file**. **Download file** exports the current contents, including unsaved changes. For a new layout, choose **Add handset**, select `face.svg` and `profile.jsonc` together and enter the ID from the map. To use it, select that ID and revision under `remotes` in `room.jsonc`. Changes to different files can be saved together.

**Save and restart** reboots the P4 and signs Webmin out. The firmware checks the selected layouts. A rejected edit stays available for repair while the last approved settings and drawings remain active. If another editor changed the files, download any drafts to keep them, close the dialog and reopen it before retrying.

To recover one modified stock handset, select either file and choose **Restore factory pair**. Download both files first to keep your edits. After you confirm, the P4 restores the two originals from firmware on its next boot. It leaves room assignments, private layouts and other handsets alone. The firmware has no factory copy of a private layout.

The Windows emulator keeps the virtual USB files and private partitions in one protected snapshot at `%LOCALAPPDATA%\MediaPuck\ESP-EMU\controller.dpapi`. The local editor sees only the USB files. The snapshot belongs to the current Windows user. Keep it private. A fresh emulated puck needs its own setup and pairings.

### Board and update simulator

Choose **USB drive** in setup. The firmware keeps compressed originals for [factory restore](#restore-all-factory-handsets). Reconnecting preserves edits, including the surviving half of an incomplete pair. Keep `remotes/.factory` free for the firmware to stage a new folder.

In the [update simulator](../desktop/firmware/README.md#usb-wheel-settings), open **Edit settings > room.jsonc**. Pick a stock remote and choose **Use in draft**, or choose **Open pair...** and select both live files from one folder. For a new handset use a unique profile ID. The simulator uses that ID for the destination folder. Existing files in that folder will be replaced on **Save files**. A new selection starts in IP-only mode. Changing an existing selection keeps its routes, IR commands, overrides and visibility settings. Check them before saving.

On the P4 drive, select a profile in `room.jsonc` or edit the files for an already selected handset. Save both files together if the drawing changed. On eject the [firmware](../rust/app/storage/src/handsets.rs) checks the ID, role, revision, polygons, button assignments, SVG digest, dimensions, viewBox and [allowed drawing elements](../rust/libs/handset-artwork/src/svg.rs). Limits are 64 KiB for the map and 128 KiB for the SVG. The firmware removes hidden shortcut keys and their captions from the installed copy. The source documents stay editable.

**Apply** installs the pack with the approved settings and restarts the puck. **Cancel** and failed checks keep the previous installed pack and settings. They do not undo files copied onto the drive. To retry a canceled selection, choose it again in `room.jsonc`. To retry a file edit for the current selection, make a small change during the next drive session. Adding a comment line to `profile.jsonc` is enough. After the first install, each unchanged handset comes from the active pack. You can edit another setting or remove a remote even if its folder needs repair.

### Restore all factory handsets

On the P4 or in the update simulator, open **Scenes > Settings > Restore defaults**. Confirm on the local dial. This resets the wheel, including scenes, page layouts, display preferences, selected remotes, routes and button overrides. It replaces the drawings and maps in **all six stock folders**, even for models you have not selected. The default selection includes Denon, LG and Shield. Wi-Fi, Home Assistant enrollment and private handset folders remain.

To keep a customized stock remote, copy its `profile.jsonc` and `face.svg` into a new folder such as `remotes/my_shield/` before resetting. Set the profile's `id` to `my_shield`. Keep a copy of any room overrides you want to reapply. Select the private ID and matching revision in `room.jsonc` after the reset. In Webmin, use [Repair one handset](#repair-one-handset) to keep the rest of the room unchanged.

The [reset routine](../rust/app/storage/src/wheel/recovery.rs) saves the intended bank and restarts. It builds from the embedded originals, verifies the replacement and switches the public settings and the installed pack together. Then it refreshes the stock USB files. If power fails after the switch, the next boot checks the saved settings against the firmware defaults and verifies the installed pack against the embedded originals. Only then does it finish the USB copies without rewriting the active bank.

If the settings store cannot be read, the puck stops before writing either bank. If the selected bank fails the check on restart, the puck keeps any remaining backup and leaves the editable files alone. The [storage tests](../rust/app/storage/tests/activation.rs) cover both failures and a changed selection that still points to the requested bank.

If the Settings row says **Reset failed. Retry**, check the drive before confirming again. The installed defaults can be active while an editable pair still needs repair. Remove old update files, free space for a 6 MiB update and check for a file blocking a stock folder. A reported failure requires fresh confirmation so a later reboot cannot silently overwrite new edits.

The [ESP-EMU test](../desktop/firmware/tests/updates/check_restore.mjs) cuts power on both sides of the settings commit, compares the result with a fresh installation, checks the stock and private files and reads two virtual outlets with the saved account. It also flips one byte in the selected pack after the commit and checks that the failed restart leaves the USB volume and both banks byte-for-byte unchanged. A separate low-space check leaves a 6 MiB file on the drive and verifies that a pair needing more space stays untouched.

## Storage and rendering

Each handset uses the same SVG in the offline gallery, Webmin and firmware. The [packer](../desktop/remotes/pack.py) checks the digest, dimensions, viewBox and [supported SVG elements](../desktop/remotes/artwork.py). It keeps the original SVG bytes and compresses them with the resolved JSON map. Repeated coordinates compress together. No desktop rasterizer, font file or per-zoom image is needed.

The [flash layout](../hardware/partitions.csv) reserves 256 KiB for remotes after the 10 MiB update volume. Each of the two 128 KiB banks holds a four-byte little-endian length and a complete RMT2 pack. The puck installs selected handsets and keeps their graphics out of routine status messages.

The [installer](../rust/app/storage/src/records.rs) builds the proposed pack in RAM, writes the inactive bank after approval and verifies it byte for byte. The [wheel store](../rust/app/storage/src/wheel.rs) commits the bank number and the settings in the same NVS record. This selector stays private to the firmware. On restart, the [live reader](../rust/app/product/src/board/settings.rs) follows the saved bank. A partial replacement cannot become active just because its header is present. If an existing standalone pack extends into the second bank, the installer refuses to overwrite it.

A change to the handset selection through [P4 Webmin](../desktop/firmware/tests/updates/check_web_display.mjs) uses the same files and installer. The puck reads the source pair from its drive when reviewing the room edit. It needs local approval before writing either bank.

The [drive test](../desktop/firmware/tests/updates/check_handsets.mjs) restarts with a partial inactive bank, a complete bank before the NVS commit, and the committed replacement. For an additional readback through LVGL, build both firmware profiles and [create the sample pack](#esp-emu-measurements). From an SDK shell at the repository root run the following command.

```powershell
node desktop/firmware/tests/updates/check_handsets.mjs $env:ESP_EMU_DIR hardware/build-ota/board-merged.bin build/remotes.bin hardware/build-live/board-merged.bin
```

The optional final argument boots the live reader with the installer test's NVS and artwork partitions intact. No commands go to room equipment.

The `RMT2` header has four little-endian 32-bit record lengths in receiver, TV, disc and Shield order. Zero means absent. Each record starts with the inflated byte count followed by one zlib stream containing the 32-bit JSON length, compact JSON and UTF-8 SVG. The stream checksum covers that split and both documents. Limits are 64 KiB of JSON and 128 KiB of SVG per role. Rebuild earlier packs from the source layouts.

The [P4 reader](../rust/app/storage/src/handsets.rs) uses `esp_partition_read` above the 24-bit cache window, checks both stream lengths, parses the map and gives the selected SVG to LVGL. The active handset owns a vector tree and the hit map. It never allocates a full-height RGB565 image.

### ESP-EMU measurements

These vector storage measurements predate live routing and the added LG app assignments. They used one load per role on a single boot of the live P4, with the UB420 as the fourth test layout. Each compressed record includes the map, SVG and its length fields. Times are emulated milliseconds. Peak extra heap includes the record, decompression, polygon checks and LVGL document parsing. These measurements exclude painting the screen.

| Handset | Buttons | SVG bytes | Packed record bytes | Peak extra heap bytes | SVG parse ms | Total load ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Denon RC-1262 | 45 | 17,149 | 9,535 | 180,684 | 8.7 | 122 |
| LG MR26GA | 24 | 13,183 | 5,809 | 95,880 | 6.3 | 70 |
| Panasonic UB420 | 46 | 17,059 | 8,667 | 155,452 | 9.0 | 118 |
| Shield 2019 | 16 | 7,277 | 4,092 | 65,784 | 3.3 | 53 |

The alternate LG MR23GN and Panasonic UB450 layouts also loaded in ESP-EMU. Across both runs, the SVG checksums, all 203 button polygons and the text counts matched the six source drawings.

| Cost in bytes | Previous RGB565 | SVG |
| --- | ---: | ---: |
| Three factory handsets including pack header | 200,361 | 19,456 |
| Four test handsets including pack header | 278,241 | 28,123 |
| Largest extra heap during a load | 2,327,228 | 180,684 |
| Live firmware app | 2,739,856 | 2,906,144 |
| Live app plus four handsets | 3,018,097 | 2,934,267 |

The four-handset pack shrank by 90%. Enabling [LVGL's SVG parser and bundled ThorVG backend](../hardware/sdkconfig.live) cost 166,288 bytes in the live app. The net savings are 83,830 bytes with four handsets or 14,617 with the three defaults. The separate OTA test app does not link the viewer. The [device test](../tests/standalone/check_remotes.mjs) checks the SVG checksum and counts the polygon and text nodes LVGL retained. It also damages one record to verify isolation.

In a separate [OTA regression run](../desktop/firmware/tests/updates/check_ota.mjs), the complete four-handset pack survived LAN upload, USB tool and USB drive installation, rollback and serial recovery. To repeat, give that script a partition file as its optional third argument after the emulator directory and merged OTA test image. The test compares the original pack with the contents of flash after recovery. No room credentials are needed.

### Rendering and verification

The [live P4 adapter](../rust/app/product/src/lvgl/artwork.rs) builds the LVGL vector drawing when a handset opens. It uses the dial fonts for centered SVG labels and releases the drawing on close. The [local panel](../desktop/firmware/host) forwards press, motion and release to the emulated touch controller.

Webmin keeps its SVG while you tap, drag and scroll. For the emulated display output, open the [local panel](live-room.md#start-the-emulator). Keep [LVGL's gradient limit](../hardware/sdkconfig.live) at least as high as the number of stops in the artwork. The stock layouts use seven stops for the case. With only two, the bright edge color covers most of the panel.

The [touchscreen and Webmin test](../tests/standalone/check_room.mjs) sends LG Up from both views and checks reconnect without replay. [Layout tests](../tests/standalone/check_remotes.mjs) exercise repair of one handset, stale saves and persistence. The [Shield check](../tests/standalone/check_shield.mjs) checks routing when the app or input changes. Check physical legibility, knob feel and actual equipment separately.

### Button response time

The [room controller](../rust/app/product/src/board/controller.rs) passes the button directly to a device task. The [TV task](../rust/app/equipment/src/drivers/players.rs) keeps the control and input connections open. Both local touch and Webmin use the same firmware. The host relays network bytes.

The dial reads the installed button maps during setup and loads the SVG for the handset on open. This moves some work to startup. On a stationary handset the [viewer](../rust/app/controller/src/live/panel.rs) repaints the previous and current key outlines and any changed message. A Webmin dialog over Home shows the result in the dialog and equipment log without repainting Home.

Run the [isolated LG test](../tests/standalone/check_room.mjs) with a live
[ESP-EMU build](live-room.md#start-the-emulator) and disposable flash.

```powershell
python -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-live/board-merged.bin --case room
```

The normal room run tries Up, Right, Down, Left and Quick Settings
(`QMENU`) after approval and again after a cold boot. Webmin submits
image coordinates, then repeats the stale request and expects rejection.
For local taps the test centers each row below the dial header and uses
the rendered artwork position to place a simulated CST9217 touch.
Each series must use one input socket and deliver one exact button frame
per tap. Reboot must resume the saved pairing without another prompt.
Separate Up presses exercise a split source report and a dropped input
socket. The instrumented `--timing` workload keeps its shorter key list.

**P4 trial.** One run on merged image `76aa475b8e3a` delivered all 20
intended frames. Each row below covers five presses. Timing starts at
touch injection or Webmin API submission and ends when the simulated
TV receives the frame. It excludes positioning, connection setup, the
two recovery checks and the TV's screen response.

| Input | Pairing | Emulator ms, median / max | Host ms, median / max |
| --- | --- | ---: | ---: |
| Dial | New | 70.7 / 81.4 | 66.7 / 102.3 |
| Webmin | New | 20.5 / 20.6 | 49.7 / 50.3 |
| Dial | Resumed | 71.0 / 122.6 | 126.1 / 351.5 |
| Webmin | Resumed | 20.5 / 20.5 | 48.7 / 63.1 |

The two clocks advance independently. The slowest dial press was the
first Up after restart. These small samples do not establish a hardware
latency limit.

**Installed LG.** During a fresh [pairing](live-room.md#confirm-lg-and-shield-pairing),
record the name shown on the TV. The client sends Media Puck in its
hello. Only the TV can confirm what appears in the prompt. Open Quick
Settings from the dial and observe each arrow in a menu where moving
focus does not edit a value. Repeat from Webmin, then restart the puck
and repeat with the saved connection. Record missing or double moves
and time to visible feedback separately from the puck's send result.

**Earlier desktop adapter.** The following measurements used a different
end point.

| Input | Earlier median | Updated median | Presses per run |
| --- | ---: | ---: | ---: |
| Local emulated touch | 384 ms | 90 ms | 6 |
| LAN Webmin gesture | 212 ms | 49 ms | 4 |

These are small samples of PC wall time. Host load affects the numbers. Browser input, network transit, the TV's own response and the return trip with delivery feedback are outside this measurement. The tests compare delivered keys and panel pixels without imposing a machine-specific time limit.

### Drag measurements

To check Webmin responsiveness, delay the first input reply and swipe up 65 then 60 dial pixels before releasing it. Both [Settings and the remote](../modules/local_admin/tests/check_knob.mjs) should already show 125 pixels of movement. Check that the final position agrees after both replies. The browser should keep the artwork in place when the puck confirms the movement.

In Chrome with ESP-EMU and the factory layouts, this exercise used two dial bounds reads per view, one per swipe. The earlier implementation needed 13 in Settings and 24 on the LG. Settings previously dropped the second swipe. Both views now kept their SVG elements across both replies at desktop and phone widths. These are browser observations, separate from the firmware timings below.

The [round viewer](../rust/app/controller/src/live/panel.rs) requests a repaint only when its position, zoom, highlighted key or message changes. Closing the handset discards this comparison. The [face widget](../rust/app/dial/src/model/mod.rs) still processes each input and updates hit testing. Skipping a duplicate redraw needs no extra picture buffer.

These are median elapsed milliseconds on this PC over three repeats with ESP-EMU 1.5.0 and the live P4 build. Each pair shows the time before and after skipping duplicate redraws. The updated merged image has SHA-256 prefix `a487fe4f03af`. Times include the host exchange and scanout allowance. They exclude HTTP and equipment calls.

| Layout at 1x | Unchanged readings | Webmin swipe sent to firmware | Emulated touch drag |
| --- | ---: | ---: | ---: |
| Shield 2019 | 508 to 18 | 515 to 502 | 2072 to 1019 |
| Denon RC-1262 | 704 to 19 | 710 to 679 | 2880 to 1382 |
| LG MR26GA | 1130 to 18 | 1144 to 1119 | 4579 to 1100 |

For a new measurement, open each stock layout at the top with app keys hidden. Repeat an 80 px vertical swipe on the [local panel](live-room.md#start-the-emulator) and in Webmin. The old serial exchange used for this table has been retired. Record browser latency and guest timing separately.

The Webmin swipe still draws one changed frame. The browser moves the picture locally during that wait. The emulated touch path can draw an outline before the scroll, depending on the starting key. These timings do not predict the physical panel's frame rate.

### Drawing moving handsets

The [live P4 renderer](../rust/app/product/src/lvgl/artwork.rs) keeps SVG in flash. While a remote is open, it caches five 466 x 128 RGB565 strips (582.5 KiB of pixels in PSRAM). Scrolling reuses the rows that stay in view. A strip is redrawn when its source rows, horizontal position or scale change. The header, highlight, feedback and scrollbar stay independent. Closing the remote frees the strips. If PSRAM is tight at open, the renderer draws the vectors directly.

**Why cache the drawing?** In ESP-EMU 1.5.0, temporary firmware counters showed one redraw and ten flushes per swipe. Acquiring the display lock took 1-2 us. The lock was held through rendering for about 131 ms on Shield, 181 ms on Denon and 271 ms on LG. Flush callbacks took about 4.6 ms total. Skipping just the SVG shapes while keeping text and controls reduced the transaction medians to 16.5, 20.5 and 20.5 ms. Tracing shifted the original medians by at most 2 ms and preserved the pixels and commands in 143 steps.

**Repeat the comparison.** Use the [isolated dial setup](live-room.md#code-layout) with empty readings, factory artwork at 1x and app keys hidden. These are emulated milliseconds from request to UART reply on images `9f2376e7100b` and `ee0799644834`. PC execution time, HTTP and the extra 80 ms of scanout are excluded. Alternate the same 80 px swipe and its reverse ten times. In each of two separate runs, advance three swipes on Shield and eight on Denon and LG, then reverse to the start.

Each cell gives median / 95th percentile. The last column times the first changed DSI rows after the swipe, including any scanout needed to show them.

| 1x | Forward before | Forward after | Alternating before | Alternating after | First changed rows after (alternating) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shield 2019 | 136.5 / 136.5 | 24.8 / 33.0 | 134.5 / 136.5 | 16.5 / 16.5 | 40.0 / 47.6 |
| Denon RC-1262 | 185.5 / 186.4 | 41.0 / 45.5 | 183.8 / 186.0 | 16.5 / 16.5 | 40.1 / 47.0 |
| LG MR26GA | 285.5 / 286.0 | 49.5 / 54.0 | 273.0 / 277.0 | 16.5 / 16.5 | 41.8 / 48.7 |

The first forward swipe needs another strip and took 33, 41 and 54 ms respectively. Settings stayed at 33 ms. Four separate emulated touch drags per page each produced a press, move and release. Median time to the first changed rows on those drags fell from 185 to 62 ms on Shield, 209 to 63 ms on Denon and 363 to 107 ms on LG.

**Correctness.** All 338 firmware replies matched, including the Webmin drawing commands. Comparing 103 panel frames across all five remotes at 1x, 1.5x and 2x showed small shading changes on 0.022% of pixels. Reversing the scroll restored the exact opening frame. The [regression test](../tests/standalone/check_remotes.mjs) also checks overlapping rows and scrolls far enough to replace the whole viewport. Forcing the reported largest PSRAM block down to 500,000 bytes selected direct drawing and matched all 55 original frames and replies.

**Memory.** With the default 16 KiB threshold, internal heap low-water readings dropped below 1 KiB during Panasonic draws even without caching. The [live build](../hardware/sdkconfig.live) now prefers PSRAM for allocations over 2 KiB. The lowest internal reading during the five-layout replay was 177,967 bytes. Peak extra PSRAM over Home was 1.03 MiB including scratch space. Closing each layout restored the Home PSRAM reading. Repeat on the physical board with Wi-Fi active before drawing conclusions about available memory or frame rate.
