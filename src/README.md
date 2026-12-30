# Round LVGL dial

`FaceView` embeds a 466 x 466 dial in an LVGL parent. Give it a `Face` snapshot and a callback that accepts a `Key`. The host owns the display, pointer input, clock and handling of each key. All UI calls run on the LVGL thread.

## Embed in ESP-IDF

Keep the sibling [rust](../rust/README.md) directory, install its pinned toolchain and add this folder to `EXTRA_COMPONENT_DIRS` before including ESP-IDF's project file. With the folder named `src`, use `PRIV_REQUIRES src` in the consuming component and include `face.h`. The manifest pins LVGL 9.5.0. Enable the fonts listed below, initialize the display and create `FaceView` on the LVGL thread. The component depends on LVGL and needs no desktop app, device adapters or emulator.

[Run the standalone ESP32-P4 demo](tests/esp_idf/README.md) to try a RAM display and an LVGL pointer on the emulated CPU. Its sample inputs and UART driver live under `tests/` and stay out of the reusable component.

## Embed in a C++17 project

Use sibling `src/` and `rust/` directories. Install [the pinned toolchain](../rust/README.md#prepare-once) and Python 3.11+. Configure your own [LVGL 9.5.0](https://github.com/lvgl/lvgl/releases/tag/v9.5.0) target first. Enable Montserrat sizes 14, 16, 18, 20, 22, 24, 28, 32, 36 and 48. The Windows sidebar also uses size 12.

```cmake
# After creating the lvgl::lvgl target
add_subdirectory(src)
target_link_libraries(my_app PRIVATE puck_face)

# Optional off-screen example with a simulated touch driver
add_executable(face_example src/tests/press_release.cpp)
target_link_libraries(face_example PRIVATE puck_face)
```

With no LVGL target, the same directory builds only `puck_core`. It contains the plain C++ model, playback and power rules, and touch geometry.

After initializing the LVGL display and pointer driver, create a view for the lifetime of the parent. LVGL owns its child widget. Keep the C++ binding and callback alive until the parent is deleted.

```cpp
#include "face.h"

puck::Key pending = puck::Key::none;
puck::FaceView dial(lv_screen_active(), 0, 0, [&](puck::Key key) {
    pending = key;
});
puck::Face model;
model.source = "Example";
model.showDb(-40.0);
model.controls.volume = true;
dial.show(model);
```

The view copies the snapshot. Update the model in the host and call `show` again after handling a key or receiving a reading. Keep network calls outside the callback. The example above assumes these local variables are in the function that runs the UI loop. [press_release.rs](../rust/app/panel/examples/press_release.rs) shows the complete display and pointer lifecycle. Buttons activate on release. A drag or a page change cancels the tap. A dark screen wakes on first contact and consumes that touch.

## Arrange the buttons

Assign `model.pages` before calling `show`. A host can use the [portable defaults](../rust/app/policy/src/dial.rs) directly or load them from the optional [JSON adapter](../modules/page_config/README.md). The Home ring runs clockwise from the top. The picker uses the top row first. The example swaps the first two tiles while keeping the same two scene definitions.

```cpp
using puck::Key;
model.pages.home.ring = {Key::scenes, Key::mute, Key::next, Key::previous};
model.pages.scenes.tiles = {Key::scene2, Key::scene1, Key::none, Key::none};
model.sceneTiles[0] = {"Cinema", puck::Scene::shield, true};
model.sceneTiles[1] = {"Late night", puck::Scene::shield, false};
dial.show(model);
```

Supply `sceneTiles` in scene definition order, including for Home shortcuts. The label, player icon and selected state belong to the destination. The callback receives `Key::scene1` through `Key::scene4` for that destination regardless of where it was drawn. An empty target disables the tap. Use `Key::play` for play/pause, `Key::playOnly` for play and `Key::pauseOnly` for pause. The host can use `changesPlayback(key, playing)` to avoid toggling an already satisfied request. The shared UI never parses JSON or sends commands.

For a Home IR shortcut, call `model.setIrButton(i, label)`. This pairs the tap with its short name. See [the optional pack lookup](../modules/closet_ir/README.md#bind-home-positions-to-a-manual-pack) for a build-time source of labels and command data. The positions run clockwise from zero at the top. On that key, use `puck::irSlot(key)` to look up the host's choice. The view only holds labels. An empty label disables the tap.

## Theme

Set `model.settings.theme` before calling `dial.show(model)`. Each face carries its own colors and sizes. For example, `model.settings.theme.accent = 0xffbb65` changes the active controls and meter. [Theme](../rust/app/policy/src/model/layout.rs) is plain C++ and the default appearance requires no setup. Choose from the [compiled font sizes and supported style ranges](../modules/page_config/README.md#dial-themes). The desktop host can read `display.theme` with the optional JSON adapter. The P4 test fixture embeds the [same factory theme](defaults/display.json) during its build.

## Navigation and settings

Use `Face::view` to select `View::home`, `View::scenes` or `View::settings`. `Face::active` identifies the confirmed player. Set `selected` on the current tile for the checkmark. The host handles the navigation keys and decides how to start a scene. Set `audio` and `video` from the active route. Use `detail` for a song title or status in place of the video line. Call `showPlayback` after assigning `settings` so elapsed or remaining time follows the selected preference.

Set `face.pages` and the available sections, then call `face.syncSettings()` before showing Settings. It expands `display.rows`, skips unavailable sections, and clamps the saved scroll position. Call it again after changing capabilities or layout. See [Settings and generated menus](../modules/page_config/README.md#settings-and-generated-menus) for the JSON format.

- `face.hasSwitches` enables the [switch menu](../rust/app/product/src/sim/switches.rs). `face.hasRemotes` exposes the IR browser shortcut.
- `face.hasPairing` enables [Pair equipment](../rust/app/product/src/live/pairing.rs) when discovery is available.
- The [shortcut menu](../rust/app/product/src/sim/keyboard.rs) enables `face.hasShortcuts` when configured. Pass a save callback for the complete shortcut list. Set `canListen` to `false` for manual selection.
- Set `face.displaySave` to `DisplaySave::ready` to offer **Save display**. On `Key::saveDisplay`, store the six values in `face.settings`. Use `DisplaySave::saved` for the inactive check mark or `DisplaySave::failed` for retry. Return to `ready` after an edit.
- Set `face.restore = Restore::ready` to offer **Restore defaults**. On `Key::restoreDefaults`, switch to `Restore::confirm` and suppress scrolling. Cancel returns to the list. Handle `Key::confirmDefaults` only while confirming. Reload the [factory settings](defaults/README.md) or show `Restore::failed` for retry.

For smooth scrolling use `list.turnSettings(detents)` for the knob. Bind `FaceView::onSettingsScroll` to apply `list.scrollPixels(delta)` and show the updated face. The list stores the first row and the pixel offset within it. Pass a tapped display key to `settings.cycle(key)`. Feed updated timers to `Power::update`.

For `View::choices`, `View::shortcuts` and `View::pairing`, save the previous list in `choices.previous` and supply `choices.title` and `choices.rows`. Set `list.count` to the number of rows. `choices.current` holds the zero-based selection (-1 if unknown). `View::browser` and `View::switches` use up to four visible `menu.rows` and whole-row scrolling. Set `menu.source` for a browser other than IR.

A `MenuRow` with `opens = true` accepts taps when its template allows selection. Use `face.selectedRow(key)` to resolve a tap or [Enter](../rust/app/policy/src/routing.rs), including a partially visible fifth row. A negative result means no selection. Set `id` for items that can move, and increment `face.listRevision` when replacing the list. Keep IDs stable during ordinary status refreshes. Handle `Key::back` for one level and `Key::closeMenu` to exit directly. The [controller](../rust/app/product/src/room/audio.rs) retains the typed values and checks current equipment state.

Keep a pointer pressed across move samples and release it at the final coordinates. A list row activates only on release over the same option. Dragging more than 10 display pixels cancels the tap. Settings follows the finger, including partial rows. Hosts without a pixel callback and paged menus use whole-row keys. A finger held across navigation or wake cannot scroll or select an option on the new page.

For a read-only main dial, set `face.observer` to the source label and leave the view at its default. Use `face.mediaFormat` for an optional, labeled player format on the lower ring. This keeps the incoming signal and HDMI fields available in the center. Leave the ring label empty when the player is unknown. The main dial honors `settings.volumeRing` and `settings.showVideo` for the meter and HDMI line. The host decides which audio and player format labels to supply. This lets a viewer hide a codec while keeping standby or playing status visible.

Set `face.observerSettings = true` to replace the observer's lower-ring icon with a Settings button. Handle `Key::settings` and `Key::home` in the host and keep `face.observer` set on both pages. With Settings on the lower ring, the observer draws `face.mediaFormat` under the source label on the upper ring. Keep the current view, settings and list position when new readings arrive. The default observer has no buttons.

For a read-only playback page, set `face.observer` to the source label and `face.view = View::playback`. Use `face.source` for the player state, `detail` for an optional title, and `audio` and `video` for two format lines. Call `showPlayback` with a known position and duration to fill the progress arc and time. With no end time, the page shows `notice` or a dash. The host supplies fresh readings and resets missing fields. This page has no active keys.

For a single downward step, set `face.view = View::step`. Supply the reported level with `showDb`, the status in `face.audio` and the target text in `face.detail`. Only the lower sector emits `Key::quieter`, and only while the host sets `face.controls.volume`. The host owns arming, timeouts and equipment access.

## Directional keypad

Set `face.view = View::keypad` and use `face.source` for the destination or mode. Enable `controls.navigation` for the four arrows (`Key::navUp`, `navRight`, `navDown`, `navLeft`), OK (`Key::select`), Back and Home. Enable `controls.playback` independently for Previous, Next and Play/Pause. Either group can be disabled while the other stays active.

Use `face.playerFilter.block(Key::next)` to disable a player action on Home, Favorites and the keypad, even if a layout moves the button. Start with a fresh `PlayerKeyFilter` when the player changes. A device with separate Play and Pause commands can allow `Key::playOnly` and `Key::pauseOnly` while blocking the toggle (`Key::play`).

The [keypad page](../rust/app/policy/src/pages/controls.rs) and touch handler share the [button positions](../rust/app/policy/src/pages/keys.rs). Gaps are inert. A touch emits one key until release. To show feedback, set `face.highlight` to the pressed key and clear it on the host's next update. The host decides where to send the key and what Back and Home mean.

## Bluetooth remote during a LAN outage

Use `View::remote` with a fresh `Face`. Set `source` to a short destination name, `detail` to the connection status and `notice` to a brief sent-key message, if needed. [The page](../rust/app/policy/src/pages/controls.rs) only emits actions. Your host owns pairing and routing.

| `Face::remote` | Center action | Bottom action |
| --- | --- | --- |
| `RemoteState::unpaired` | `Key::settings` | `Key::settings` |
| `RemoteState::saved` | `Key::connectRemote` | `Key::settings` |
| `RemoteState::ready` | `Key::useRemote` | `Key::settings` |
| `RemoteState::active` | `Key::play` | `Key::back` |

Only the active page with `controls.playback` enabled exposes Play/Pause, Previous and Next. Keep the combined Play/Pause label when playback is unknown. The UI has no dependency on a Bluetooth stack.

## Add a page

1. Describe only the input fields the new view reads in [pages.rs](../rust/app/policy/src/pages.rs). The generator writes both the C++ input adapter and the Rust accessors. Keep private values outside the plan.
2. Select the view in [picture.rs](../rust/app/policy/src/picture.rs) and add its branch in [pages.rs](../rust/app/policy/src/pages.rs). Use [Home](../rust/app/policy/src/pages/home.rs) for a radial example. Submit hits in priority order before returning from a controls-only pass. Use the same geometry and availability to paint.
3. Run [the reference inputs](../rust/app/panel/tests/touch.rs), [frame checks](../rust/app/product/tests/frames.rs) and [press tests](../rust/app/panel/examples/press_release.rs). Add cases for disabled items, interrupted presses, a repeated frame and a change during a hold. Inspect any change in the reference data before updating its expected values.

LVGL delivers samples to [FaceView](../rust/app/policy/src/model/mod.rs). [Rust](../rust/app/policy/src/gestures.rs) resolves contacts on the current revision. A dark dial consumes a wake tap. Deep sleep and read-only pages have no action unless a read-only page exposes local settings. The shared [presenter](../rust/app/panel/src/presenter.rs) owns label metrics, dirty rectangles, panel and viewer replay. The standalone view gets one private session on first use. The live room supplies its existing session and consumes samples in the room task.
