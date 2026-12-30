# Switch plans

A [plan](../../rust/app/policy/src/switches.rs) contains named switches and flat lists of on/off targets. Each target identifies a switch by index, carries its confirmation requirement and receiver-on delay, and points to its first sub-scene for display. The plan has no device connections, timers or command executor.

## Try it offline

Run these commands from the checkout root. Use [the pinned Rust toolchain](../../rust/README.md) and CMake. Python 3 enables the command-line checks.

```powershell
cmake -S . -B build/plan-only -DPUCK_PLAN_ONLY=ON
cmake --build build/plan-only --config Release
ctest --test-dir build/plan-only -C Release -R switch_ --output-on-failure
.\build\plan-only\Release\puck_config.exe switches .\docs\examples\switch-scenes.proposal.json
```

In the [example room](../../docs/examples/switch-scenes.proposal.json), the Blu-ray scene turns off an optional lamp before setup. Once the route is confirmed, both subwoofers need three seconds of receiver-on time. Shield, Roku and Phone share that audio group. The separate receiver guard requires both plugs off before a power change. Its three-second lead applies to standby.

The command checks only the switch fields of a version 4 document. To exercise the same plan against mock equipment, run the [offline rehearsals](../../docs/switch-subscenes.md#rehearse-switches-offline). The wheel and editor use the same loader. Layouts must identify version 4 before resolving their switch targets.

## Reuse the loader

The [configuration adapter](../../rust/app/product/src/config/roles.rs)
reads the public projection. The [switch compiler](../../rust/app/policy/src/documents/switches.rs)
validates its names and groups and returns a [typed plan](../../rust/app/policy/src/switches.rs).
Use `Plan::expand` for the same merge and early power checks as the editor.
The plan has no account credentials. The adapter checks private assignments
separately, after resolving roles.

- Use stable IDs of up to 64 lowercase letters, digits, underscores or hyphens, with no leading hyphen. Labels allow 1-64 UTF-8 bytes. Switches use `via: home_assistant` and `feedback: state`. State feedback is the default. Entity assignments remain private.
- List group IDs in execution order. A group's `set` is an object keyed by switch ID. It expands in key order. Groups cannot reference other groups. Within one phase, repeated requests for the same state keep their first position, the longest delay and any required confirmation. Opposite requests in one phase are invalid.
- The guard must be a required group of off targets. All off and every receiver-off scene must explicitly require those switches off in `before`, even if the receiver is already in standby. Only `after_route` with receiver on can enable a guarded switch. Delays range from 0 to 60,000 ms. A group's `receiver_on_ms` applies to its on requests.
- `new_scene_defaults` is a separate template for creating receiver-on scenes. It never fills in omitted references on existing scenes. The plan also carries the template's ordered group indices in `new_scene_groups` and each group's own targets. [Phase expansion](../../rust/app/policy/src/switches.rs) shares merging and early power checks with the dial editor. This lets the editor remove one overlapping group and retain the remaining group's targets and timing. The first resolved scene is always All off. The other entries follow picker order.

## Inspect the resolved plan

`puck_config switches FILE --json` exports the public plan. The
[offline preview](../../rust/app/product/src/bin/puck_config.rs)
uses the same resolver for text and JSON. [Fixtures](../../tests/config/switch_preview.py)
check expanded order, guards, timings and invalid combinations. Serialization
is optional in the policy crate. The device uses Rust values directly.
