# JSON pages and scenes

The factory wheel already has [pages](../src/defaults/README.md#edit-one-page), [scenes](../src/defaults/scenes.json), [room policy](../src/defaults/room.json) and [display settings](../src/defaults/display.json). The factory pages now link to local screens and player commands. Home buttons, [picker tiles](../modules/page_config/README.md#scene-picker) and keyboard shortcuts can target a specific scene by ID. The [fixed screen layouts](../modules/page_config/README.md#scene-picker) now include the special modes. The [Settings layout and generated menus](../modules/page_config/README.md#settings-and-generated-menus) use named sections and row actions. The [maintenance buttons](../src/defaults/README.md#maintenance-buttons) compile separately. The [scene properties](#scene-properties) connect Denon, LG and Home Assistant goals to their readings. Keep one set of definitions for the physical panel, the P4 emulator and the Webmin dial.

## What runs today

For a working edit, change `regions.bottom` in `pages/home.jsonc` or `home.regions.bottom` in Webmin's **Edit buttons > Edit JSON**. Keep `home.bottom` set to `{"action":"page.open","page":"scenes"}`. This [supported region](../modules/page_config/README.md#home-tap-regions) makes the button smaller and moves its midpoint five degrees to the right of 6 o'clock.

```json
{ "radius": [150, 204], "angle": [145, 205] }
```

Tap (233, 411) to open Scenes. At (233, 375) you are inside the radial gap. At (135, 375) you are past the angular end. Neither gap opens Scenes. Swapping the action changes what the button does without changing its footprint.

For a fixed shortcut, put `{"action":"scene.select","scene":"shield"}` at `home.top`. The [action guide](../modules/page_config/README.md#links) covers player Home, local Home and returning to the previous page. The [keypad example](../modules/page_config/README.md#player-keypad) moves a circle and resizes Done. The [keyboard shortcut example](keyboard-shortcuts.md#store-the-trigger-beside-the-action) uses the same IDs.

`handset.open` shows the picture. `handset.press` runs [one installed key](full-remotes.md#bind-a-remote-key-to-home-or-a-shortcut) from Home or a keyboard shortcut. Changing that button in Remote layouts updates both. Use a [TV input goal](#check-the-lg-input) to wait for a specific HDMI port in a scene.

The [factory list](../rust/app/product/build.rs) names 20 dial files, including shortcuts and six generated menus. [Setup](../src/defaults/pages/setup/) has 12 more. Editing a live `.jsonc` file changes an existing layout. Adding a page ID or action still requires a build. See the [checks for each change](#checks-for-each-change) before growing the defaults.

| Round screen or state | In the current JSON | Still decided by code |
| --- | --- | --- |
| Home | Four ring actions, center transport, Full remote launcher, [per-scene changes](#change-home-buttons-by-scene), regions, [readouts and captions](../modules/page_config/README.md#readouts-and-list-layout), display flags and theme | Which scene is active, allowed actions, available player and live values |
| [Favorites](../modules/page_config/README.md#favorites) | Four [ring buttons](../src/defaults/pages/favorites.json), title, Back caption, tap regions and readouts. Link from Home or a shortcut | Center Back, available actions and equipment status |
| [Full remote picker](full-remotes.md#scene-remote-picker) | Role bindings, icons, captions, sectors and center Back in [handsets.json](../src/defaults/pages/handsets.json). Direct links from Home and shortcuts | Installed profiles, offline availability and saved views |
| [Handset viewer](full-remotes.md#using-the-remote) | [Header, Back, zoom, feedback and scroll track](full-remotes.md#move-the-viewer-controls) in [handset.json](../src/defaults/pages/handset.json). Handset artwork, polygons, assignments, transport, app visibility and minimum button size remain separate | Zoom cycle, scroll limits, delivery results, hit testing and saved positions |
| Scenes | Four tile sectors with fixed IDs or list positions, two navigation bars and links, center radius, All off, Cancel and Retry off | Navigation wins over sectors. The worker determines when a retry is possible. `select scene 2` follows list position |
| Player keypad | All nine circle bindings, Done and transport actions, circle and bar positions and sizes, keyboard follow mode | Slot count, caption styling and player availability |
| Settings | Ordered sections, [timer choices](../modules/page_config/README.md#timer-choices), row captions, list geometry, exit rectangle and bottom link | Availability, timer limits, scrolling and reset confirmation |
| [Network info](../modules/page_config/README.md#network-info) | [Readouts, signal placement, captions and Back button](../src/defaults/pages/network.json). Settings owns the menu entry. | Station readings, Webmin availability, URL, hint, build summary and local navigation |
| Browser and switches | Switch, IR and Bluetooth menu bindings, list and exit layout, labels, switch roles and IR references | Rows from remotes, profiles, commands, groups and roles |
| Choices, shortcuts and pairing | Menu sources, row and exit actions, list and exit layout, labels, keyboard triggers | Shared scrolling picker, available compression levels, detected keys, candidates and confirmations |
| Receiver-only dial, single-step trial, Bluetooth remote | Ring regions, receiver buttons, arm and cancel, connection states, exit and playback actions, readouts and captions | Mode selection, availability, arming, one-step limit and actual device control |
| Observer and playback | Readout positions, widths, visibility and captions, optional observer Settings button and rectangle, empty playback button list | Read-only enforcement, Settings permission and live fields |
| Dark and sleeping | Timers | A wake tap is consumed. Sleep and wake sources belong to the device |
| Setup, USB, LAN, update and review | [Factory buttons and USB-editable rectangles](../src/defaults/README.md#maintenance-buttons) and theme | [Maintenance panel](../rust/app/product/src/device/maintenance/view.rs), available transports, review data, local approval and recovery |

A Webmin dial is a rendering of the selected firmware page. The surrounding browser forms and simulator test controls are separate tools. They should consume the same saved settings and action choices, without becoming puck pages.

### Current scene coverage

Each of the 1-4 scenes has an ID and a label. It can set the playback owner, power, input and audio settings, including [conditional compression](#conditional-compression). Use `before` and `after_route` for switch groups. A group is a set of switch goals. The room file defines the roles, groups, shutdown guard, retry budget and initial defaults for new scenes. The actual HA entities and credentials stay in the local enrollment files.

The [live P4 scene picker](live-room.md#run-a-scene) and [rehearsal](../modules/room_sim/) use the same [Rust scene planner](../rust/app/policy/src/scene.rs). Live taps can change receiver power, input, audio and Home Assistant switches. The TV adapter reports power and cannot change it. Use a matching TV state or leave TV power alone. The [switch parser](../modules/switch_plan/) accepts `feedback: state`. An HTTP acknowledgement alone never confirms a setting.

The [Scenes page](../src/defaults/pages/scenes.json) defines the center button for each phase. The following fields belong beside its navigation and tile bindings.

```json
{ "center": "all off", "cancel": "cancel scene", "retry": "retry off" }
```

While a scene is pending, tapping Cancel stops further writes. A blocked shutdown offers Retry off. The three actions share `regions.center`. Set `cancel` to `none` to keep just a status display while running. The [page guide](../modules/page_config/README.md#scene-picker) covers the other bindings.

## Change Home buttons by scene

To open the Shield remote directly while watching Shield, choose **Edit buttons > Home** in Webmin. Set **Home for** to **Shield** and **Full remote** to **Open Shield**. **Preview draft** opens **Home / shield**. Switch to **Home** to compare. Apply the edit to keep it. Blu-ray and other scenes still open the picker.

For the same edit on USB, add the `by_scene` field to the existing `pages/home.jsonc` object. Use the ID from `scenes.jsonc`. Leave `full_remote` at its factory value outside `by_scene`.

```json
{
  "by_scene": {
    "shield": {
      "full_remote": { "action": "handset.open", "role": "shield" }
    }
  }
}
```

Only the listed buttons change. Moving a scene in the list leaves its buttons attached. A receiver input that matches one scene selects its buttons, even after a source change on another remote. If the scene checks the TV input, that port must match too. If [two presets use the same input](#compare-two-shield-presets), the puck waits for confirmation of a specific preset. During a transition, after a failed selection or without a matching scene, Home shows its ordinary buttons. Opening Home and previewing a layout never run a scene.

See [button inheritance and validation](../modules/page_config/README.md#home-buttons-by-scene) for hiding a button, restoring it and removing a scene.

## Runtime settings

You can [split the picker between LG and Shield](full-remotes.md#change-the-picker) or [open one role directly](full-remotes.md#open-one-remote-directly). You can [move the viewer controls](full-remotes.md#move-the-viewer-controls) on all four roles. A shared map drives [drawing](../rust/app/policy/src/pages/viewer.rs) and [touch handling](../rust/app/product/src/live/panel.rs). Use [`pages/settings.jsonc`](../modules/page_config/README.md#timer-choices) to change the available timeouts. The selected times stay in `display.jsonc`.

### Checks for each change

- Keep [factory JSON](../src/defaults/), live and template JSONC files on the puck volume, and Webmin on the same parser. On the emulated P4, apply a valid edit, reject an invalid one, reboot and restore just the edited page or section. A preview sends no equipment requests. Preserve other pages, private settings and pairings.
- Keep [page registration](../rust/app/product/build.rs), [file pairs](../rust/app/product/src/config/files.rs) and Webmin reset choices in sync. Check the exported file with comments against 8 KiB and the compact saved record against 16 KiB. Compacting the output of `puck_config.exe defaults` with JSON-21 gave 10,526 bytes including 8,472 for `pages`. Adding the Shield launcher override above gave 10,606 bytes. The remaining 5,778 bytes must also fit other bindings, scene edits and [changed setup layouts](../rust/app/product/src/device/wheel.rs). Exercise a customized wheel before growing the defaults.
- Check the finished update image against the [app slot](../hardware/partitions.csv) separately from [USB storage](firmware-updates.md#usb-drive-mode). Layout 3 provides 6 MiB per app. The earlier JSON-21 ESP-EMU trial used 4,067,328 bytes on the old layout. The full Montserrat web font takes 111,874 bytes in flash with gzip, down from 243,180. Measure the hardware build separately.
- Keep protocol details, retry decisions, reset confirmation and installation approval in code. Never repeat a one-shot key after uncertain delivery. Use the existing typed actions, layout checks and scene worker. The JSON selects supported behavior. It cannot execute code or supply evidence that a command worked.

## Split the dial between two scenes

[Try this two-source layout](examples/shield-keypad.json) in the [P4 preview or native simulator](../desktop/firmware/README.md#try-the-player-keypad). Shield comes first in the scene list. The picker puts Blu-ray on the left and Shield on the right. Reverse the list and the two tiles stay put. The two halves use the entire ring, including the lower corners. Home, Settings and the center button still take priority.

In **Edit buttons > Scenes**, assign the upper tiles, set both lower tiles to **Hidden** and choose **Split left / right**. Preview and apply. **Reset angles** restores the four quarters without changing the assignments.

On USB, merge these fields into `pages/scenes.jsonc`. Keep the other region settings and center actions. Angles run clockwise from 12 o'clock. The left half starts at 6 o'clock and ends at 12.

```json
{
  "top_left": { "action": "scene.select", "scene": "disc" },
  "top_right": { "action": "scene.select", "scene": "shield" },
  "bottom_left": "none",
  "bottom_right": "none",
  "regions": {
    "top_left":  { "angle": [180, 0] },
    "top_right": { "angle": [0, 180] }
  },
  "top": { "action": "page.open", "page": "home" },
  "bottom": { "action": "page.open", "page": "settings" }
}
```

- In the example, the top of Home opens Keypad. Its player Home key sends `player.home` to the selected source. Done opens the puck's Home page.
- The bottom of Home opens Scenes. The bottom of Scenes opens Settings. The Settings exit uses `page.back` to return to Scenes.
- On the factory wheel, `"select scene 2"` follows the second entry. You can combine numbered and fixed tiles if they point to different scenes. [Edit buttons > Scenes](../modules/page_config/README.md#scene-picker) can swap occupied tiles. Restore just the Scenes page to get the original assignments back.

## How the pages fit together

- **Actions.** Extend [the shared vocabulary](../rust/app/policy/src/model/keys.rs) and [page parser](../rust/app/product/src/config/pages.rs). Each name has typed arguments, a caption or icon, allowed contexts and a handler. Feed the same options to the dial, keyboard and Webmin picker. Keep equipment bindings, IR references and learned frames as typed values. An explicit `{"action":"scene.select","scene":"shield"}` always targets Shield. `player.home` goes to the selected source, `page.open` opens a local page and `page.back` pops one local level with Home as the fallback.
- **Regions.** A named slot uses the geometry in a shared layout. Allow a custom sector, circle with a center point, or rectangle for fixed controls. Resolve all three into one draw and tap map. Reserve header and exit space before filling tiles. Clip rows and touches to the same scrolling window. A drag belongs to one control until release. A gap or disabled control never forwards a tap.
- **Dynamic lists.** `menu.select` already binds to the displayed item. The [Rust touch handler](../rust/app/policy/src/gestures.rs) receives events from the [face adapter](../rust/app/policy/src/model/mod.rs) and checks the list revision and row identity across a press. Keep scroll position, item IDs and highlights transient.
- **Validation.** Resolve links after loading all files. Reject duplicate IDs, unknown actions, missing targets, conflicting regions and trapped navigation. Allow loops with an exit. Every normal page needs a way back that still works with all equipment offline. Verify the largest factory configuration against the [8 KiB per file and 16 KiB combined limits](../rust/app/product/src/config/files.rs) before expanding the defaults.
- **System screens.** The [build step](../rust/app/product/build.rs) fixes the action and caption for each control. The [layout checks](../rust/app/product/src/config/setup.rs) apply to compiled defaults, USB edits and restored records. Only the active firmware prompt can authorize an operation. Editing a page, assigning a shortcut or sending a Webmin tap cannot manufacture an approval. Sleep, read-only and trial restrictions still apply to every handler.

## Scene properties

A scene sets one value per property. The [room compiler](../rust/app/policy/src/documents/properties.rs) resolves each observation and, for writable properties, its setter. The saved files keep your property names, including in a scene draft. The equipment controllers receive typed targets.

| Short form | Built-in property | Setter | Feedback |
| --- | --- | --- | --- |
| `input` | `receiver.input` | Denon input | Main-zone input, with source codes such as `MPLAY` normalized to Media Player |
| None | `tv.input` | Read only | Exact foreground port ID from the LG TV while powered on |
| `audio.compression` | `receiver.compression` | Denon compression | Usable compression reading on the selected input |
| `subscenes.*.set.sub_a` | `sub_a` | Home Assistant switch | State from the same switch role. Every configured switch gets its own binding |

### Check the LG input

To wait for HDMI-CEC when selecting Shield, merge this example into the Shield object in `scenes.jsonc`. Keep its existing Denon `input`. If the scene already has `ensure`, add `tv.input` inside it.

```json
{ "ensure": { "tv.input": "HDMI2" } }
```

Replace `HDMI2` with the [port ID the LG reports](full-remotes.md#select-an-lg-tv-input) for the cable from the receiver. IDs are case sensitive and use 1-64 letters, digits, hyphens or underscores. Two ports can share a label. The factory scenes leave the ID unset.

The check never wakes the TV or changes its input. `"tv": "on"` still asks for power separately. Use `"tv": "leave"` to leave power alone. A scene that turns the TV off cannot require a port.

After the Denon input matches, the worker waits for fresh confirmation from the TV before `after_route` groups and audio settings. The dial distinguishes **TV input unknown**, **TV input differs** and **TV app active**. Cancel the scene or let it time out to stop waiting. A late match cannot resume the remaining steps. A later app or port change also blocks [player keys](player-navigation.md#decide-once-per-press).

To rehearse offline, use the [planner](#compare-two-shield-presets) with `--goals shield shield disc`. The first scene seeds the simulated TV port. Give Disc a different ID to see a mismatch, or start with a scene without an ID to see unknown feedback.

### Compare two Shield presets

For a quick test, copy the [defaults](../src/defaults/), including the `pages/` subdirectory, into a temporary directory. In `scenes.json` replace the fourth tile (Phone) with this object. Leave the existing Shield tile in place. For a USB copy, edit `scenes.jsonc` instead. The example needs no new entries in the room file.

```json
{
  "id": "night",
  "label": "Late night",
  "receiver": "on",
  "tv": "on",
  "playback": "shield",
  "after_route": ["audio_on"],
  "ensure": { "receiver.input": "MPLAY", "receiver.compression": "high" }
}
```

From the checkout root, substitute the directory containing the edited files for `.\trial`.

```powershell
.\build\Release\puck_plan.exe --config .\trial --goals shield shield night disc
.\build\Release\puck_plan.exe --config .\trial shield night night
```

The first command compares all three targets with **one simulated Shield snapshot**. It sends nothing, calls no equipment adapter and saves nothing. Both Shield presets match the input and both subwoofers. Only one matches compression. The Blu-ray row shows a different input and unknown compression because the Shield's signal cannot establish the disc's audio settings. With no scene IDs, `--goals` compares every target with the simulated startup state. The first ID seeds power, input and switches. The mock receiver supplies its own initial audio readings.

The second command runs the offline rehearsal. Expect one Compression High request and no outlet writes. Selecting Late night again needs no write. Try `--switch sub_b lost` with `--goals` to see why a matching A cannot prove B's state.

### Optional names in room.jsonc

Add a `properties` member to the room object to give a binding a reusable name. These are all supported setter and feedback pairs. Use the built-in `tv.input` directly for the read-only TV check. Each `target` is a switch role from the same file. The local Home Assistant enrollment resolves that role to a private entity ID.

```json
{
  "properties": {
    "source": {
      "set": { "device": "denon", "action": "input" },
      "read": { "device": "denon", "field": "main_zone.input" }
    },
    "drc": {
      "set": { "device": "denon", "action": "compression" },
      "read": { "device": "denon", "field": "signal.compression" }
    },
    "front": {
      "set": { "device": "home_assistant", "action": "switch", "target": "sub_a" },
      "read": { "device": "home_assistant", "field": "state", "target": "sub_a" }
    }
  }
}
```

Now the Late night tile can use `"ensure": {"source":"MPLAY","drc":"high"}`. In `audio_on.set` you can replace `"sub_a":"on"` with `"front":"on"`. Switches stay in groups so the same timing, ordering, conflicts and power guards apply. In Webmin, save room declarations before referring to them in Scenes. On USB you can apply related files together.

- A property name uses 1-64 lowercase letters, digits, periods, hyphens or underscores. A built-in name cannot point elsewhere. Each `set` and `read` pair must match one of the examples, including the same outlet role on both sides.
- Use one spelling per goal. For example, delete `input` before adding `receiver.input` in `ensure`. Use a recognized Denon input in `ensure`. The short `input` also accepts custom simulator routes. Compression choices are `off`, `low`, `medium`, `high` and `auto`, subject to the signal.
- A matching observation skips a write. After dispatch, a read started before the command cannot confirm it. The worker waits for feedback even after a lost reply. Missing data stays unknown. An unavailable optional audio control can be skipped before dispatch. A required outlet still blocks dependent power changes.
- **Live scope.** The [P4 controller](../rust/app/product/src/live/scenes.rs) checks adapter availability and feeds fresh observations to the worker. Missing required links block the scene. Remote keys, volume turns and lighting scene requests stay outside its retry loop.

## Conditional compression

Use `rules` to pick a compression level from the codec that the Denon reports on the selected input. For example, replace the Blu-ray object in a copy of [scenes.json](../src/defaults/scenes.json) with the following tile. It keeps the audio group and the other audio settings. Remove the fixed `audio.compression` or `ensure` compression goal before adding the rule. The factory scenes still use fixed levels.

```json
{
  "id": "disc",
  "label": "Blu-ray",
  "playback": "disc",
  "tv": "on",
  "receiver": "on",
  "input": "Blu-ray",
  "after_route": ["audio_on"],
  "audio": { "mode": "auto", "loudness": "on", "dynamic-volume": "off" },
  "rules": [
    {
      "when": "after_route",
      "if": { "device": "denon", "field": "signal.codec", "equals": "DTS-HD MA" },
      "then": [{ "ensure": "receiver.compression", "value": "high" }],
      "else": [{ "ensure": "receiver.compression", "value": "low" }],
      "unknown": "skip"
    }
  ]
}
```

In Webmin, use **Edit scenes** and **Edit JSON** to change the rule. The form shows **By codec** and preserves both branches when you edit other fields. On USB, change the same tile in `scenes.jsonc`.

### What the rule means

1. The worker completes the prerequisites, power checks, input selection and `after_route` switch groups. A rule cannot change an outlet, power or input, or bypass a required [switch check](switch-subscenes.md).
2. It reads `signal.codec` for the current route. The sample must be at least as recent as the selection and the last input and receiver power changes. A freshly confirmed input alone cannot make old diagnostics current. The comparison ignores ASCII letter case and repeated spaces. Punctuation matters.
3. A match picks `then`. A known, different codec picks `else`. If the reading is missing or stale, the worker waits up to one `scene_worker.timeout_ms` interval. At that point `"unknown": "skip"` leaves compression alone and continues. `"unknown": "fail"` stops the scene. Neither option reverses completed steps.
4. The chosen level joins the regular audio settings. A matching value needs no write. If the receiver cannot offer that level for the signal, the log reports a skipped adjustment. A sent adjustment needs confirmation. Retries keep the same level even if the soundtrack changes. `scene_worker.max_attempts` includes the first write. Selecting a scene again starts a new decision and cancels unsent work from the previous selection.

The current format allows one rule per receiver-on scene. Supply all five fields as shown. Each branch accepts a single compression goal or `[]` for no change. At least one branch needs a goal. You can use [a named compression property](#optional-names-in-roomjsonc) such as `drc`. Use `off`, `low`, `medium`, `high` or `auto`. The rule cannot run a script, call another rule or send a one-shot action.

### Try it offline

Put the public settings files and `pages/` directory in `.\trial` as in the [preset example](#compare-two-shield-presets). After changing the disc tile, run these commands from the checkout root.

```powershell
.\build\Release\puck_plan.exe --config .\trial --goals shield disc
.\build\Release\puck_plan.exe --config .\trial --goals disc disc
.\build\Release\puck_plan.exe --config .\trial shield disc disc
```

The first preview shows an unknown codec for the requested route. The second sees DTS-HD MA and explains the High choice. The rehearsal changes input and requests High once. Both outlets stay on and the second selection needs no writes. Change `equals` to `Dolby Digital` to exercise the Low branch. Set `playback` to `none` with the mock receiver to exercise the unknown policy.

The [live firmware test](../tests/standalone/check_scenes.mjs) runs this rule with loopback Denon and Home Assistant servers. It supplies a delayed Shield reading after the input change and checks that only the fresh Blu-ray codec chooses compression. No saved room connections are used.
