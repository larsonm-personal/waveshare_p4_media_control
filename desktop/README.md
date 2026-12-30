# Desktop host

Run `./run.ps1` from the repository root to open the [live P4 emulator](../docs/live-room.md). For the native Windows test window, use `./run.ps1 -NativeDemo`. Use `./run.ps1 -Test` for the configured offline suite. The [main guide](../README.md) covers setup, viewer modes and optional dependencies.

Use `./run.ps1 -Firmware` for the [Waveshare simulator](firmware/README.md). It runs the ESP-IDF hardware image in a browser worker and receives the panel pixels. Keep page behavior and equipment commands in shared Rust modules. The physical P4 runs those modules with its own protocol clients. It has no runtime dependency on this host.

## Where to make a change

| Source | Responsibility |
|---|---|
| [Launch options](../rust/desktop/src/launch.rs) and [Windows](../rust/desktop/src/windows/) | Mode selection, Win32 events, window setup and output pane |
| [Panel](../rust/desktop/src/panel/) and [views](../rust/desktop/src/views/) | Dashboard data, LVGL display, pointer input and controls around the dial |
| [Room](../rust/desktop/src/room.rs) and [simulation](../rust/app/sim/src/) | Connect the shared [scene planner](../rust/app/policy/src/scene.rs) and simulated equipment to the desktop controls |
| [Firmware host](firmware/host/) | ESP-EMU panel, virtual flash, USB files and packet relay for the [P4 controller](../rust/app/product/src/board/) |
| [Firmware](firmware/README.md#source-layout) | P4 emulator, browser monitor, offline packager and board checks |
| [Configuration](../rust/app/config/src/) and [commands](../rust/tools/src/bin/) | Public files and defaults, `puck_config`, `puck_plan`, handset validation and dial traces |
| [Desktop devices](../rust/desktop/src/device/) | Receiver dashboard, observation, feed handling and single-step trial |
| [Equipment clients](../rust/clients/) | Shared Denon, Home Assistant, TV and player protocols |
| [Player launchers](players/) | Optional Python tools for desktop player feeds and offline demonstrations |
| [Infrared UI](../rust/desktop/src/infrared/) and [tools](ir/) | Remote browser, Beamhound picker, menu generators and capture listener |
| [Remotes](remotes/) | [Illustrated handset gallery](../modules/image_remote/README.md), image checks and Labelme import |

The [page plans](../rust/app/panel/src/pages/), [panel](../rust/app/panel/)
and [factory settings](../src/defaults/) are shared across targets.

## Build and tests

- [Root CMake](../CMakeLists.txt) and the [Rust workspace](../rust/README.md)
  build the applications and CLI tools. Windows Release executables share
  `build/Release`. [lv_conf.h](lv_conf.h) configures desktop LVGL.
- [Desktop CMake](CMakeLists.txt) registers optional IR and gallery work.
  Run launchers from the repository root, for example
  `python -B desktop/players/cast_view.py --demo`.
- [Test registration](../tests/CMakeLists.txt) covers the portable core,
  CLI tools, dial traces and [loopback integration tests](../tests/desktop/integration/).
  The [launch tests](../rust/desktop/src/launch.rs) check settings and
  connections without opening a window.
- The [simulator runner](../rust/desktop/src/bin/puck_tests/main.rs) shares
  one LVGL display across scene, page, IR, receiver, Home Assistant, player
  and HID cases. Add assertions to the relevant feature file alongside it.
  Run `puck_tests --capture` to save PPM frames. Set `PUCK_CAPTURE_DIR` to
  choose the output folder. The P4 comparison uses `puck_trace` and its
  own RGB565 captures.
- [Outlet feedback](../rust/app/room/src/outlets.rs) coordinates
  reads and writes with scene decisions. The [adapter example](../docs/switch-subscenes.md#using-the-switch-adapter)
  and [All off test](../tests/desktop/integration/scene_shutdown.py) use
  local peers. The observer stays read-only.
