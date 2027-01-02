# Keyboard shortcuts

## Try a shortcut

The factory list is empty. Open **Scenes > Settings**, scroll to **Shortcuts**, then tap **Add shortcut**. In live Webmin the **Shortcuts** button takes you straight to the same [firmware menu](../rust/app/sim/src/keyboard.rs). No Home button slot is needed.

## Assign a shortcut

1. Pick **Choose manually > Ctrl > Numbers > 1**. This works on a phone and before pairing. Alternatively, tap **Listen** and press a combination within ten seconds. Use exactly one of Ctrl or Alt, with optional Shift.
2. Choose **Denon > Compression Medium**. Other groups include **Player**, **Dial and scenes** and, when configured, **Home Assistant** switches and lighting scenes. The picker uses the [same actions as the Home ring](../rust/app/panel/src/pages/home.rs). It shows the configured label for a switch or lighting scene and saves the role ID. Guarded switches stay under scene control.
3. Review the key and action. If the key is already assigned, compare **Current** and **New**. Choose **Keep existing** or **Replace**. Only **Save shortcut** writes the change to `pages/shortcuts.jsonc`. Learning an existing combination, cancelling, timing out and saving send no equipment requests.
4. Tap a saved combination to **Change keys**, **Change action** or **Remove shortcut**. Confirm removal separately. Release the keys and leave the editor before trying a shortcut.

- **Offline P4.** Run `.\run.ps1 -Firmware -Ota`, choose **Open dial** and use **Virtual keyboard**. Click **Ctrl**, **1**, then **Release all**. Check the equipment log. **Hold keys** and **Repeat report** let you check that a held key sends one request. Try **Live Webmin** with dial control to edit the same list from the SVG view.
- **Live room.** In [Webmin](live-room.md#edit-settings), choose **Listen**, then **Use PC keys**. Tab or click away to stop capturing keys. Browsers reserve some combinations such as Ctrl + 1. Try Ctrl + Comma instead. Outside the editor a shortcut can operate real equipment.
- **Physical keyboard.** [Pairing on the board](backlog.md#keyboard-shortcuts) still needs hardware testing. Release all keys after pairing or reconnecting. The puck waits until all keyboard reports together show no keys held. If the keyboard sends only changes and reports modifiers separately, try pressing and releasing Shift by itself, then an arrow by itself during the local key test. Once both have reported, tap a fresh test key. The separate [Bluetooth demo](../desktop/firmware/README.md#virtual-keyboard) lets you inspect decoded reports without operating any equipment.

## Shortcut guide

Hold Ctrl for about 400 ms to see Ctrl assignments. Scroll with the wheel without changing volume. Press a listed key or release Ctrl to return to the previous screen. A quick combination acts immediately. The [button dispatcher](../rust/app/room/src/buttons.rs) checks the current equipment and uses the same worker, retry limit and output log as a tap. A blocked shortcut logs the reason and expires.

For a choice at playback time, bind **Denon > Choose compression**. The value list stays open when you release Ctrl. Use Up or Down to highlight a level, then Enter to select it. Or turn the wheel and tap. Esc or Back cancels. Opening and scrolling the list send nothing. If the receiver changes input or stops reporting the control, the list closes.

[Plain navigation keys follow the selected player](player-navigation.md) outside the menus. Turning off player navigation leaves shortcuts and local list controls enabled. Unassigned combinations never fall through to the player.

## Store the trigger beside the action

Replace the array in `pages/shortcuts.jsonc`. In Webmin, the same array is the `shortcuts` field of the page layout. To try this with the factory room, omit the Ctrl + L entry. It requires a `movie_lights` role in `room.jsonc` and a linked Home Assistant scene.

```json
[
  { "mods": ["ctrl"], "key": "1", "bind": { "device": "denon", "action": "compression", "value": "medium" } },
  { "mods": ["ctrl"], "key": "comma", "bind": { "device": "denon", "action": "compression", "choose": true } },
  { "mods": ["ctrl"], "key": "l", "bind": { "device": "home_assistant", "action": "activate_scene", "target": "movie_lights" } },
  { "mods": ["ctrl"], "key": "2", "bind": { "action": "scene.select", "scene": "shield" } },
  { "mods": ["alt"], "key": "left", "bind": { "action": "page.back" } },
  { "mods": ["ctrl"], "key": "space", "bind": "play/pause" }
]
```

- `mods` requires exactly one of `ctrl` and `alt`, optionally with `shift`. Names are case insensitive. Reordering the modifiers and changing capitalization produces the same trigger. The parser reports both array indexes on a duplicate.
- `key` names a physical key. Examples include `1`, `pad_1`, `comma`, `left_bracket`, `space`, `f3` and `up`. See the [key names](../rust/app/policy/src/shortcuts/keys.rs). Tab leaves browser capture.
- `bind` contains the action itself. Choose a [Home ring action](../modules/page_config/README.md), a supported equipment action or a public IR catalog reference. A direct IR catalog reference only logs a preview. A [handset key](full-remotes.md#bind-a-remote-key-to-home-or-a-shortcut) can send a real API or IR command. `none`, embedded IR timings and guarded switches are rejected. Remove a row to unbind it.

**Dial and scenes** includes [Favorites](../modules/page_config/README.md#favorites) and shows scene labels. Use `{"action":"page.open","page":"favorites"}` to open your four extra controls. A saved `scene.select` keeps the scene ID when you rename or reorder the picker. Removing the ID requires updating its bindings too. `page.back` closes an open remote or picker first. Otherwise it returns to the previous local page. The separate `player.back` and `player.home` commands go to the selected source from Home or the keypad.

On the live dial, **Dial and scenes** also offers the [remote picker](full-remotes.md#scene-remote-picker) and installed handsets. For example, `{"mods":["ctrl"],"key":"h","bind":{"action":"handset.open","role":"shield"}}` opens Shield in its last position. The link follows the role if you move the tile. Opening a remote sends no equipment command.

To press an individual button, scroll to a group such as **LG TV keys** in the action picker. For example, after assigning the LG heart, `{"mods":["ctrl"],"key":"h","bind":{"action":"handset.press","role":"tv","button":"heart"}}` runs its current assignment without opening the picture. Use only one Ctrl + H binding at a time.

Moving or replacing a dial button preserves the shortcut. Restoring the factory pages clears all shortcuts. Each [USB file](../rust/app/config/src/files.rs), including `pages/shortcuts.jsonc`, has 8192 bytes for comments and formatted JSON. The compact settings record must fit in 16384 bytes. Importing a file cannot authorize a keyboard.

## From key reports to actions

The puck is the keyboard's host. On a multi-device keyboard, select the puck's host slot to use these controls. The puck handles shortcuts locally. For Shield navigation it can also act as a separate Bluetooth HID device. Neither path requires global PC hotkeys or a running Webmin session.

- Decode the [Keyboard/Keypad usages](https://usb.org/sites/default/files/hut1_5.pdf#page=91) the keyboard actually sends. Keep the top row and numpad distinct. Show the learned key so different layouts are usable. For Fn combinations, learn the resulting key if the keyboard sends one. Keep Consumer Control reports on the existing clicker path.
- Default to Ctrl. Allow Ctrl or Alt with optional Shift. Match the exact modifier set, treating left and right alike. Fire once on a new single non-modifier key with the modifiers already down or in the same report. Ignore repeats, extra keys and pressing Ctrl after a held letter. Release the main key to use another while holding Ctrl. After ambiguous input, rollover or a lost link, clear the guide and wait for all keys up.
- Keep the decoder and key matching independent of equipment. Firmware looks up the binding and sends one request through the same dispatcher as touch. Route plain navigation keys separately and ignore other typing. Never forward text to a player or log raw keys or pairing digits. The output log can show the selected action and result.
- The [report reader](../rust/hid/src/descriptor.rs) compiles a descriptor when the keyboard connects. The [matcher](../rust/libs/media-keys/src/lib.rs) handles array reports, bitmaps, held keys and recovery after rollover. A [shortcut trigger](../rust/app/policy/src/shortcuts/keys.rs) requires a supported key with Ctrl or Alt, optionally with Shift. The [P4 test](../desktop/firmware/tests/check_hid.mjs) replays both layouts.
- Check the keyboard's Bluetooth mode. Start with [BLE HID over GATT](https://www.bluetooth.com/specifications/specs/hid-over-gatt-profile-hogp/). [Waveshare](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) lists both BLE and Classic on the radio. A Classic-only keyboard needs a separate host check with the [board stack](../hardware/README.md). Key count alone cannot settle compatibility.
