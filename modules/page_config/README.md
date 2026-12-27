# Dial page definitions

On USB open [`pages/home.jsonc`](../../src/defaults/README.md#edit-one-page) for the entry page. Each named file contains just its page object. To try the Home example below, copy the value of `pages.home` to `pages/home.jsonc`. Copy `pages/home.template.jsonc` back to restore Home. Webmin's **Edit JSON** shows the combined object inside `pages`.

For a single-file configuration, edit the top-level `pages` section in a [local copy of the factory settings](../../src/defaults/README.md). The simulator reads it at startup. This example puts a shortcut to Shield on Home, moves Play and Pause to opposite sides of the ring and uses four settings rows.

```json
{
  "pages": {
    "home": {
      "top": { "action": "scene.select", "scene": "shield" },
      "left": "pause", "right": "play",
      "bottom": { "action": "page.open", "page": "scenes" }, "center": "none"
    },
    "scenes": {
      "top": { "action": "page.open", "page": "settings" },
      "bottom": { "action": "page.open", "page": "home" }, "center": "all off",
      "top_left": "select scene 3", "top_right": "select scene 1",
      "bottom_left": "select scene 4", "bottom_right": "select scene 2"
    },
    "settings": {
      "rows": ["volume ring", "playback time", "video format", "audio format"],
      "bottom": { "action": "page.back" }
    }
  }
}
```

Merge this section into a complete simulator config. From the repo root, check and preview the file without applying it.

```powershell
.\build\Release\puck_config.exe check candidate.local.json
.\build\Release\puck.exe --config candidate.local.json
```

## Editing on the emulated P4

The [simulator](../../desktop/firmware/README.md#edit-buttons-in-webmin) and [live PC Webmin](../../desktop/room_pc/README.md#edit-buttons) share one [Edit buttons form](../local_admin/web/pages_editor.js). The [parser](page_config.cpp) supplies the choices for each position. The [firmware editor](../wheel_files/button_editor.cpp) adds scene labels, defaults and public device status. Moving a button preserves its complete definition, including a custom label or OpenInfrared catalog reference. Both clients validate the draft with the USB file reader.

## Home buttons by scene

Use [`by_scene` in the Home file](../../docs/json-controls.md#change-home-buttons-by-scene) for the buttons that differ. Keys are stable scene IDs. Each entry can change `top`, `right`, `bottom`, `left`, `center` and `full_remote`. Each position accepts the same actions as on ordinary Home. All scenes share tap regions, captions and readouts.

- Omit a position to inherit future changes to the default. Set it to `"none"` to hide it in this scene. Webmin marks changed positions with an asterisk. Select a position to restore just that button. Select **By device > Use default Home** to clear the selected scene's changes.
- Keep a route to Scenes and avoid overlapping active sectors on every resulting Home. The wheel validator also checks switch guards and scene references. Remove the matching override before removing a scene, or edit both files together on USB.
- Opening the page runs no action. A press that spans a change of layout is canceled, even when both positions have the same equipment key. [The button dispatcher](../room_sim/home/buttons.cpp) replaces the visible labels, equipment targets and IR references together.

## Favorites

Keep four actions together on one optional page. The [factory Home](../../src/defaults/pages/home.json) has no link to it. In **Edit buttons > Home**, choose **Right > On puck > Favorites**. Keep the Scenes button. In **Favorites**, set the title and choose an action for each outer position. The center always goes back to the page you came from. Escape works too.

For the same change on USB, set `right` in `pages/home.jsonc` to `{"action":"page.open","page":"favorites"}`. To keep every Home button, put this entry in the `pages/shortcuts.jsonc` array instead.

```json
{ "mods": ["ctrl"], "key": "f", "bind": { "action": "page.open", "page": "favorites" } }
```

For example, with a [lighting scene](../../desktop/room_pc/README.md#connect-home-assistant) enrolled as `movie_lights`, use this in `pages/favorites.jsonc`. It opens the Denon compression list, presses the installed TV remote's Home key, requests the lighting scene and pauses the current player. Each action runs only when you press its button.

```json
{
  "captions": { "title": "Movie controls", "back": "Back" },
  "top": { "device": "denon", "action": "compression", "choose": true, "label": "Sound" },
  "right": { "action": "handset.press", "role": "tv", "button": "home" },
  "bottom": { "device": "home_assistant", "action": "activate_scene", "target": "movie_lights", "label": "Lights" },
  "left": "pause",
  "center": { "action": "page.back" }
}
```

Use your room's lighting role or replace `bottom` with `"none"`. The file holds the role and button IDs. The enrolled connections and remote assignment supply their destinations. Choose **Preview draft > Favorites** in Webmin to check the labels offline. **Restore defaults > Favorites** restores only [this page](../../src/defaults/pages/favorites.json), preserving your links to it.

The ring has its own [tap regions](#home-tap-regions) and `heading` and `notice` [readouts](#readouts-and-list-layout). Omitted fields use the default layout. Keep an explicit `page.back` in the center. A link from Favorites to itself, an unknown target or an overlap between active sectors fails validation.

## Home tap regions

Edit `regions` in `pages/home.jsonc` or choose **Edit buttons > Edit JSON** in Webmin. A region stays in its slot when you swap actions. For example, replace the existing `bottom` entry **inside** `regions` with this value to narrow the Scenes button and leave gaps on both sides.

```json
{ "radius": [150, 204], "angle": [145, 205] }
```

- Use whole pixels from (233, 233) on the 466 x 466 display. `radius` runs from the inner edge up to the outer edge (maximum 233). The center takes just one radius.
- Use whole degrees from 0 to 359 clockwise from 12 o'clock. Right is 90, bottom 180 and left 270. `[315, 45]` crosses 12. Both ranges include the first value and exclude the second. Touching a shared angular edge selects the button starting there.
- Omitted fields use the [factory geometry](../../src/defaults/pages/home.json). Gaps do nothing. Set a ring button to `"none"` to let a neighbor use its space. Keep the remaining buttons clear of each other and the center readout. Its radius must be at least 137 pixels.
- Each sector needs at least 30 degrees and 44 pixels of painted thickness. The face reserves three pixels at the inner edge and stops the paint at radius 212 for the volume meter. The touch area can extend through the meter. Check long labels in the preview.

The same [typed regions](../../src/ui/radial.h) control [painting](../../src/ui/widgets.cpp) and [taps](../../src/ui/touch.cpp). The scene picker and the special modes below reuse the same shapes. See the [screen inventory and next steps](../../docs/json-controls.md) for the other pages.

## Scene picker

For [two large targets](../../docs/json-controls.md#split-the-dial-between-two-scenes), open **Edit buttons > Scenes**, set two tiles to **Hidden** and choose **Split left / right**. The left column comes first. If both assignments are in one column, the upper one goes on the left. Preview the draft and apply it to save.

**Reset angles** puts the four sectors back at their factory angles. Use it before showing a third tile. Both buttons keep the scene assignments, radii, center action and navigation bars.

In **Edit buttons > Scenes**, choose **2 | Shield** to show the second scene, or **Fixed | Shield (shield)** to keep Shield in that corner even if you reorder the list. Choosing an occupied scene swaps the assignments without moving either region. The label and icon come from the scene.

To keep Shield at the upper left and Blu-ray at the upper right, merge these fields into `pages/scenes.jsonc`. The lower tiles still follow list positions 3 and 4.

```json
{
  "top_left": { "action": "scene.select", "scene": "shield" },
  "top_right": { "action": "scene.select", "scene": "disc" }
}
```

Each visible scene can occupy one tile. For example, moving Shield to position 3 in this layout would also put it on the lower left tile. The puck rejects the conflict. To reorder freely, assign each occupied tile a fixed ID and hide any spare tiles with `"none"`. Update fixed links before removing their scenes, or edit both files together on USB. **Restore defaults > Scenes** returns to numbered tiles.

Use **Edit JSON** or `pages/scenes.jsonc` to move a tile. For example, replace just these two entries under `regions` (`scenes.regions` in Webmin). The first tile moves toward 9 o'clock. The second leaves space below it.

```json
{
  "top_left": { "radius": [88, 220], "angle": [255, 313] },
  "bottom_left": { "radius": [76, 233], "angle": [196, 250] }
}
```

**Preview draft > Scenes** shows the new label positions. With factory assignments, Blu-ray moves left and down. After applying, the old point (130, 130) falls in the gap. A tap on the label selects Blu-ray. In the [live room](../../desktop/room_pc/README.md#run-a-scene), selecting a tile can change receiver power, input, audio settings and linked switches.

- The four tile names identify slots, even after moving them. Their sectors use the same angles and edges as Home. Keep at least 50 degrees per tile and 90 pixels between its inner edge and the outer painted edge (at most 227). The center needs a radius of at least 76 for status text.
- `top` and `bottom` are [rectangles like Done](#player-keypad), with `center` and `size` pairs. The bars sit over the tiles and take priority where they overlap. They must leave the center and tile icons accessible.
- `center` accepts `all off` or `none`. `retry` accepts `retry off` or `none`. Retry replaces All off only after a blocked shutdown. Hiding All off disables both.
- `cancel` accepts `cancel scene` or `none`. While a scene is pending, the center shows progress and offers Cancel by default, including when All off is hidden. Cancel stops future steps and retries. A request the equipment already received can still finish. Selecting another tile replaces the pending scene.

## Full remote viewer

[handset.json](../../src/defaults/pages/handset.json) applies to every installed profile. Use `page.back` and `handset.zoom` once each. Swap `left` and `right` to exchange the two actions without moving either rectangle. The title shows the role label from [handsets.json](../../src/defaults/pages/handsets.json).

The [layout reader](regions_json.cpp) checks each rectangle against the round display. Use even dimensions. Both buttons must be at least 88 by 44 pixels and fit beside the optional title within `header_height` (44-233 pixels from the top). Below the header, keep the feedback box at least 144 by 44 and separate from the track. The track is 4-16 pixels wide, at least 44 pixels tall and runs along either side. Keep its inner edge at least 151 pixels from the vertical centerline. The [viewer](../live_room/remote_panel.cpp) computes pan limits from this layout and the installed key polygons. Webmin uses the limits and thumb travel from each frame.

## Readouts and list layout

Open [playback.json](../../src/defaults/pages/playback.json) to see the eight named fields. For example, merge these entries into `pages/playback.jsonc` to move the source to the right, hide the video line and change the missing-value caption. Leave `buttons` empty.

```json
{
  "readouts": { "source": [17, -94, 162], "video": false },
  "captions": { "unavailable": "Waiting" }
}
```

- A readout is `[x, y, width]` in pixels from the dial center. Positive x goes right and positive y goes down. Keep its center inside the circle, its width at least 16 and its left and right edges within the 466-pixel display. Use `false` to hide it. Omitted fields take their defaults.
- Each page lists its own field names. Captions take 1 to 28 printable ASCII characters. Values still come from the player or equipment. Preview long text and check for overlap.
- On [Home](../../src/defaults/pages/home.json), `progress` is the bar. `time` and `percent` are separate. The audio and video positions anchor the two-line view. The dial adjusts them for a single line, an absent play button or a notice. The video line can also show playback details. On [Observer](../../src/defaults/pages/observer.json), `header` shows the format above the readings when Settings occupies the bottom. Otherwise `format` can show it below.

[Settings](../../src/defaults/pages/settings.json) and each `menu_` file have independent `list` settings. This example shortens all four visible rows and moves the exit left on the [pairing menu](../../src/defaults/pages/menu_pairing.json). Replace just its `list` object, keeping the source and actions. In Webmin, find the corresponding entry in `menus` under **Edit buttons > Edit JSON**.

```json
{
  "list": {
    "title": "Devices", "exit_label": "Leave",
    "y": -8, "width": 320, "height": 54,
    "exit": { "center": [-48, 148], "size": [144, 44] }
  }
}
```

Use `y` from -16 to 16 for the center of the four rows. Use even row widths from 316 to 344 and even heights from 54 to 66. Keep the top at or below y = -146. Leave at least six pixels between the last row and the [exit rectangle](#player-keypad). Drawing, tapping and dragging use the same geometry. Empty `title` and `exit_label` follow the current menu and action. Changing a label leaves the action intact.

## Special modes

**Edit buttons > Modes** edits controls that only appear in specific operating modes. **Edit JSON** shows their complete definitions. The room preview shows Home, Scenes, Keypad, Settings and Network. The live room also shows the remote picker and viewer. Changing a mode layout does not launch that mode or authorize equipment control.

| Section | Layout and limits |
| --- | --- |
| `receiver` | Four sectors like Home. Swap `mute`, `louder`, `quieter` and `screen off`. Use `none` to hide a volume button. Keep exactly one Screen off. Volume changes require a valid reading. |
| `remote` | The top can offer `control shield`. Swap or hide `previous` and `next` on the sides. The center follows `unpaired`, `saved`, `ready` or `active`. The active action is `play/pause` or `none`. The Devices and Exit actions stay available in their respective states. |
| `step` | The top sector switches between `arm` and `cancel` in rehearsal. Use `"arm": "none"` to hide arming. Only the trial controller can enable `quieter` on the bottom sector. |
| `observer` | The optional `bottom` rectangle opens Settings only on an observer that allows it. Use `none` to hide it. Keep its inner edge at least 137 pixels below the origin. |
| `playback` | `"buttons": []` declares a read-only page. The validator rejects actions here. |

Each of these modes has a [page file](../../src/defaults/pages/). The size limit is 8 KiB per USB file and 16 KiB for the combined Webmin page draft. The complete compact wheel, including scenes, room and display settings, must also fit in 16 KiB. The [P4 layout test](../../tests/board/layouts.cpp) checks the emitted captions and icons against the tap map, without dispatching commands.

## Links

| Binding | Result |
| --- | --- |
| `{"action":"page.open","page":"keypad"}` | Open the local keypad when a player accepts navigation. Other local IDs are `home`, `scenes` and `settings`. |
| `{"action":"page.open","page":"favorites"}` | Open [Favorites](#favorites) from the Home ring or a shortcut. |
| `{"action":"page.open","page":"handsets"}` | Open the [full remote picker](../../docs/full-remotes.md#change-the-picker) from `home.full_remote` or a shortcut. |
| `{"action":"handset.zoom"}` | Cycle 1x, 1.5x and 2x. The [viewer](../../docs/full-remotes.md#move-the-viewer-controls) takes this action on one side and `page.back` on the other. |
| `{"action":"handset.open","role":"tv"}` | Open the installed TV remote from a picker tile, `home.full_remote` or a shortcut. Roles are `receiver`, `tv`, `disc` and `shield`. |
| `{"action":"handset.press","role":"tv","button":"heart"}` | Press the [installed key](../../docs/full-remotes.md#bind-a-remote-key-to-home-or-a-shortcut) from Home, Favorites or a keyboard shortcut. Use its button ID. A reassignment on the remote also changes these bindings. |
| `{"action":"page.back"}` | Return to the previous local page. Fall back to Home when there is no history or the previous keypad lost its player. |
| `{"action":"player.home"}` | Send Home to the current player. The puck stays on its page. |
| `{"action":"player.back"}` | Send Back to the current player. |
| `{"action":"scene.select","scene":"shield"}` | Select the scene whose ID is `shield` regardless of its position or label. |

The [parser](action_json.cpp) resolves links on load. Keep a link to Scenes on the Home ring. The picker always has Home and Settings exits. Done and the Settings exit work without a player. A page opened twice stays open. Returning Home clears the history. The history is local to the running dial.

Use **Home > By device > Scene shortcuts** for a fixed destination. The editor displays the scene label and shows its ID in the detail text. Renaming the label or moving a scene does not retarget a button or shortcut. Before removing a scene or changing its ID, reassign its links or update `scenes.jsonc` and the affected files under `pages/` together on USB. An unresolved ID rejects the edit.

## Buttons

The wheel ships with [these bindings](../../src/defaults/pages/). Omitted pages and positions use the [portable defaults](../../src/ui/actions.h). The names below are exact lowercase strings. `none` removes a tap. Each action supplies its own text or icon.

| Page | Position | Supported actions |
| --- | --- | --- |
| `home` | `top`, `right`, `bottom`, `left` | `mute`, `previous`, `next`, `play`, `pause`, `play/pause`, open Favorites, Scenes, Settings or Keypad, select a scene by ID, player Home or Back, `none`, [IR button](#ir-buttons), [equipment button](#equipment-buttons) |
| `favorites` | `top`, `right`, `bottom`, `left` | Same ring actions as Home except opening Favorites. Use catalog references for IR. |
| `favorites` | `center` | Required `page.back` |
| `home` | `center` | `play/pause`, `play`, `pause`, `none` |
| `home` | `full_remote` | Open the picker, open one installed remote or `none` |
| `home.by_scene.<id>` | Any of the six Home positions | Same actions as the corresponding position. Omitted slots inherit from `home` |
| `scenes` | `top_left`, `top_right`, `bottom_left`, `bottom_right` | `select scene 1` through `select scene 4`, [`scene.select` by ID](#scene-picker), `none` |
| `scenes` | `top`, `bottom` | Open Home and Settings in either order |
| `scenes` | `center` | `all off` or `none` |
| `scenes` | `retry` | `retry off` or `none` |
| `scenes` | `cancel` | `cancel scene` or `none` |
| `keypad` | `keyboard` | `follow player` (default) or `off`. This choice affects plain keys only. |
| `keypad` | Nine named circles | `player.up`, `player.down`, `player.left`, `player.right`, `player.select`, `player.home` or `player.back` as action objects, or `previous`, `next`, `none` as strings |
| `keypad` | `done` | Open Home or go back one page |
| `keypad` | `transport` | `play/pause`, `play`, `pause`, `none` |
| `settings` | `screen_seconds`, `sleep_minutes` | [Timer choices](#timer-choices) for the two timeout rows |
| `settings` | `rows` | An ordered array of one to six distinct choices from `screen timeout`, `deep sleep`, `playback time`, `volume ring`, `audio format`, `video format` |
| `settings` | `sections` | Ordered [Settings sections](#settings-and-generated-menus), each at most once |
| `menus` | `source`, `row`, `back` | [Generated lists](#settings-and-generated-menus) with a row action and an exit |
| `settings` | `bottom` | Open Scenes, open Home or go back one page |

The `pages/shortcuts.jsonc` file contains a single array. In Webmin this is the optional `shortcuts` field beside `home`, `favorites`, `scenes`, `keypad` and `settings`. Each row contains `mods`, `key` and `bind`. The [shortcut parser](shortcut_json.cpp) calls the same action parser as the ring. See [examples and supported keys](../../docs/keyboard-shortcuts.md#store-the-trigger-beside-the-action). Factory pages contain an empty list. **Settings > Shortcuts** edits just this array. The [editor](../room_sim/keyboard/shortcut_menu.cpp) uses the same [physical key names](key_names.h) as JSON.

A numbered tile with no corresponding list entry is blank and inert. A fixed tile requires an existing scene ID. Home and keyboard scene shortcuts always use IDs.

`play` and `pause` request a specific state. `play/pause` toggles the current state. Transport still waits for a confirmed player, mute waits for volume control and All off depends on the room state. JSON cannot enable a transmitter or grant permission to save or restore settings.

## Network info

Open **Edit buttons > Network** to rename the page and move or resize Back. Choose **Preview draft** to see both changes. In **Edit JSON** edit `network`, or on USB open `pages/network.jsonc`. Start from the [factory file](../../src/defaults/pages/network.json). For example, replace just these fields to move Back up and right and put the signal bars to the left of Wi-Fi.

```json
{
  "back": { "action": "page.back" },
  "regions": { "back": { "center": [48, 148], "size": [144, 44] } },
  "readouts": { "wifi": [19, -126, 52], "signal": [-25, -126, 26] },
  "captions": { "title": "Connection", "back": "Done" }
}
```

- Use [readout coordinates](#readouts-and-list-layout) for text, dividers and the four bars as a group. Set an individual readout to `false` to hide it. Signal strength can be zero. If the station has no reading, all four bars disappear.
- `checking` appears until the first sample. Then `ssid` and `ip` show the connection or the disconnected captions. When Webmin is available, `instructions`, `webmin` and `login` show how to open it. Otherwise `off` and `hint` explain why. The running firmware supplies the readings, URL, hint and build summary.
- Back and Escape return to Settings with `page.back`. Use even dimensions of at least 88 by 44 pixels and keep all four corners on the dial. The button and its tap area move together. **Restore defaults > Network** or copying `pages/network.template.jsonc` over the live file leaves Settings alone.

## Timer choices

In Webmin, open **Edit buttons > Settings > Timer choices**. Enter whole numbers in increasing order, separated by commas. In `pages/settings.jsonc`, edit the same two lists. For example, merge these fields into the [Settings page](../../src/defaults/pages/settings.json).

```json
{
  "screen_seconds": [30, 90, 180],
  "sleep_minutes": [1, 5, 15]
}
```

- **Screen off** takes 1 to 3600 seconds. **Deep sleep** takes 1 to 1440 minutes. Each list needs at least one value. Omit a list to use the factory choices.
- Tap a timer to advance to the next higher valid time, then wrap to the lowest. The dial skips times that put deep sleep before screen off. Equal times are allowed. If there is no other valid choice, the value stays put.
- The current value stays in the cycle for this visit to Settings. With the lists above and active timers of 75 seconds and 2 minutes, Screen off cycles through 90, 30 and 75 seconds. Choosing 5 minutes for Deep sleep makes 180 seconds available.
- The selected values live in `display.jsonc` as `dark_after_seconds` and `deep_sleep_after_minutes`. **Restore defaults > Settings** resets the menu and its lists. It leaves both timers alone.

## Settings and generated menus

The `network.open` section opens [Network info](../../desktop/room_pc/README.md#find-webmin-and-identify-the-build). Move it within `sections` or add it to an existing layout in `pages/settings.jsonc`. Set `captions.network` to rename the row. The [Network page](#network-info) has its own title and Back button.

To put **Pair equipment** first, open **Edit buttons > Settings** and choose it for Section 1. The previous section moves to its old position. Choose **Hidden** to remove a section. **Display options** expands into the ordered `rows` below it. Keep at least one section and one display option. The bottom link works even when this device has no matching sections.

Here is a partial Webmin example. On USB put the `settings` object in `pages/settings.jsonc` and the two menu objects in `pages/menu_pairing.jsonc` and `pages/menu_compression.jsonc`. It moves pairing to the top, shows two display options, leaves a link to Shortcuts, and hides the other sections. Tapping **Close** in pairing returns to Settings. The compression list shows the current value without accepting a new selection.

```json
{
  "settings": {
    "sections": ["pairing.open", "display.rows", "shortcuts.open"],
    "rows": ["playback time", "screen timeout"]
  },
  "menus": [
    { "source": "pairing", "row": "menu.select", "back": "menu.close" },
    { "source": "compression", "row": "none", "back": "menu.back" }
  ]
}
```

The [factory order](../../src/defaults/pages/settings.json) is `display.rows`, `switches.open`, `shortcuts.open`, `pairing.open`, `network.open`, `ir.open`, `display.save` and `defaults.review`. Each device skips unsupported entries. For example, the live room saves display changes immediately, while the offline firmware offers a separate Save display row. Restore still opens a separate local confirmation. Hiding a link only changes navigation. Other entry points, such as the pairing shortcut above the live dial, remain available.

Use **Edit buttons > Menus** to change one list at a time. Each `source` can appear once. Omitted sources use `menu.select` and `menu.back`. The sources are `switches`, `ir`, `compression`, `shortcuts`, `pairing` and `bluetooth`. Compression opens from a Denon chooser button. Bluetooth belongs to the remote demo.

- `menu.select` selects the displayed item. `none` leaves rows visible and disables taps and Enter. A controller can still mark an individual row inactive or local only.
- `menu.back` goes up one level. `menu.close` leaves the menu even from a nested page. Every list keeps its exit, including an empty list.
- The controller supplies labels, IDs and available actions at runtime. A changed list or item cancels a held tap. [Equipment pairing](../live_room/pairing_menu.cpp) confirms the selected search ID. Device addresses, approvals and search results stay out of the layout.

## Equipment buttons

The Home ring accepts [Home Assistant switch and light buttons](../../docs/button-actions.md#bind-a-lamp), [lighting scenes](../../docs/button-actions.md#bind-a-lighting-scene) and Denon compression. An accessory binding uses `device: home_assistant`, `action: switch`, a public `target` role and an explicit `on` or `off` value. A lighting scene uses `action: activate_scene` and a `target` in `lighting_scenes`. It takes no `value`. The room validator checks the role and receiver guard after reading the page. Keep private entity IDs in the account file.

Use `"choose": true` to open a Denon Dynamic Compression list or `"value"` to request a specific level. Supply exactly one. To try both kinds of button, replace the contents of `pages/home.jsonc` with this object.

```json
{
  "top": { "device": "denon", "action": "compression", "choose": true },
  "right": { "device": "denon", "action": "compression", "value": "medium" },
  "bottom": "scenes",
  "left": { "device": "denon", "action": "compression", "value": "off", "label": "Movie" },
  "center": "play/pause"
}
```

Tap **DRC** at the top. The dial marks the current level and leaves out unsupported choices, such as Auto on DTS. Turn the knob or drag to scroll. Tap a level to apply it, or **Back** to cancel. Opening and scrolling leave the volume and compression alone. The list closes if the source, decoder or codec changes or the control becomes unavailable.

Tap **Medium** to request that compression level. Tap **Movie** for Off. Saving or previewing the layout sends nothing. In the offline room, the simulated Shield starts with a compatible soundtrack. On the [live PC puck](../../desktop/room_pc/README.md#use-the-dial), a tap can change the actual receiver. Keep the original level handy for a hardware trial.

The dial dims an unavailable button and shows a short reason.

| Indicator | What to check |
| --- | --- |
| No link, Standby | Check the connection and receiver power. Let an input or scene change finish. |
| No data, No DRC | Wait for a stable input and diagnostics that report Dynamic Compression. |
| PCM, Format, Mode | Check the incoming audio and listening mode. The initial support covers Auto, Stereo and reported Dolby or DTS decoder modes. |
| No LM, LM off | Dolby needs a confirmed Loudness Management setting of On. The dial leaves it alone. |
| No Auto | Choose a fixed level for DTS. |

[Denon's surround settings](https://manuals.denon.com/AVRX3900H/na/en/GFNFSYvdfworfs.php) depend on the soundtrack. The exact labels and controls on the installed receiver still need a [room check](../../docs/backlog.md#direct-receiver).

- Use `off`, `low`, `medium`, `high` or `auto`. These values apply to Dynamic Compression. Audyssey Dynamic Volume is separate.
- An optional `label` overrides the caption. Use 1-16 printable ASCII characters with at least one non-space character. Short labels fit the side positions best.
- Keep `scenes` on one ring position. The center retains its playback choices. To remove a button, use `"none"`.
- For compression use the role `denon`. The [parser](equipment_json.cpp) rejects addresses, extra fields and mixed IR and equipment definitions. The [typed button](equipment_button.h) holds the setting and any label override independently of pairing.

## Player keypad

Open the [full example](../../docs/examples/shield-keypad.json) or merge these fields into your existing pages in Webmin. On USB edit `top` in `pages/home.jsonc` and the keypad fields in `pages/keypad.jsonc`. The other controls keep their defaults.

```json
{
  "home": { "top": { "action": "page.open", "page": "keypad" } },
  "keypad": {
    "done": { "action": "page.back" },
    "top_left": { "action": "player.back" },
    "top_right": { "action": "player.home" },
    "transport": "pause",
    "regions": {
      "top_right": { "center": [159, -94], "radius": 35 },
      "done": { "center": [0, -178], "size": [160, 50] }
    }
  }
}
```

The [factory page](../../src/defaults/pages/keypad.json) lists all nine circles in row order. Use Webmin to swap actions or choose Hidden. Each visible circle action can appear once. Previous and Next use playback availability even if you hide the transport bar. The other circles use navigation availability. **Done** is always local.

In **Edit JSON**, `center` is an integer pixel offset from (233, 233). Positive x goes right and positive y goes down. The example moves Player Home from (345, 139) to (392, 139). Circles need a radius of at least 30. Done and transport use even `[width, height]` sizes of at least 144 by 44. Keep the whole shape inside the dial and clear of the other controls. A circle assigned `"none"` frees its space. Keep both bars clear even with transport hidden because the lower strip can show Bluetooth status. Omitting a coordinate or size uses the built-in layout for that field.

See [player navigation](../../docs/player-navigation.md) for the live Shield adapter, simulated Roku route and local menu behavior.

## IR buttons

An IR action lives directly in one of the four Home ring positions. Give it a short `label` for the dial and one `ir` source. Move the whole object to move a button. Changing its label leaves the command alone. The [full example](../../ir-buttons.example.json) uses these two forms in `pages.home`.

```json
{
  "left": {
    "label": "Menu",
    "ir": {
      "database": "OpenInfrared",
      "revision": "31929ce275a9addc79d13ef3ca559974ff89e4ec",
      "profile": "DVD/Panasonic/PAN-B0-00",
      "button": "TOP MENU/DIRECT NAV"
    }
  },
  "right": {
    "label": "Sample",
    "ir": { "carrier_hz": 38000, "timings_us": [560, -560, 560] }
  }
}
```

- **Catalog.** [Pick a button on the dial](../../docs/ir-catalog.md#link-an-ir-button-to-home) or supply the full revision, exact profile and case-sensitive key. The database remains external. The simulator displays the reference offline. Use the [resolver](../closet_ir/README.md#make-or-check-a-dial-button) to verify the command and see the catalog warnings.
- **Learned or custom.** Use one frame at 20,000-60,000 Hz, with 3-7,168 signed microsecond timings alternating positive marks and negative spaces. Each interval is at most 100,000 microseconds. The one-second limit excludes the optional trailing idle gap. The sample above is synthetic.
- **Privacy.** Local saves and recovery preserve both kinds. `puck_config export` keeps catalog references and their labels. It replaces a private frame and its label with `"none"`. Keep a private copy for transferring recordings.

Windows and the [P4 preview](../../desktop/firmware/README.md#try-ir-buttons) share tap handling. A tap logs the position and the catalog key or `Private frame`. The firmware includes the display label even for a private button. Only the Windows sidebar shows the private frame summary. No RF, IR or network command is generated. Keep Scenes accessible on the ring. Center and other pages retain their existing actions. The [manual pack exporter](../closet_ir/README.md#bind-home-positions-to-a-manual-pack) can match these positions to chosen trial numbers at build time.

## Dial themes

Edit `display.theme` in the same file as `pages`. Omit any field to keep its built-in appearance. This example changes the accent, reduces the large number and gives rectangular buttons tighter corners.

```json
{
  "display": {
    "theme": {
      "colors": { "accent": "#FFBB65", "highlight": "#482B22" },
      "fonts": { "readout": 36 },
      "button_radius": 9
    }
  }
}
```

The [amber viewer example](../../display.example.json) shows all options. Copy its `theme` object into `display` in a full config to style the interactive simulator. Colors use six hex digits after `#`. Exports use uppercase. The first four colors have one default each. The other colors override the usual differences between pages and controls.

| Key under `colors` | Used for |
|---|---|
| `text`, `secondary` | Primary text and icons, then supporting details and units |
| `accent`, `warning` | Active controls, progress and the dial marker, then warnings and mute |
| `background` | Center of the dial and full-page backgrounds |
| `button`, `highlight` | Ring sectors, tiles and keys, then selected tiles and prominent actions |
| `on_accent` | Text on a lit key and the thumb of an enabled switch |
| `track`, `border` | Empty meters, scroll tracks and inactive switches, then outlines and separators |

| Other theme key | Accepted pixels | Default |
|---|---|---|
| `fonts.label` | 16, 18, 20 | 18 |
| `fonts.scene` | 18, 20, 22, 24 | 22 |
| `fonts.readout` | 36, 48 | 48 |
| `button_radius` | Integer from 0 to 27 | 27 |
| `progress_height` | Integer from 2 to 10 | 5 |

[Webmin](../local_admin/README.md#display-theme) uses the same settings on the sign-in, upload and review screens. The signed simulator takes the values from the running P4. Its virtual PC panel uses the same stylesheet and locally packaged Montserrat typeface.

The renderer uses the Montserrat fonts compiled into both LVGL builds. `label` covers source, control and list labels. `scene` affects scene tile names. `readout` affects volume and the large player percentage. Long labels still get an ellipsis. Button rounding is capped by each control's original radius. The progress setting changes the horizontal bar. Hit areas, device icons, the desktop diagnostics panel and the black sleeping screen keep their existing behavior.

## Reuse

The `page_config` CMake target needs C++17, [ui/keypad.h](../../src/ui/keypad.h), [ui/radial.h](../../src/ui/radial.h), [ui/actions.h](../../src/ui/actions.h), [ui/action_names.h](../../src/ui/action_names.h), [ui/theme.h](../../src/ui/theme.h) and nlohmann/json. The page and theme parsers accept their respective JSON objects independently. The host owns file I/O, scene lookup, device connections and error reporting.

```cpp
// Pass the IDs in the same order as the scene list.
page_config::SceneIds ids;
for (const auto& scene : document.at("scenes"))
    ids.push_back(scene.at("id").get<std::string>());
auto pages = page_config::read(document.at("pages"), ids);
auto normalized = page_config::write(pages);
face.pages = pages.bindings;
face.list = {0, pages.bindings.settings.count()};
for (size_t i = 0; i < pages.buttons.size(); ++i)
    if (const auto* ir = std::get_if<ir_button::Button>(&pages.buttons[i]))
        face.pages.home.labels[i] = ir->label;
```

Read once when loading settings. The portable UI receives typed keys and display labels. The example shows default Home. For a scene-specific tap, look up the active [binding](home_bindings.h) using `pages.buttonAt(slot, pages.findHome(sceneId))`. For IR, `puck::irSlot(key)` gives the slot. The portable UI does no JSON parsing. For a new button, add a named action in [ui/action_names.h](../../src/ui/action_names.h) and its allowed position in [page_config.cpp](page_config.cpp), supply its drawing and tap behavior, and handle the resulting key in the host. Exercise it through [the headless dial test](../../tests/desktop/page_bindings.cpp).

For a theme alone, include [theme_config.h](theme_config.h) and compile [theme_config.cpp](theme_config.cpp). The adapter has no LVGL or equipment dependencies.

```cpp
const auto& display = document.at("display");
if (display.contains("theme"))
    face.settings.theme = page_config::readTheme(display.at("theme"));
auto normalizedTheme = page_config::writeTheme(face.settings.theme);
```

The parser supplies typed actions, layout geometry and menu bindings. Hosts supply the rows and handle selection. Existing files with `display.player_buttons` load through the legacy reader. Remove that field when supplying `pages`. The older ring value `play` retains its historical meaning of opening Scenes only in that legacy field.
