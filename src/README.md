# Round LVGL dial

[puck-dial](../rust/app/dial/) describes the visible state and input for a
466 x 466 dial. [puck-panel](../rust/app/panel/) turns the
[Face](../rust/app/dial/src/model/mod.rs) into a drawing plan and active
targets, tracks damage and resolves contacts. Enable its `graphics` feature to draw with
LVGL 9.5.0. The host owns the clock, display, pointer driver, equipment,
private state and decisions about what to do with a key.

## Run the example

Follow the [Rust setup](../rust/README.md#prepare-once). From `rust/` run

~~~powershell
cargo run --locked -p puck-panel --example input
cargo run --locked -p puck-panel --features graphics --example press_release
cargo test --locked -p puck-dial -p puck-panel
cargo test --locked -p puck-controller --features recording --test contacts
cargo test --locked -p puck-controller --features graphics,recording --test frames --test live_display
~~~

The [input example](../rust/app/panel/examples/input.rs) exercises tap and
release without LVGL. The [graphics example](../rust/app/panel/examples/press_release.rs) creates a local
display, injects pointer samples and checks the resulting actions. To try
the panel without the product, run `python -B tests/module_reuse/export.py --face`
from the checkout root. This [export test](../tests/module_reuse/export.py)
builds the example in a separate Cargo workspace. See the [reuse guide](../docs/module-reuse.md)
for the dependencies and public source directories.

## Embed in Rust

Use the same LVGL thread for creation, drawing, events and destruction.
Here is the setup for an offscreen display.

~~~rust
use puck_panel::{Area, lvgl::{Display, Runtime, Screen}};
use puck_dial::model::{Face, Key, Scene, SceneTile};

let runtime = Runtime::init();
let screen = Screen::new(&runtime, 466, 466, 32, 466);
let mut dial = Display::new(screen.widget(Area::FULL));
let mut face = Face { source: "Example".into(), ..Face::default() };
face.controls.volume = true;
face.controls.playback = true;
face.show_db(-40.0);
dial.show(&face);
screen.refresh();
~~~

Use `Screen::panel(&runtime, 466)` for an RGB565 panel frame. The 32-bit
example uses XRGB8888. `screen.pixels()` returns a shared snapshot. Drop
the snapshot after consuming it to let the next flush reuse the allocation.
Keeping a snapshot across a flush preserves the old pixels and costs a copy.

Feed test samples with `screen.send(x, y, down)`. Drain `dial.widget.take()`
in order and pass each `(edge, point)` to `dial.surface.pointer(edge, point)`.
The result carries a `key`, a pixel delta and a row delta. Ignore `Key::None`.
Alternatively, implement [Dial](../rust/app/dial/src/lib.rs) and
call [`dial.collect(&mut controller, now)`](../rust/app/panel/src/lvgl/control.rs) to drain the queue, handle keys
and scroll, and show changes. Pass knob detents to the controller's `turn`
method separately. Call `dial.show(&face)` after other model updates to
keep the active targets and drawing in sync.

[Gesture handling](../rust/app/dial/src/gestures.rs) checks a tap on
release. Dragging away and back does not turn a swipe into a tap. Changing
pages during a hold prevents a release on a new target. A dark screen
consumes the wake tap. Deep sleep has no active keys.

## Embed in ESP-IDF

Use the [RAM display project](tests/esp_idf/README.md) for an ESP32-P4
example. Its [main component](tests/esp_idf/main/CMakeLists.txt) links the
`ram-room` feature, the [LVGL bridge](../rust/bridge/graphics.c), task and
heap adapters, then generates the SDK declarations. The [room demo](../rust/app/product/src/demo/room.rs)
supplies sample data. The browser transports inputs and reads pixels.

For a panel with its own LVGL display, create the widget after selecting the
display and hold its lock whenever updating or dropping it. Keep the LVGL
parent alive until the widget drops. A board with an existing LVGL session
supplies that session and its own input driver. The [product display](../rust/app/controller/src/view/)
uses the shared presenter for the panel and Webmin. The standalone example
can use the panel without equipment, Webmin or the board services.

Use the fonts enabled by the [demo defaults](tests/esp_idf/sdkconfig.defaults)
or [desktop configuration](../desktop/lv_conf.h). Set `PUCK_LVGL_SOURCE`
to an existing LVGL 9.5.0 source directory to reuse an offline copy.

## Arrange the buttons

The ring starts at the top and runs clockwise. The four scene destinations
stay in definition order, even when the layout moves a button.

~~~rust
face.pages_mut().home.ring = [Key::Scenes, Key::Mute, Key::Next, Key::Previous];
face.pages_mut().scenes.tiles = [Key::Scene2, Key::Scene1, Key::None, Key::None];
face.scene_tiles[0] = SceneTile {
    label: "Cinema".into(), icon: Scene::Shield, selected: true,
};
face.scene_tiles[1] = SceneTile {
    label: "Late night".into(), icon: Scene::Shield, selected: false,
};
dial.show(&face);
~~~

Use `key.scene_slot()` to find the destination. `Key::None` leaves a gap.
`Key::Play` toggles playback. For `Key::PlayOnly` and `Key::PauseOnly`,
`key.changes_playback(playing)` tells the host whether the request would
change state.

For IR shortcuts, `face.set_ir(slot, label)` assigns one of the four Home
positions (indices 0 through 3). Resolve `key.ir_slot()` against the
[host's selected pack](../modules/closet_ir/README.md#bind-home-positions-to-a-manual-pack).
Only the label and key belong to the view.

## Theme

Change `face.settings.theme.accent` or other [theme values](../rust/app/dial/src/model/layout.rs)
before showing the face. The defaults work without a theme file. The
[layout guide](../modules/page_config/README.md#dial-themes) lists the
supported fonts and sizes. The [factory display](defaults/display.json)
provides a complete example.

## Navigation and settings

Set `face.view` to `View::Home`, `View::Scenes` or `View::Settings`.
Use `active` for the confirmed player, `selected` for the marked tile,
`audio` and `video` for format labels, and `detail` for a title or status.
Call `face.show_playback(sample, now)` after setting the time preference.

- Set `has_switches`, `has_remotes`, `has_pairing` and `has_shortcuts`
  according to the host's capabilities. Call `face.sync_settings()` after
  changing them or loading [new rows](../modules/page_config/README.md#settings-and-generated-menus).
- Set `face.display_save` to `DisplaySave::Ready` to offer Save display.
  Handle `Key::SaveDisplay` in the host and report `Saved` or `Failed`.
  Return to `Ready` on the next edit.
- Set `face.restore` to `Restore::Ready` to offer Restore defaults.
  `Key::RestoreDefaults` opens `Restore::Confirm`. Only an explicit
  `Key::ConfirmDefaults` in that state may reset the
  [factory files](defaults/README.md). See the [menu session](../rust/app/dial/src/menu.rs)
  for cancellation, timer edits and navigation history.

For choices, shortcuts and pairing, save the old `ListWindow` in
`choices.previous`, set `choices.title` and populate `choices.rows` with
`Row::new(title, note, opens)`. Use `ListWindow::new(rows.len())` and set
`choices.current` to the selected index or -1. `list.pixels(delta)` keeps
partial rows. `list.scroll(rows)` advances whole rows. Browsers and
switches use four visible `menu.rows`. Give movable rows a stable `id`,
advance `face.list_revision` when replacing the list and keep it steady
during status refreshes. `face.selected_row(key)` returns an optional
index, including a partially visible fifth row. `face.keyboard(usage)`
handles keyboard input. `Key::Back` returns one level and `Key::CloseMenu`
exits the menu.

Set `observer` to a nonempty source label for a read-only dial. Add
`media_format` for a player format. `observer_settings` exposes local
settings. Keep the observer label and current page during refreshes.
`View::Playback` uses `source` for player state, `detail` for a title,
and `show_playback` for the progress arc. `View::Step` shows a reported
level, status and target. The host owns arming and equipment timeouts.

## Directional keypad

On `View::Keypad`, enable `controls.navigation` for the arrows, Select,
Back and Home. Set `controls.playback` independently for Previous, Next
and Play/Pause. `face.player_filter.block(Key::Next)` follows the action
across Home, Favorites and the keypad. Reset the filter when the player
changes. Set `highlight` to the pressed key for feedback and clear it on
the next update. The [controls page](../rust/app/panel/src/pages/controls.rs)
uses the same regions and availability for drawing and selection.

## Bluetooth remote during a LAN outage

For `View::Remote` set `source` to a short destination name, `detail` to
the connection state and `notice` to optional feedback. These are the
[default bindings](../rust/app/dial/src/model/layout/bindings.rs).

| `face.remote` | Center | Bottom |
| --- | --- | --- |
| `RemoteState::Unpaired` | `Key::Settings` | `Key::Settings` |
| `RemoteState::Saved` | `Key::ConnectRemote` | `Key::Settings` |
| `RemoteState::Ready` | `Key::UseRemote` | `Key::Settings` |
| `RemoteState::Active` | `Key::Play` with playback enabled | `Key::Back` |

The host owns pairing and routing. Only the active page with playback
enabled offers Play/Pause, Previous and Next.

## Add a page

1. Add the view to [menu.rs](../rust/app/dial/src/menu.rs) and describe
   its visible state in the [model](../rust/app/dial/src/model/mod.rs).
   Keep equipment connections and private data in the controller.
2. Add actions to [Key](../rust/app/dial/src/model/keys.rs). For
   configurable actions, update the [document catalog](../rust/app/policy/src/documents/controls/catalog.rs).
3. Add a branch to the [page planner](../rust/app/panel/src/pages.rs).
   Use [Home](../rust/app/panel/src/pages/home.rs) for a radial example.
   Resolve hits in priority order, including a controls-only pass. Reuse
   the same geometry and enabled states when painting.
4. Exercise disabled items, a repeated frame, a drag and a page change
   during a hold with the commands above. Inspect changed pixels before
   replacing a reference image.
