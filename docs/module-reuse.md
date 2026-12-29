# Reusing the puck's components in other remotes

The P4 runs its own equipment clients. A headless C++ remote and an ESP-IDF kiosk now build outside this checkout. Each consumer supplies storage, approved addresses and user interaction. Python examples remain useful for separate desktop diagnostics and test fixtures.

For new Rust consumers see the [four independent libraries](rust-ownership.md#extractable-components) and [offline build instructions](../rust/README.md). The C++ examples below remain independently usable. The puck runs its volume and scene policy in Rust.

Keep the modules in one repository. A consumer should be able to link a CMake target, use a Rust crate or import a Python package and supply its own screen, controls and storage. Keep the same decision code in the emulated and physical puck.

[Recommended order](#recommended-order) | [Equipment and firmware](#how-to-compose-a-remote) | [Working C++ example](#headless-receiver-example)

## ESP-IDF clients outside the checkout

[Export the kiosk](../tests/module_reuse/device.py) from an ESP-IDF
environment. Use an empty external folder and the same nlohmann/json
3.12 include directory as the firmware. The optional emulator receives
the already-linked image. No board, credentials, Internet connection or
Python equipment process is needed.

```powershell
python -B tests/module_reuse/device.py C:\temp\kiosk build/deps/json-3.12.0/include --emu $env:ESP_EMU_DIR
python -B tests/module_reuse/export.py --build build
```

The first command copies a fixed list of headers, sources, manifests,
tests and READMEs. The [sample application](../tests/module_reuse/device/main/kiosk.cpp)
links five ordinary IDF components. Use the same names under `components`
in another app. Set the `NLOHMANN_JSON_INCLUDE` build property before
`project` and enable the options in [defaults](../tests/module_reuse/device/defaults.txt).
Each component has its own CMake manifest. The app owns enrollment,
callbacks, session pins, authorization and the product name. A client
can never request a fallback by choosing another equipment worker.

| IDF component | Linked flash bytes | RV32 object bytes | Dependencies and behavior |
| --- | ---: | ---: | --- |
| [lan](../modules/lan/) | 4,658 | See transport owners | IDF TCP, lwIP, mbedTLS. A failed frame closes the connection. New TLS sessions recheck the leaf. |
| [lg_webos](../modules/lg_webos/webos.h) | 23,361 | 488 | LAN, JSON. Control and input sockets reconnect for status. A lost input socket never resends a key. Limit 256 KiB per message. |
| [android_tv](../modules/android_tv/android_tv.h) | 8,271 | 168 remote, 200 pairing | LAN, mbedTLS, esp_timer. Separate pairing and control sockets, revision-checked short keys, 64 KiB packets. Wake remains separate. |
| [cast_status](../modules/cast_status/monitor.h) | 10,299 | 180 | LAN, JSON. An opt-in read-only watch pins its receiver and discards partial state on failure. Limit 64 KiB. |
| [heos](../modules/heos/observer.h) | 7,393 | 96 | TCP, JSON. Comparison only. Select a unique matching player, clear prior state on reopen, reject lines above 32 KiB. |
| [denon](../modules/denon/) | 17,093 | Caller-owned reads | ESP HTTP client and tinyxml2. Separate C++17 controls-only build has no XML or network dependency. |

Figures come from `esp_idf_size --archives` on the integrated live P4
image immediately after extraction and `sizeof` in the kiosk. LAN also
has 952 bytes of static DIRAM. Dynamic strings, sockets, TLS contexts,
stacks, shared library code, history and caller snapshots require separate
budgets. A change to templates can shift the archive that the linker
charges. These figures are useful for comparison within this build.

The kiosk tested offline actions, cancellation before pairing, all split
points on two length formats, oversize rejection, back-to-back frames
and malformed fields. The [room suite](../tests/standalone/) separately
supplies synthetic network services, destination changes, dropped replies,
reconnect and reboot. [Firmware checks](../tests/migration/firmware.py)
reject host service imports and commands. Use the HA observer and
enrollment clients with the authorized HTTPS service. IR hardware
actions use approved HA assignments. Direct ESPHome, Panasonic network
commands, Bluetooth pairing and Python reference clients have no
implicit live fallback. HID input and HID output are separate products.
The native export builds the command-only receiver first, then the public
consumer and nine offline tests including held-key release on route change.

## What worked outside the checkout

I exported source and tests to a temporary directory, leaving out local settings, credentials and the top-level build. The tests used cached dependency sources, existing Python environments, synthetic replies and loopback servers. This earlier exercise measured reuse on Windows. The kiosk above covers ESP-IDF. Physical device qualification and publication remain separate.

| Part | Result | What a consumer needs today |
| --- | --- | --- |
| [Volume gestures](../modules/ui_volume/) and [HID output](../modules/hid_remote/) | Both built unmodified. Volume, navigation and media-key tests passed. | C++17 and a caller supplying observations or link events. HID input decoding is a separate dependency. |
| [Denon](../modules/denon/CMakeLists.txt) and [Home Assistant (HA) observer](../modules/ha_observer/CMakeLists.txt) | The original exports required the puck dependency helpers. After MOD-01 both build without them. | Supply `tinyxml2::tinyxml2` and `nlohmann_json::nlohmann_json` respectively or make their CMake packages available. The Denon command-only build skips XML. |
| [Sequencer](../modules/sequencer/CMakeLists.txt) | The original export failed to compile without a sibling header. The module now builds alone. | Its own [resolved switch targets](../modules/sequencer/switch_targets.h). The caller supplies time and readings. |
| [LG](../modules/lg_webos/) | Nine offline tests passed. The three [remote tests](../modules/lg_webos/tests/test_remote.py) also ran outside the checkout with just the package and its dependency. | Python 3.12+, `aiowebostv` and the caller's own credential storage. |
| [Android TV](../modules/android_tv/) | 15 offline tests passed. The four [remote tests](../modules/android_tv/tests/test_remote.py) and the README example also ran in a separate parent without the CLI or puck. | Python 3.11+, `androidtvremote2` and the caller's choice of credential storage. |
| [Home Assistant](../modules/ha_client/README.md) | Six tests passed with the client outside the checkout, including a dropped scene reply and switch readback. | Python 3.11+, `aiohttp` and an authorized origin and token. |
| [HEOS](../modules/heos/), [Cast](../modules/cast_status/), [Panasonic](../modules/panasonic_bluray/) | 3, 6 and 4 offline tests passed respectively. A parent application could import all three main clients. | Each module's pinned Python environment. |
| [Closet IR](../modules/closet_ir/README.md#reuse-in-another-remote) | Two independent applications previewed a learned command and identified a synthetic remote. Both ran outside the checkout with installed packages disabled. All 39 IR tests passed in the project environment. | Python 3.11+. Install `aioesphomeapi` for live node access. Supply a verified ZIP and revision only for catalog work. |

**Receiver test.** One downward step at -40.0 dB produced an absolute -40.5 dB request. A matching synthetic reply cleared the pending change. The [current example](#headless-receiver-example) also decodes an HA entity and checks the sequencer's decision before and after a switch confirms power.

**MOD-01 verification.** The exported consumer passed with just four module source directories and no puck build helpers, mock equipment, UI or room profile. One build used parent-supplied dependency targets with package lookup disabled. A second used CMake packages installed in a temporary directory. Both used MSVC, TinyXML-2 11.0.0 and nlohmann/json 3.12.0. The P4 Denon emulator passed the same 34 requests before and after the IDF build change.

## How to compose a remote

| Layer | Owns | Example |
| --- | --- | --- |
| Device client | A single device's session, protocol, supported operations, units and replies | Read a Denon zone, send an absolute command, report whether it might have reached the receiver. |
| Remote behavior | Desired state, routes, time limits and decisions across devices | A scene waits for switch feedback. A volume gesture has a configured ceiling. An arrow goes to the selected player. |
| Presentation | Bindings, labels, prompts, touch geometry and rendering | The same compression choice can come from a JSON button, a keyboard shortcut or a list. |
| Host | Connections, clock, task scheduling, storage and permission to access each device | Windows supplies WinHTTP and protected credentials. ESP-IDF supplies its HTTP client and board storage. |

Give each connection its own state. A second TV should require another session, with no global active TV or implicit pairing file. The remote can start with one instance per device type.

Use the smallest interface that preserves the device's meaning. A receiver needs a zone and explicit settings. A player needs a current session and a one-shot key press. A switch needs a target and feedback. Turning all three into `send(string)` would make every caller rediscover those rules.

Keep a request's delivery result separate from the observed outcome. Read fresh state before retrying an uncertain absolute command. Bound retries in the existing worker. A navigation key, IR transmission or lighting scene can have an effect twice, so never replay one automatically. Treat a missing reading as unknown. Cancelling or replacing an enrollment must invalidate any late approval.

### Denon receiver

Keep input, power, volume, mute, compression, Audyssey, signal formats and readback together behind [Command](../modules/denon/include/denon/controls.h) and [Reading](../modules/denon/include/denon/avr.h). The [dial](../modules/ui_volume/volume.h) owns detents and batching. A remote with ordinary buttons can skip it. Keep model checks and source comparisons available to every caller.

- The desktop library accepts a caller-supplied TinyXML-2 target. Windows tools are optional. On the P4, Denon privately requires a `tinyxml2` component. The [puck implementation](../third_party/esp_idf/tinyxml2/CMakeLists.txt) uses the shared [pin](../third_party/versions.json).
- [Windows](../modules/denon/src/windows.cpp) and [ESP-IDF](../modules/denon/src/esp_idf.cpp) already share parsers and `SendResult`. Keep the platform-specific connection lifetimes. Use the same fixtures for model mismatch, source change between reads, stale volume and a lost write reply. Extract a shared decision function only for logic duplicated by both transports.
- The [firmware adapter](../hardware/main/room/commands.cpp) checks the displayed source, command, deadline and cancellation, then calls the typed receiver guard with the signal if available. [Offline replay](../desktop/denon/replay.cpp) reads a saved recording on standard input. It has no device or network interface.

### LG webOS

The [LG package](../modules/lg_webos/README.md#using-the-client-in-another-program) exposes one subscribed session. `tv.snapshot()` reads the current input, `await tv.press("select")` sends one Enter key and `await tv.picture("motion")` checks that the same app or input is active before and after a read. Navigation never wakes or reconnects. Leave picture writes to the [LG trials](backlog.md#bindable-equipment-actions).

Explicit `pair(host)` returns the proposed client key and an initial reading. The [room adapter](../hardware/main/room/television.cpp) translates errors and filters diagnostic fields. The [coordinator](../hardware/main/room/equipment.cpp) checks whether pairing is still authorized before saving the protected key. The [standalone tool](../modules/lg_webos/cli.py) owns its own local file.

**TV-only test.** A parent project imported the package without the CLI, puck host or other clients. It read a simulated HDMI2 label, sent one Select to a fake socket, discarded a picture result after an app change and refused another key in standby. Cancelling pairing closed the pending connection. The [firmware test](../tests/standalone/check_room.mjs) covers approval, socket loss, local touch, Webmin and reuse of a saved key.

### Android TV and player data

- **Android TV / Shield.** [Pairing](../modules/android_tv/pairing.cpp) and the [native remote](../modules/android_tv/android_tv.cpp) use TLS streams. The [room](../hardware/main/room/shield.cpp) binds a prompt to the requester and host. It protects the saved key and passes the displayed revision to the remote before sending. The [optional Python client](../modules/android_tv/README.md#using-the-client-in-another-program) has a separate identity.
- **HEOS, Cast and Panasonic.** Keep independent observers with optional dependencies. HEOS player identity differs from a Denon zone. An app in the foreground is insufficient evidence of playback. Select the active source in the remote and adapt only known fields to [Playback](../src/puck.h). Preserve unknown duration, sample time and the originating player. A source change must clear the previous progress and formats. Leave device-specific fields available to callers.
- **Roku.** Keep the [navigation decision](player-navigation.md) separate from delivery. Add a client when a transport is established. A tested IR key can implement one action without adding Roku assumptions to the HID router or the Shield client.

The P4 has [webOS](../modules/lg_webos/webos.h), [Android TV](../modules/android_tv/android_tv.h), [HEOS](../modules/heos/observer.cpp) and [Cast](../modules/cast_status/monitor.cpp) clients. The Python tools are optional diagnostics. A phone can use [the room](live-room.md) directly.

### Home Assistant

The [Python client](../modules/ha_client/README.md) reads entities, sets explicit switch or light power and activates a scene once. It accepts entity IDs. The [firmware adapter](../hardware/main/room/assistant.cpp) checks which server the user authorized, opens the saved credential and translates client errors. The room decides which outlet belongs to each role and whether a scene change needs a power request. The ESPHome integration stays in Home Assistant.

C++ remotes can use the [observer](../modules/ha_observer/ha_observer.h), [role resolver](../modules/ha_enrollment/switch_links.h) and [ESP transport](../adapters/home_assistant/ha_esp.h) independently. Both transports require a fresh reading to confirm power. A lost scene reply leaves the result uncertain and must never trigger another activation.

The [shared token cases](../modules/ha_client/tests/token_cases.json) cover the 1024-byte ASCII limit and character rules for PC and P4 enrollment. The PC can use HTTP after explicit consent for a LAN address. New USB credentials and P4 enrollment require HTTPS. A saved token stays bound to the original server.

### IR and Bluetooth

| Part | Keep reusable | First independent check |
| --- | --- | --- |
| [IR library](../modules/closet_ir/ir_library.py) and [ESPHome adapter](../modules/closet_ir/ir.py) | [Waveform checks](../modules/closet_ir/waveform.py) serve both the library and sender. The caller chooses the node identity, key and file. The [CLI](../modules/closet_ir/cli.py) supplies closet defaults. | A separate application saved a synthetic capture and previewed three timings at 38 kHz with no database or picker. |
| [Catalog](../modules/closet_ir/ir_catalog.py) and [picker](../modules/ir_picker/picker.h) | The reader takes an open ZIP and its revision. The [project helper](../third_party/python/openinfrared.py) fetches and verifies the pinned bytes. [Offline matching](../modules/closet_ir/ir_match.py) works independently of the Beamhound picker. | Two recordings per button identified one of two synthetic profiles with the sender absent. The desktop menu and picker retained the verified archive's revision and license. |
| [HID remote](../modules/hid_remote/) | Reuse the media and navigation routers. Keep optional report decoding, radio pairing, bonds, keyboard shortcuts and scene routing separately selectable. The decoder currently pulls its parser through a repo-relative build helper. | Change destination with a key held. Release the old destination, prevent a stray press on the new one, then disconnect. Exercise without BLE hardware. |

### Scenes, buttons and the screen

[Sequence](../modules/sequencer/sequence.h) accepts targets, time and observations and returns a decision. Its header-only `av_switch_targets` target also supplies the resolved outlet values to the plan compiler. The worker builds without JSON, Home Assistant, device I/O or display code. Its receiver, TV and switch concepts are useful to other AV remotes.

The [room_workers target](../modules/room_sim/README.md#run-without-a-display) adds scene replacement, player routing, logging and manual equipment goals. [SceneRun](../modules/room_sim/scenes/scene_run.h) takes observations from a caller. [Home](../modules/room_sim/home/home_view.cpp) and [tile drawing](../modules/room_sim/scenes/scene_tiles.h) consume its public readings. The [compression picker](../modules/room_sim/home/compression_picker.cpp) and keyboard shortcuts submit the same typed request to the [receiver goal](../modules/room_sim/home/equipment_actions.h).

**MOD-03 verification.** The [headless consumer](../tests/module_reuse/room_workers.cpp) and [emulated P4](../desktop/firmware/tests/check.mjs) selected Roku and then Shield while the first input write was outstanding. The [live scene check](../tests/standalone/check_scenes.mjs) also verifies that switching from Disc to Shield leaves shared outlets on.

Keep [typed button actions](../modules/page_config/equipment_button.h) and their [JSON mapping](../modules/page_config/equipment_json.cpp) together at the application boundary. Let a touch button and a keyboard chord select the same operation. A device supplies supported settings and current availability. The application supplies captions, slot counts and role names.

Today the page configuration target links Denon directly. If a second remote wants the page parser without Denon, separate the layout reader from the typed equipment parser and pass the latter in at the binding step. Only introduce another receiver's setting type when a second receiver actually needs it.

A remote that wants the round screen can use the [existing pages](../rust/app/policy/src/pages/), list scrolling and [SVG renderer](../modules/local_admin/web/dial_svg.js). A different screen can consume readings and decisions directly. Keep the 466-pixel geometry, [scene icons](../src/puck.h), fonts and CSS out of equipment libraries.

### Pairing, firmware and host services

- **Discovery and pairing.** [Discovery](../hardware/main/room/discovery.cpp) multiplexes mDNS and SSDP. Keep Wi-Fi scope and scheduling there. Put model recognition and advertisement decoding with each client. Denon discovery and `parseModel` currently inspect the same XML independently. Use shared fixtures to keep them consistent. A search returns candidates, never permission to connect.
- **Where to wire clients.** The [room](../hardware/main/room/room.cpp) coordinates requests and subscriptions. A [worker](../hardware/main/room/equipment.cpp) owns one client and its sockets. Keep configuration, owner checks and route selection with the caller. Another remote can use the clients independently of the [pairing menu](../modules/live_room/pairing_menu.cpp).
- **One firmware.** The [P4 dial](../modules/live_room/dial.h) resolves the button or gesture. The [emulator host](../desktop/firmware/host) supplies network and peripheral bytes. [Tests](../tests/standalone) observe the actual device protocol at independent peers. Add live dial sources to the [common list](../modules/live_room/sources.cmake) used by [desktop](../desktop/CMakeLists.txt) and [IDF](../hardware/main/CMakeLists.txt).
- **Configuration and Webmin.** Keep [wheel documents](../modules/wheel_files/), factory defaults and account mappings in the application. Readers should receive just their own settings. Keep [LAN admission](../modules/local_admin/access.h), certificates, credential protection and filesystem ownership with the platform. A headless receiver client should never start a server or read a puck profile.
- **Updates.** Keep [one ESP-IDF installer](../modules/firmware_update/install.h) for all sources. Reuse it only in products with compatible partition, verification and rollback requirements. Supply product naming and release policy from the consuming firmware. [Review](../modules/firmware_update/review.h) currently names this product. USB ownership, HTTPS and display prompts belong to their respective hosts. Test that changing the offered bytes invalidates approval from any source.

## Recommended order

1. **C++ build independence is complete.** See [MOD-01](done.md#module-reuse) and the [external example](#headless-receiver-example).
2. **LG client extraction is complete.** See [MOD-02](done.md#module-reuse) and the [TV-only test](#lg-webos).
3. **The workers run without a display.** See [MOD-03](done.md#module-reuse) and the [worker example](../tests/module_reuse/room_workers.cpp).
4. **Android TV pairing and keys work in another remote.** See [MOD-04](done.md#module-reuse) and the [standalone example](../modules/android_tv/README.md#using-the-client-in-another-program).
5. **IR learning and catalog searches work independently.** See [MOD-05](done.md#module-reuse) and the [two examples](../modules/closet_ir/README.md#reuse-in-another-remote).
6. **Home Assistant works without a room configuration.** See [MOD-06](done.md#module-reuse) and the [lamp example](../modules/ha_client/README.md#read-and-control-an-entity).
7. **Stop there unless a consumer needs more.** Keep package publication, separate repositories and runtime plugin discovery out of the critical path. Before distribution, verify dependency licenses, attribution and the intended license for the project's own code.

## Headless receiver example

The [standalone project](../tests/module_reuse/CMakeLists.txt) builds [one small remote](../tests/module_reuse/remote.cpp). It generates a Denon request path, parses a supplied reply and feeds a switch reading to a scene. It opens no connection. The normal test suite runs the same example as `module_remote`.

To check an export, place `denon`, `ui_volume`, `ha_observer` and `sequencer` under one directory. Keep their names, CMake files, source files and headers. The Windows examples and module tests are optional. Make the TinyXML-2 and nlohmann/json CMake packages available under a prefix. From the repository root, substitute your paths in these commands.

```powershell
cmake -S tests/module_reuse -B build/remote -DMODULES_DIR=C:/remote/modules -DCMAKE_PREFIX_PATH=C:/remote/deps
cmake --build build/remote --config Release
ctest --test-dir build/remote -C Release --output-on-failure
```

A volume-only application can skip HA and the sequencer. If the parent already supplies `tinyxml2::tinyxml2`, these lines are sufficient for that build.

```cmake
add_subdirectory(modules/ui_volume)
add_subdirectory(modules/denon)
add_executable(mini main.cpp)
target_link_libraries(mini PRIVATE volume_dial denon)
```
