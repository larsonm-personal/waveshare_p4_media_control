# Desktop host

Run `./run.ps1` from the repository root to open the [live P4 emulator](../docs/live-room.md). For the native Windows test window, use `./run.ps1 -NativeDemo`. Use `./run.ps1 -Test` for the configured offline suite. The [main guide](../README.md) covers setup, viewer modes and optional dependencies.

Use `./run.ps1 -Firmware` for the [Waveshare simulator](firmware/README.md). It runs the ESP-IDF hardware image in a browser worker and receives the panel pixels. Keep changes to page behavior and equipment commands in the shared C++ modules.

## Where to make a change

| Directory | Responsibility |
|---|---|
| [windows](windows/) | [Launch options](../rust/desktop/src/launch.rs), Win32 events, window setup and the output pane |
| [panel](panel/) | Dashboard data, LVGL display, pointer input and the controls around the dial |
| [simulator](simulator/) | Simulated room and the `puck_plan` command-line entry point |
| [firmware/host](../docs/live-room.md) | ESP-EMU panel, virtual flash, USB files and packet relay for the [P4 room controller](../hardware/main/room/) |
| [firmware](firmware/README.md#source-layout) | P4 emulator, browser monitor, offline packager and board checks |
| [config](config/) | Local file storage and the `puck_config` CLI. The [public parser and embedded defaults](../modules/room_config/) also build on the P4. |
| [denon](denon/) | Receiver dashboard, offline demo, trace replay and the single-step trial |
| [home_assistant](home_assistant/) | Observer settings, [private switch links](../rust/app/product/src/private/devices.rs), read-only HTTP transport and presentation |
| [players](players/) | Feed readers, Python launchers, TV and player views, input following and the Shield remote |
| [hid](hid/) | Windows controls for the [shared Bluetooth simulation](../rust/app/product/src/sim/hid.rs) |
| [ir](ir/) | Remote browser, Beamhound picker, menu generators and capture listener |
| [remotes](remotes/) | [Illustrated handset gallery](../modules/image_remote/README.md), image checks and Labelme import |

Keep the dial's [shared pages](../rust/app/policy/src/pages/) in Rust and the [factory settings](../src/defaults/) in `src`. Place reusable protocol and equipment logic in [modules](../modules/). For example, the [Rust scene planner](../rust/app/policy/src/scene.rs) decides what to request, [room_sim](../modules/room_sim/) supplies synthetic feedback and [Room](../rust/desktop/src/room.rs) connects those to the desktop controls.

## Build and tests

- [CMakeLists.txt](CMakeLists.txt) lists the desktop sources. Include a sibling header by filename and a header in another desktop folder by its path from here, such as `"panel/dashboard.h"`.
- [lv_conf.h](lv_conf.h) configures the desktop LVGL build. App and tool executables still share `build/Release` on Windows.
- Run Python launchers from the repository root, for example `python -B desktop/players/cast_view.py --demo`. Keep the directory structure when packaging scripts alongside `puck.exe`.
- [Desktop tests](../tests/desktop/) keep standalone C++ checks at the top level. [Simulator cases](../tests/desktop/simulator/) share one LVGL display. [Integration tests](../tests/desktop/integration/) exercise commands, launchers and loopback connections. [Test registration](../tests/CMakeLists.txt) also covers the portable core, CLI tools and dial traces.

The [switch adapter](../rust/desktop/src/device/assistant.rs) connects the scene worker to switch requests and observations without Windows or display dependencies. Only the [switch test](../tests/desktop/integration/mock_switches.py) and [All off test](../tests/desktop/integration/scene_shutdown.py) link `ha_switch_writer` for explicit on/off commands over WinHTTP. The viewer stays read-only and the simulator uses mock equipment. See the [adapter example](../docs/switch-subscenes.md#using-the-switch-adapter).

The [launch tests](../rust/desktop/src/launch.rs) check which settings and connections each mode uses without opening a window. The [simulator test runner](../rust/desktop/src/bin/puck_tests/main.rs) owns one LVGL display for the suite and calls the scene, page, IR, Denon, Home Assistant, player and HID tests in the same folder. Add assertions to the relevant feature file. The shared `capture` helper always checks the rendered frame. Use `puck_tests --capture` from the repository root to also save images. The P4 comparison uses its own `dial_trace` RGB565 output and needs no screenshot option.
