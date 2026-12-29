# Switch plans

A [plan](switch_plan.h) contains named switches and flat lists of on/off targets. Each target identifies a switch by index, carries its confirmation requirement and receiver-on delay, and points to its first sub-scene for display. The plan has no device connections, timers or command executor.

## Try it offline

Run these commands from the checkout root. The planning build uses C++17 and the project's pinned nlohmann/json dependency. Python 3 enables the command-line checks.

```powershell
cmake -S . -B build/plan-only -DPUCK_PLAN_ONLY=ON
cmake --build build/plan-only --config Release
ctest --test-dir build/plan-only -C Release -R switch_ --output-on-failure
.\build\plan-only\Release\puck_config.exe switches .\docs\examples\switch-scenes.proposal.json
```

In the [example room](../../docs/examples/switch-scenes.proposal.json), the Blu-ray scene turns off an optional lamp before setup. Once the route is confirmed, both subwoofers need three seconds of receiver-on time. Shield, Roku and Phone share that audio group. The separate receiver guard requires both plugs off before a power change. Its three-second lead applies to standby.

The command checks only the switch fields of a version 4 document. To exercise the same plan against mock equipment, run the [offline rehearsals](../../docs/switch-subscenes.md#rehearse-switches-offline). The wheel and editor use the same loader. Layouts must identify version 4 before resolving their switch targets.

## Reuse the loader

Use `switch_plan::resolve(doc)` on a decoded projection. Build the `switch_config` target with its Rust runtime and generated mapping. The [switch compiler](../../rust/app/policy/src/documents/switches.rs) returns ordered steps, guard checks and role indices. The [native reader](../room_config/local_document.h) handles files containing private account sections before projection. The header-only plan and the generated factory output remain independent of the runtime.

- Use stable IDs of up to 64 lowercase letters, digits, underscores or hyphens, with no leading hyphen. Labels allow 1-64 UTF-8 bytes. Switches use `via: home_assistant` and `feedback: state`. State feedback is the default. Entity assignments remain private.
- List group IDs in execution order. A group's `set` is an object keyed by switch ID. It expands in key order. Groups cannot reference other groups. Within one phase, repeated requests for the same state keep their first position, the longest delay and any required confirmation. Opposite requests in one phase are invalid.
- The guard must be a required group of off targets. All off and every receiver-off scene must explicitly require those switches off in `before`, even if the receiver is already in standby. Only `after_route` with receiver on can enable a guarded switch. Delays range from 0 to 60,000 ms. A group's `receiver_on_ms` applies to its on requests.
- `new_scene_defaults` is a separate template for creating receiver-on scenes. It never fills in omitted references on existing scenes. The plan also carries the template's ordered group indices in `newSceneGroups` and each group's own targets. [Phase expansion](switch_phase.h) shares merging and early power checks with the dial editor. This lets the editor remove one overlapping group and retain the remaining group's targets and timing. The first resolved scene is always All off. The other entries follow picker order.

## Use the generated plan

`puck_config switches FILE --cpp` writes a C++ header to standard output. The [build check](../../tests/config/compile_switches.cmake) generates `switch_defaults.h` and [compiles it](../../tests/config/switch_defaults.cpp) against the header-only `switch_plan` target. For a manual firmware build, include the generated header, [switch_plan.h](switch_plan.h) and [switch_targets.h](../sequencer/switch_targets.h). No device client, JSON parser or worker is needed to read the result.

```cpp
#include "switch_defaults.h"
const auto plan = switch_plan::factoryPlan();
```

The [dial compiler](../../desktop/config/dial_defaults.cpp) uses `writeDefinition` to include the same plan in the native fixture and P4 build. Keep generated files in the build directory. Public IDs and labels appear in the header. Connection settings, hardware entity IDs and player input names are outside this plan.
