# Factory configuration

These files define what a **new build** starts with and what **Restore defaults** brings back. The [maintenance buttons](#maintenance-buttons) are built separately.

| Source | Part of the version 4 configuration |
| --- | --- |
| [room.json](room.json) | Version, starting scene, [live Denon ceiling](../../desktop/room_pc/README.md#use-the-dial), simulated volume range, named switches, reusable groups, guard, delays and retry policy |
| [scenes.json](scenes.json) | The ordered `scenes` array with names, player, power, input and audio targets. See [scene properties and readbacks](../../docs/json-controls.md#scene-properties) |
| [pages/](pages/) | [Home](pages/home.json) actions and [tap regions](../../modules/page_config/README.md#home-tap-regions), [scene tiles](../../modules/page_config/README.md#scene-picker), [keypad buttons and regions](../../modules/page_config/README.md#player-keypad), [Settings sections and menus](../../modules/page_config/README.md#settings-and-generated-menus) and [special modes](../../modules/page_config/README.md#special-modes) |
| [display.json](display.json) | The `display` object with timers, visibility, colors, fonts and control styles |

The desktop build embeds these files in the program. It combines them and validates them with the same [scene](../../README.md#define-the-scene-picker) and [page](../../modules/page_config/README.md) parsers used for local configurations. The [emulated P4](../tests/esp_idf/README.md) compiles the presentation fields, scene and audio targets, retry policy, starting scene and volume range into firmware. It uses named actions and has no equipment clients. Rebuild after editing any of these files. Keep credentials, addresses and personal IR captures out of this directory.

**Switch groups.** `audio_on` and `audio_off` share the two subwoofer roles `sub_a` and `sub_b`. `receiver_guard` requires both off before changing receiver power. See the [lamp example and fault rehearsals](../../docs/switch-subscenes.md) for optional switches. Only the local `home_assistant` section holds household entity IDs. The worker uses simulated switches.

`demo.initial_scene` seeds the simulated receiver power, input, TV and switches at boot. Home observes the room without applying the preset or its sound preferences. Set it to `"disc"` to start partway through a Blu-ray movie, or `"off"` to start in Scenes.

## Maintenance buttons

[pages/setup/](pages/setup/) has one array of buttons per screen. [menu.json](pages/setup/menu.json) defines the startup choices, [review.json](pages/setup/review.json) the firmware offer and [settings.json](pages/setup/settings.json) the local Apply and Cancel buttons. The build embeds these as the recovery layout.

**Try moving Open dial.** In the [updates simulator](../../desktop/firmware/README.md#usb-wheel-settings), choose **USB drive > Edit settings** and open `pages/setup/menu.jsonc`. Replace the `room` entry, leaving the other three buttons in place.

```json
{ "action": "room", "label": "Open dial", "center": [0, 184], "size": [170, 46] }
```

Choose **Save files > Eject drive**. Check for `setup` in the local review and tap **Apply**. After restart Open dial is at (233, 417). To undo just this page, copy `pages/setup/menu.template.jsonc` to `pages/setup/menu.jsonc` and approve again. The original center is (233, 380).

- Edit `center` and `size` in whole pixels. The origin is the middle of the dial, with positive x to the right and positive y down. The file comments give the vertical limits for each screen. The entire button must fit inside these limits and the dial. Use a height of at least 44 and a width of at least 112 or 11 pixels per label character, whichever is larger.
- Keep all actions and their original labels. The [validator](../../modules/setup_layout/setup_layout.cpp) checks the same geometry at build and import. Buttons cannot overlap. Back on the details screen must also stay clear of Verify & install on the review screen.
- The [local panel](../../hardware/main/updates/panel.cpp) keeps the current layout until restart. Even when moving Apply, tap the existing button to accept the edit. Ordinary dial bindings, shortcuts and Webmin cannot invoke these actions or change setup layouts. The [live PC profile](../../desktop/room_pc/README.md#edit-the-usb-settings) validates and preserves the files. Use the updates simulator to operate the setup panel.
- One approval saves related setup and dial edits together. Only customized setup pages take space in the 16 KiB wheel record. If it is unreadable, the puck boots with built-in controls so the USB drive remains reachable. **Restore defaults** clears the saved layout along with the rest of the wheel. Wi-Fi and equipment links stay in place.

## Edit one page

[pages/home.json](pages/home.json) is the reserved entry page. A file contains the page itself. For example, `"center": "play/pause"` is a field at the top of the Home file. Here is where to change it.

| Where | Home | When it takes effect |
| --- | --- | --- |
| Factory source | [pages/home.json](pages/home.json) | Rebuild to change the embedded default |
| USB storage | `pages/home.jsonc` | Save, eject and approve on the dial |
| [Live PC](../../desktop/room_pc/README.md#edit-the-usb-settings) | `pc_usb/pages/home.jsonc` | Choose **Reload settings** or restart |
| Webmin | **Edit buttons > Home** or `home.center` in **Edit JSON** | Preview and apply the layout |

Change `"center"` to `"pause"` to make the middle tap pause only. To undo just this edit, copy `pages/home.template.jsonc` over `pages/home.jsonc` and apply again. Each live file has a read-only template generated from the build. In the [P4 simulator](../../desktop/firmware/README.md#usb-wheel-settings), choose **USB drive > Edit settings**, select Home, then **View template > Copy to live file**. In Webmin, open **Edit buttons > Restore defaults**. Choose **Home**, a different page, a menu, **Shortcuts** or **All pages and shortcuts**. A single choice keeps other draft edits. If you are editing raw JSON, choose **Show form** first for a partial reset. A full reset can replace even a broken JSON draft. Preview and apply to save. **Cancel** leaves the saved layout alone.

| Factory source under `pages/` | What it controls |
| --- | --- |
| [home](pages/home.json), [scenes](pages/scenes.json), [keypad](pages/keypad.json) | Home controls and [readouts](../../modules/page_config/README.md#readouts-and-list-layout), scene picker buttons and player keys. Define the actual activities in [scenes.json](scenes.json) at the root. |
| [favorites](pages/favorites.json) | [Four extra buttons](../../modules/page_config/README.md#favorites), tap regions, title and center Back. Open it with a Home button or a keyboard shortcut. |
| [handsets](pages/handsets.json) | [Full remote picker](../../docs/full-remotes.md#change-the-picker) positions, role links, captions and icons. Set up the actual profiles under `remotes` in [room.json](room.json). |
| [handset](pages/handset.json) | [Viewer controls](../../docs/full-remotes.md#move-the-viewer-controls) shared by every full remote. Swap Back and zoom or move the title, feedback and scrollbar. |
| [settings](pages/settings.json) | Section order, captions, row size, exit position and links to menus |
| [network](pages/network.json) | [Network info](../../modules/page_config/README.md#network-info) captions, signal bars, connection and build readouts, Back button and tap area |
| [menu_switches](pages/menu_switches.json), [menu_ir](pages/menu_ir.json), [menu_compression](pages/menu_compression.json), [menu_shortcuts](pages/menu_shortcuts.json), [menu_pairing](pages/menu_pairing.json), [menu_bluetooth](pages/menu_bluetooth.json) | Row size, title, exit rectangle, selection and exit actions for lists whose entries come from the running puck. Keep each `source` matched to its filename. |
| [shortcuts](pages/shortcuts.json) | Keyboard bindings as an array |
| [receiver](pages/receiver.json), [remote](pages/remote.json), [step](pages/step.json), [observer](pages/observer.json), [playback](pages/playback.json) | Controls, readout positions, visibility and captions in special modes, including the read-only playback view |

The filenames identify built-in pages. Adding a file does not create a screen. Webmin and flash use one `pages` object. Each file supplies its namesake field, and the `menu_` files supply entries in `menus`. This lets the reader validate navigation and scene IDs across files before applying anything. The running firmware supplies status values, list entries, scrolling and confirmation logic.

## Inspect or customize a build

From the checkout root, print the embedded settings or save a complete, editable copy.

```powershell
.\build\Release\puck_config.exe defaults
.\build\Release\puck_config.exe defaults | Set-Content -Encoding utf8 candidate.local.json
.\build\Release\puck_config.exe switches candidate.local.json
.\build\Release\puck.exe --config candidate.local.json
```

A normal launch loads `config.local.json` if present. A missing file or a file with only connection settings uses the built-in wheel. Editing a local copy needs no rebuild. [config.example.json](../../config.example.json) is a separate example with connection placeholders. Changing it has no effect on startup or reset.

## Restore the wheel

On the normal simulator, choose **Scenes > Settings**, scroll to **Restore defaults** and confirm. **Cancel** keeps your edits. A successful reset restores the factory buttons, scenes, display and timing. The dial reads the current equipment again. It leaves the volume, playback and existing switches alone. A preview or connected viewer cannot reset files. The [board simulator](../../desktop/firmware/README.md#save-display-settings) also clears the saved display record in P4 flash. **Restart** reloads the original samples with any saved display choices. Reloading the tab starts with fresh flash. The RAM fixture keeps everything in memory.

For a saved layout that hides Settings or fails validation, close the app and run the tool in the folder containing `config.local.json`. The first command previews changes. The second saves them.

```powershell
.\build\Release\puck_config.exe restore-defaults
.\build\Release\puck_config.exe restore-defaults --save
```

The desktop preserves device connections and separate IR libraries. A reset replaces the Home button assignments, including any linked or embedded IR codes. The previous valid **saved** wheel is kept in `config.previous.local.json`, including those private buttons. To undo before the next save, run `.\build\Release\puck_config.exe restore --save` and reopen the simulator. An unchanged file or an invalid layout leaves the existing backup alone. If the local file is unreadable or contains invalid JSON syntax, fix it first so connection data can be preserved.
