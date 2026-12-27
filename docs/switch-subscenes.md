# Reusable switch sub-scenes

**Available now.** The [factory room](../src/defaults/room.json), Windows dial, planner and firmware use version 4 switch groups. The editor and Windows dial also read versions 1-3. These scenes use mock equipment. Home Assistant continues to manage the physical outlets.

A scene describes the room you want. A sub-scene gives a reusable name to a set of on/off targets. For example, Blu-ray requests **Lamp off** before selecting the source and **Audio on** once the receiver route is ready. Shield, Roku and Phone share **Audio on**. **All off** uses **Audio off**. The two subwoofers belong to the example room. The worker uses the switch list from the room configuration.

## Preview the requests

Run the following from the checkout root. Only the switch fields are checked. The preview never opens local connection settings, sends commands or saves a file.

```powershell
.\build\Release\puck_config.exe switches .\docs\examples\switch-scenes.proposal.json
```

Try removing `after_route` from a copy of the Shield scene. The receiver-on template still includes Audio on. The Shield preview now shows no switch requests. To explicitly silence the subs, add `"before": ["audio_off"]`. This leaves the receiver on.

The same reader can emit a portable C++ header with `--cpp`. The [compiled example](../tests/config/switch_defaults.cpp) checks the plan without linking a JSON library.

## Rehearse switches offline

The planner reads the public switch plan, scene power goals, routes, playback and Denon audio preferences. It ignores private Home Assistant assignments. Run these from the checkout root.

```powershell
$room = '.\docs\examples\switch-scenes.proposal.json'
.\build\Release\puck_plan.exe --config $room --switch lamp stuck shield disc
.\build\Release\puck_plan.exe --config $room --switch sub_a lost shield off
.\build\Release\puck_plan.exe --config $room --switch sub_b stale shield off
.\build\Release\puck_plan.exe --config $room --switch sub_b slow --interrupt-ms 250 shield off shield
```

| Case | Result with the example |
|---|---|
| Optional lamp stuck on | Three requests, then a warning at 12,125 ms. Blu-ray setup continues. |
| Required outlet missing | No blind off requests to that outlet. The scene stops with the receiver on. |
| Frozen Subwoofer B | One Off command at 250 ms. At 4,250 ms and 8,250 ms the worker asks for fresh readings. The frozen report cannot authorize another write or receiver standby. |
| Shutdown replaced during a slow write | Finish the accepted Subwoofer B request. Restore both outlets without sending receiver standby. |

Choose one switch per rehearsal with `--switch ID MODE`. The override applies at the first scene change. The starting scene seeds its requested states. Other switches start off. Use `on` or `off` to set an initial state, `slow` to delay a write by two seconds, `lost` to hide readings, `stale` to freeze the last sample, `stuck` to hold the switch on or `normal` for ordinary feedback. The existing `--plug-b MODE` selects `sub_b`. The example uses a 125 ms tick. Exit codes are 0 for success, 1 for a stopped scene and 2 for invalid input.

## Open the example on the dial

From the checkout root, open the mock room or preview how applying it would change the saved wheel. Neither command writes settings.

```powershell
$room = '.\docs\examples\switch-scenes.proposal.json'
.\build\Release\puck.exe --config $room
.\build\Release\puck_config.exe apply $room
```

The short example starts on Blu-ray and uses default display settings. **Apply** replaces the entire public wheel, including the switch definitions and scene list. For a small change to an existing installation, edit a private copy of its complete configuration. The loader converts older scenes in memory. Saving a full configuration writes version 4. A display-only save keeps the original scene format.

Start with **Scenes > Shield**. Open **Switch test** in the Windows panel and use **Next** to wrap from Subwoofer B to Reading lamp. Select **Stuck on**, then select Blu-ray. The log shows three writes in **Lamp off**, a single warning and the rest of Blu-ray setup. Try **Lost** on either subwoofer and choose All off. Read retries send no switch commands to the missing outlet. Choose **Normal**, then **Retry scene** to finish shutdown.

![Windows switch selector showing Plug B](screenshots/settings/switch-picker.png)

The [P4 demo](../src/tests/esp_idf/README.md) reads its list of switches from the compiled room. **Test retries** sets the chosen switch on in a copy and tries the first scene that requests it off, checking All off first. The original dial stays on its current scene. The factory build includes two plugs. A build using the example also offers the lamp.

## Enroll through Webmin

In the P4 simulator, [find switches and approve links](../desktop/firmware/README.md#enroll-home-assistant) on the emulated P4. A single long-lived token serves the role map. The room defines the power sequencing rules. A switch added to `room.jsonc` appears on the next visit without a firmware change.

Use **Edit scenes** to set groups per tile. For a quiet Shield, choose `audio_off` in **Before setup** and remove `audio_on` from **After routing**. A different scene can reuse the same groups or omit both. For a general switch without a receiver guard or a power-on delay, either phase can request on or off. For example, a lamp may go off before disc setup and come on after All off finishes routing. Edit `all_off.after_route` in the room JSON for the latter.

## Check private assignments offline

Run these examples from the checkout root. The first checks the example room on its own. The second reads assignments only from the separate private file.

```powershell
$room = '.\docs\examples\switch-scenes.proposal.json'
$links = '.\docs\examples\home-assistant-links.example.json'
.\build\Release\puck_config.exe links $room
.\build\Release\puck_config.exe links $room $links
```

The first reports all three roles as **Unlinked**. The second reports three **Linked** roles. The checker never fetches a state, reads a token or saves a file. A single connection-only file uses the factory room. In that case the lamp counts as one unused assignment.

The [resolver](../modules/ha_enrollment/switch_links.cpp) matches each public ID to `home_assistant.switches.<id>.entity_id`. Only an explicit mapping can bind a role. Missing roles are allowed and stay unlinked. A malformed ID, wrong domain or duplicate outlet on active roles fails the check. Entries left behind by a room change are counted and ignored. The read-only viewer's `home_assistant.subwoofers` list never fills gaps.

## Inspect a switch on the wheel

In the Windows simulator or the [offline board simulator](../desktop/firmware/README.md), open **Scenes > Settings**, scroll to **Switches** and choose **Plug A**. The first rows show the feedback source and any receiver guard. Below them are the scenes with explicit requests for that switch. Tap **Shield** to see **Audio on**, its required on action after routing and the three-second minimum since receiver power-on. **Back** returns to the same scroll position. Turning or dragging a list never selects a scene or adjusts volume.

**Scene template** appears separately when the role has a suggested action for a new receiver-on scene. Removing a reference from an existing scene removes it from that scene's preview even if it remains in the template. With the [lamp example](examples/switch-scenes.proposal.json), **Reading lamp > Blu-ray** shows an optional off action before setup. A room without switches has no Switches row.

The Windows simulator reads assignments from the loaded file. **Link saved** means the role has a valid entry in that map. It says nothing about reachability or power. Missing roles show **Unlinked**. If the map fails validation, including duplicate assignments, the list shows **Check links**. Both simulators still use mock outlets. The preview makes no Home Assistant requests.

## Link an outlet

Open **Scenes > Settings > Switches > Plug A > Link outlet**. Choose **#2 Media rack** and confirm. Plug B now offers **#1 Media rack** and the other free outlets. The numbers refer to the original list and stay the same as it filters. Tap **#2 Media rack** on Plug A to replace it or choose **Unlink outlet**. **Back** cancels a pending change. No step sends a power command.

The P4 and the Windows factory wheel offer five simulated outlets. **Demo link** lasts for this session and clears on restart or **Restore defaults**. Assignments affect the picker. The scene worker continues to run against simulated switch roles.

### Save private assignments on Windows

1. In `config.local.json`, add `switch_options` inside the existing `home_assistant` object. Use the [fictional example](examples/home-assistant-links.example.json) for the format. To start with unlinked roles, copy only the list and supply your own IDs. Each entry needs a label and a distinct `switch.*` entity ID. Include any outlets already linked to active roles.
2. Run `.\run.ps1` normally. Select an outlet on the dial. **Local settings** on the confirmation page means this change will update `home_assistant.switches.<role>.entity_id`. Unlink removes that role's entry. The list, observer assignments and public undo copy stay intact.
3. Check the result offline with `.\build\Release\puck_config.exe links`. Only the configured labels and outlet numbers appear on the wheel. The picker does no discovery, authentication or state reads.

An existing private map without `switch_options` stays read-only. `--config FILE` also leaves private links read-only. **Check links** means the map or editable list needs correction. If another edit changes the list, changes the role's current link or takes the selected outlet before confirmation, the save fails. Reopen the simulator to refresh the list.

## Try a scene draft

Open **Scenes > Settings > Switches > New scene** in the Windows simulator or the [emulated P4](../desktop/firmware/README.md). The shortcut follows the switch roles in rooms with at least one sub-scene and a receiver-on preset. The draft uses one existing preset's receiver, input, TV, audio and playback choices. It has its own switch actions and takes no tile.

1. Choose **Shield**. The dial copies the room's `new_scene_defaults` into **Before** and **After route** once. The factory suggestion is **Audio on** after routing.
2. For a quiet preset, open **After route**, tap **Audio on** to remove it and go **Back**. Open **Before**, tap **Audio off** and go **Back**. Omitting an on request alone would leave an already powered plug running.
3. **Review draft** shows each requested state, phase, requirement and link status. Opposite states within one phase and early power-on of a guarded outlet are disabled in the editor. The receiver guard still applies even when both lists are empty.
4. Tap **Try draft** to run the simulated scene. Watch the two off commands in the log. Once both finish, Home shows **Shield** above the volume and **Shield draft** below the formats. Choose the original Shield tile to turn the simulated plugs back on. Its name matches the player, so the second label disappears.

**Resume draft** keeps your choices when you leave Settings, switch sources or finish a trial. **Discard draft** asks for confirmation. A restart or **Restore defaults** also clears the in-memory draft. Existing scenes keep their own references when the template changes. A change to a shared sub-scene applies to every scene that references it.

### Save a scene object

Tap **Review draft > Save draft JSON**. Saving never starts the scene.

- In the [P4 monitor](../desktop/firmware/README.md), click **Download draft JSON** to keep `scene-draft.local.json`. The same control works with a custom firmware preview. **Last export** keeps the last snapshot through edits, trials and discards. Save again to update it. Download before restarting the board or reloading the page.
- In the normal `.\run.ps1` simulator on Windows, Save writes or replaces `scene-draft.local.json` beside the local configuration. The native `--config` preview keeps the draft in memory and hides Save.

The file contains one object for the `scenes` array. It includes the source route and audio settings plus the selected group IDs in order. An explicitly empty list stays empty. Private Home Assistant mappings stay out of the file. A custom input name can still identify local equipment.

Save leaves the active wheel, its undo file and the four scene tiles unchanged. To keep the preset, insert the object into a copy of your `scenes` array, choosing a unique ID and label. A full picker needs one item replaced. Keep `demo.initial_scene` valid. Preview the complete file with `puck.exe --config FILE` before using the usual [settings workflow](../README.md#preview-and-recover-simulator-settings).

### Where the links live

- The [example with a lamp](examples/switch-scenes.proposal.json) combines room and scene fields. The factory configuration includes only the two audio outlets.
- A public switch ID such as `sub_a` names one stable slot. Its label, provider and feedback rule travel with the wheel. The slot ID is also the key in [the local Home Assistant mapping](examples/home-assistant-links.example.json). Merge that mapping into the existing private `home_assistant` section. The sample IDs are fictional.
- The built-in wheel has no household IDs. A local installation or a private provisioning file supplies them. An unlinked slot works against mocks. For live use a missing required link blocks dependent changes and names the missing role. An empty link never means "all switches."
- Apply, undo and factory reset preserve the existing private Home Assistant section. Exports and recovery copies contain only the public switch definitions. The dial receives labels, numbers and assignment status. The file adapter keeps the private IDs. If a definition changes role or provider, ask for a fresh binding before live use. A reset or import never arms live control.

## Switch definitions and worker behavior

| Field | Meaning |
|---|---|
| `subscenes.<id>.set` | One desired `on` or `off` per logical switch. Omission leaves its state alone. No toggles or automatic inverse on exiting a scene. |
| `before` | Resolve these sub-scenes on entry before starting the main equipment changes. |
| `after_route` | Resolve these after the requested power and input are confirmed, before per-source audio adjustments. |
| `receiver_on_ms` | Require this much continuous confirmed receiver-on time before enabling those switches. The wait can overlap routing. |
| `required` | Defaults to true. A failed required step stops dependent work. An optional accessory can fail with a visible warning while the rest of the scene continues. |
| `receiver_guard` | Require the referenced off targets around every receiver power change, including one caused by linked TV power or a fallback command. The lead time applies before a possible shutdown. |
| `all_off` | The existing center action keeps its receiver and TV off targets and uses its own `before` and `after_route` lists. No extra tile. |

Resolve names once when loading. Keep references one level deep. Reject unknown references, empty groups, duplicate output bindings and conflicting goals within a phase. Combine identical targets in a stable order. A temporary guard can require a switch off before its final on goal. Reject any definition that could power a guarded switch early, leave it on with the receiver off, or make the guard optional.

**A room with no subs** can omit the guard, the audio groups and their references. It can still use a lamp or no switches at all. **A quiet listening preset** can put `audio_off` in `before`, leave `after_route` empty and keep the receiver on. Simply omitting `audio_on` would leave any already powered subs running.

**Why the guard is separate.** Shield -> Roku should usually leave the subs on. Shield -> Phone can involve a TV standby command that also powers down the Denon. The planner knows whether a power change is necessary. Applying an exit script to every scene would needlessly cycle the subs on a plain input change. Putting the guard only on All off would miss the linked TV case.

- **Starting audio.** If the receiver is off and either sub is on, resolve the off group first. Confirm receiver power and the requested route. Start the three seconds from the confirmed power-on, using the later linked TV transition when applicable. Require fresh receiver, route and switch readings at dispatch. Skip already satisfied targets.
- **Stopping audio.** For a possible shutdown, start the three seconds when the last required switch reports off. Recheck every member using reads started at or after the deadline. A delayed, stale or unknown answer cannot authorize standby. A switch returning to on breaks the interval. If the receiver is already off, still resolve the off targets without an unnecessary standby delay.
- **Replacing a scene.** Cancel unsent work, timers and retries. Account for the one already accepted write against its original switch before acting on the new goal. A matching reading at the deadline wins over another command. Stop once settled so a later manual adjustment stays in effect.

## Feedback and Home Assistant

Use `feedback: state` for each linked switch or light. The [Home Assistant service call](https://contributors.home-assistant.io/core/internals/rest-api/) requests the change. A separate `GET /api/states/<entity_id>` must report the requested state. Posting to the state endpoint would only change HA's representation of the device. An optional switch can time out with a warning. It still needs the same evidence to count as confirmed.

| Accessory | What counts as feedback |
|---|---|
| Subwoofers A and B | Each linked switch reports Off, and both pass the final check after the lead time. The report describes HA's view of the switch. Verify the actual loads separately. |
| Reading lamp | A targeted read after the command reports the desired state. The lamp can be optional in a scene. It can also be a standalone [button](button-actions.md#bind-a-lamp). |
| [Movie lights](button-actions.md#bind-a-lighting-scene) | `accepted` means HA accepted a single request. A [scene entity](https://www.home-assistant.io/integrations/scene/#the-state-of-a-scene) records activation time. It cannot supply an on/off reading for a prerequisite or a receiver guard. |

The parser accepts only `state` for switch feedback. No independently measured [binary sensor](https://www.home-assistant.io/integrations/binary_sensor/) is linked to these loads. Consider one only if the switch report disagrees with the load. First compare both directions, the sensor's polarity and delay, and what HA reports when the sensor disconnects. An unavailable sensor cannot establish Off.

The [observer](../modules/ha_observer/README.md) normally polls every 5 s and displays data for up to 12 s. The [switch reader](../adapters/home_assistant/ha_switches.h) uses the same response decoder and Windows transport. It asks for one GET per missing reading or confirmation interval using the [sequencer's](../modules/sequencer/sequence.h) attempt number. Only exact on/off reports for the requested entity count. The stock timeout is 4 s and samples expire 5 s after dispatch. A longer standby lead renews the readings before they expire. Each protected outlet still needs a new read started at or after the end of the lead.

The [switch test](../tests/desktop/ha_switches.cpp) connects the worker to a [local HTTP service](../tests/desktop/integration/mock_switches.py) on `127.0.0.1` using fictional entities and a test token. Only this test and the [All off rehearsal](#rehearse-all-off) link the [Windows sender](../desktop/home_assistant/switch_action.cpp). The viewer stays read-only. The normal dial and planner continue to use simulated switches. The emulated P4 can [run the same scenes through its enrolled HA account](../desktop/firmware/README.md#run-scenes-with-the-saved-ha-links) against a separate HTTPS test server.

### Delayed feedback

Try [Delay HA state](../desktop/firmware/README.md#run-scenes-with-the-saved-ha-links). A switch can change while the first state read still reports its old value. A retry requires another read started in the new attempt. An older report cannot trigger a duplicate command, even if it arrives after the retry starts. After reconnect, obtain fresh readings for the current links.

A loopback experiment used the [PC client](../desktop/room_pc/equipment/home_assistant.py) and the [HA fixture](../tests/desktop/room_pc/ha_peer.py). A test-only WebSocket supplied a snapshot and changes for one switch, following HA's [filtered entity subscription](https://contributors.home-assistant.io/core/internals/websocket-api/). Both paths observed the same command. The event path requested a fresh GET on change. The ordinary path read immediately and checked again at the four-second retry if needed.

| Simulated report | Targeted read | Event followed by targeted read |
|---|---:|---:|
| Immediate | 4 ms | 4 ms |
| Delayed 250 ms | 4,009 ms | 263 ms |

These are medians of three commands per case on Windows, from dispatch to matching feedback. The socket was already open. Changing the switch while disconnected appeared in the next subscription snapshot. The trial excludes Wi-Fi, TLS and physical relay timing.

Keep targeted reads for now. Measure the first read after each physical change in HA-02. If reports frequently lag, compare an earlier reread with a subscription. A subscription could shorten the wait, but would still need a fresh snapshot on reconnect and independent final checks before standby.

### Using the switch adapter

The C++17 `ha_switches` target depends on the observer decoder and the sequencer. The owner keeps a single monotonic clock and runs transport work off the display thread.

1. Construct `ha::Switches` with the resolved entities in plan order and the worker's policy. Call `startScene()` when starting or replacing a goal. A replacement keeps the previous write in flight and discards earlier reads.
2. Call `sample(seen)` and pass `inFlight()` to the sequencer. Between scenes, `refresh(now)` can read one linked outlet whose observation is missing or halfway to expiry. A failed idle poll waits for a new scene or reconnect. For a missing or confirming step, `nextRead(step, now)` can request one GET. It also refreshes long standby waits. Complete each read once with `recordRead(reply, now)`, checking the reply against the requested entity.
3. At dispatch, `beginWrite(step, now)` returns an action only for a send decision with a fresh, opposite reading. The Windows worker passes it to `sim::sendSwitch` and records the result with `recordWrite(outcome)`. The service response never supplies a switch reading.
4. `lastWrite()` reports the acknowledgement. Both success and an ambiguous network failure require a new GET. A fresh on/off reading releases the pending command even on a mismatch. Only the sequencer can request another attempt. A permanent entity error disables that role. A permanent session error clears all observations and sets `stopped()`. Rebuild the adapter after fixing the connection.

After building the Windows Release tests, run both the portable timelines and the local HTTP checks from the repository root.

```powershell
ctest --test-dir build -C Release --output-on-failure -R '^(ha_switch_feedback|local_ha_switches)$'
```

The test server applies the first off command and closes the connection without replying. The worker checks the outlet before moving on. In a second case the server accepts every request but the outlet stays on. The worker stops after the configured three attempts and never authorizes standby.

### Rehearse All off

The [Windows fixture](../tests/desktop/integration/scene_shutdown.cpp) loads the factory All off scene, fixes the TV reading at off and runs the shared controller against [two local servers](../tests/desktop/integration/scene_shutdown.py). The Denon and both outlets start on. The clients use actual HTTP on `127.0.0.1` and the scene clock advances by 125 ms per main-zone read. The times show policy decisions in simulated time. They cannot predict how fast the installed outlets will respond.

To see the dial log for each case, run this from the repository root after building the Windows tests.

```powershell
ctest --test-dir build -C Release -V -R '^local_scene_shutdown$'
```

| Case | Requests the servers must receive |
|---|---|
| Normal | Turn each outlet off once and read it back. Three seconds after the last off report, read both again. Check the Denon model, request standby once and read the main zone to confirm. |
| Plug B changes but its service reply is lost | Read Plug B to confirm. Complete the same shutdown without a second write. |
| Plug B stays unreachable after the lost reply | Make three confirmation reads. The worker logs read retries 1/2 and 2/2, then blocks standby. |
| The Denon model changes before standby | Stop at the identity check. No standby request or corresponding `Sent` line. |

The test compares the channel, target and timestamp of every `Sent` line with the requests received by the servers. A sent request can still lose its reply. Only fresh observations complete the scene.

### Check both outlets on the emulated P4

The [scene tests](../tests/desktop/room_pc/test_live_scenes.py) run the live P4 firmware against local [Home Assistant](../tests/desktop/room_pc/ha_peer.py) and [Denon](../tests/desktop/room_pc/denon_peer.py) servers. After [building the live image and setting up the PC app](../desktop/room_pc/README.md#install-and-check), run them from the repository root.

```powershell
.\desktop\room_pc\.venv\Scripts\python.exe -B -m unittest discover -s tests/desktop/room_pc -p test_live_scenes.py
```

- Shield to Roku changes the receiver route and leaves both powered outlets alone.
- With service replies lost and Plug B still reporting its previous state once, the puck confirms both changes without repeating either command.
- If only B fails the final check, A still reads off. The puck names B and blocks standby. A manual volume step still works. **Retry off** requires fresh reports from both outlets.
- After shutdown, turning a protected outlet back on or losing its reading withdraws confirmation. Only a manual retry can start another shutdown. The retry skips outlets already off.

## One implementation and a baseline

The Windows app, console planner and P4 demo now tick one [scene controller](../modules/room_sim/README.md). The [host comparison](../tests/desktop/scene_hosts.cpp) interrupts shutdown while a plug request is outstanding and again on the last tick before receiver standby. Both hosts keep the accepted write and cancel the pending standby. The planner resolves each group once at load time and passes indexed targets to the same controller. The [sequencer](../modules/sequencer/sequence.cpp) has no JSON, Home Assistant or rendering dependencies.

These version 3 baselines still hold with indexed switch readings and the factory settings.

| Planner arguments | Behavior to retain |
|---|---|
| `off shield roku off` | First plug on at 3,250 ms. No plug writes between Shield and Roku. Last off confirmed at 5,000 ms, receiver standby at 8,000 ms. |
| `--tv-link standby shield phone` | Both plugs off before TV standby. The receiver follows the TV. Restore receiver power, select Bluetooth, then restore both plugs. |
| `--plug-b stuck shield off` | B off requested at 250, 4,250 and 8,250 ms. Stop at 12,250 ms with the Denon still on. |

The [room checks](backlog.md#reusable-switch-sub-scenes) cover the two physical outlets and board enrollment. The Windows observer remains read-only.
