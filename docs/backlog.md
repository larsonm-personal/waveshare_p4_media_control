# Media puck backlog

**First live milestone** — Turn the Windows dial down one step and see the Denon front panel and the puck agree. The TV, players, Home Assistant and IR node can all be disconnected for that test. The receiver must already be on. Leave power sequencing for a separate trial.

This is a checklist for one room. Start with [how to choose the next task](#how-to-choose-the-next-task). See the [review findings](#review-findings) and [module boundaries](#module-boundaries). The verified starting point is recorded under **BASE-01**. The unified Denon module, scene sequencer and duplicate switch checks are ready. Try the offline fault controls on the dial or run `puck_plan.exe --plug-b lost shield off` in the extracted Windows folder. Continue **AVR-02** with the receiver already on. Keep **AVR-04** for a deliberate live trial. Keep live dial writes disabled until the zone, units and a comfortable ceiling are confirmed.

| Order | Work | Finish line |
| --- | --- | --- |
| P0 | [First fixes](#first-fixes) | Trust the simulator clock and identify two independent plugs. |
| P0 | [Direct receiver](#direct-receiver) | Observe the main zone, then verify one deliberate, bounded change. |
| P0 | [Safe scenes](#safe-scenes) | Run Shield → All off with feedback, cancellation and both plug confirmations. |
| P1 | [Sources and display](#sources-and-display) | Finish the other three scenes and show measured playback and signal details. |
| P1 | [Closet IR](#closet-ir) | Learn one button independently, then permit only tested fallback actions. |
| P1 | [Physical puck](#physical-puck) | Reuse the same logic on the Waveshare and measure wake and battery behavior. |
| Later | [Optional work](#optional-work) | Take one item only when a real use case needs it. |

Start the IR learning trial any time the closet is accessible. Start the board checks when the package arrives. Neither blocks the Windows work. Each checkbox is one independently reviewable change or experiment. **Needs** lists prerequisites. **Offline** means no live equipment is required. A first build may still download dependencies. **Room**, **closet** and **board** mark physical verification. An experiment can finish with a documented limitation and the corresponding control disabled.

## How to choose the next task

**Reuse an existing library first.** For each new device, check whether a maintained client already covers the actions we need on the intended platform. Bring it in through the package manager or build system, pin a tested release, and record its upstream link, license and setup in the module. Keep downloaded source, package caches and virtual environments out of the repo and shared source archives. Avoid copying library code or maintaining a second implementation of the same protocol.

**Keep the integration small.** Add just the code that translates our requests and the library's observations. Leave pairing, protocol details and subscriptions with the library where supported. Put room choices and retry limits in the caller. Reuse the existing scene worker for desired state, bounded attempts and cancellation. Keep volume gestures in the UI. If the library requires a running PC or another service, evaluate that separately for the P4. The desktop can use a diagnostic tool without making the final controller depend on it.

**Work in progress belongs in the repo.** Track prototypes and untested integrations here. The confirmation rules below govern what the running dial shows and what live actions it enables. Keep unverified behavior explicit in the notes and tests.

**With the equipment off**, favor a dependency install, one useful read path, or a fix based on a known failure. Verify with the actual dependency and a small number of synthetic examples. Stop at the first question that needs the physical device. Leave guessed ports, wake behavior, supported commands, timing values and fallback sequences out of live code. Record the next observation and how to check it in the room.

**Current examples.** TV-00 uses the webOS client to look up the active TV input. SHIELD-00 uses the Android TV client to identify the foreground package. Compare both with the actual receiver input in the room. The LG may show a single HDMI port across all AVR sources, and a running Shield app can remain in front when the receiver switches away. The existing Home Assistant smart plug integration stays in place.

## Review findings

These findings describe the starting point. The Denon work subsequently extracted `desktop/dashboard.h`, removed the observer's demo dependency and replaced the polling label comparison with an explicit connection flag. CORE-01 now has a separate build. The offline scene and switch issues below are now covered by regression tests. IR-01 also addressed the two inconsistent transmission paths. HA-01 separated entity state and retry timing from rendering.

**Keep what works.** The Windows demo already has a clickable 466 × 466 LVGL face, a simulated dial, four scenes, dark-screen and sleep behavior, and configurable plug delays. The HA observer runs separately and only reads. The standalone IR client already learns and stores named waveforms. No scene in the simulator currently sends appliance commands.

| Current evidence | Consequence | Follow-up |
| --- | --- | --- |
| In a local probe, passing the same switch twice to `parseEndpoint` produced `2 / 2 on` from `observed`. | The observer is read-only today. Reusing that count for shutdown would give false confidence. | FIX-01, SUB-01 |
| With no timer callbacks between input events, a 3:56 track paused at 1 s still showed 3:56. Resuming at 11 s jumped to 3:46. Skipping at 13 s began the next track at 3:54. | `Room::press` changes playback state before accounting for elapsed time. Normal Windows ticks can hide this. | FIX-02 |
| The initial `observe.h` included `room.h`. HA data went straight to `Dashboard`. `App::poll` compared the display string `"Connected"` to decide when to read again. | A label change can stop polling. A receiver-only application would inherit the simulated room. | CORE-01, HA-01 |
| `Equipment` has one `subs` flag. `Room::update` acknowledges up to five steps synchronously. | The demo cannot exercise delayed, contradictory or partial replies. | SCENE-01, SCENE-02, SUB-01 |
| The initial `ir.py` fixed the expected name to one node. Named `send` previewed by default, while legacy `replay` transmitted immediately. | The two CLI paths needed a common explicit transmission flag and configurable node identity. | IR-01 |
| At review, Git tracked the 12 closet IR files in `7117dd1`. The Windows sources, tests and survey were present only in the working tree. | A fresh checkout could not reproduce the desktop app. | BASE-01 |

At the initial review the Windows release build passed `.\run.ps1 -Test` with four CTest targets. The seven client tests also passed in the IR module's own environment. These cover synthetic data, loopback HTTP, rendering and the capture ring. The display tests now check labels, elapsed time, enabled controls and hit regions. They also sample the center pixel and write LVGL images for visual review. The full Windows check `.\run.ps1 -TestAll` passes fifteen CTest targets with the four client environments installed. The portable build passes three. Actual plug timing, HDMI-CEC effects, receiver control and P4 operation remain unverified.

## Module boundaries

Keep one application with a few small libraries. The application decides what this room should do. A reusable module handles one job. A small function and a test are often enough.

| Part | Owns | Keep outside |
| --- | --- | --- |
| Per-device code | Map library calls and results to explicit commands, units and observations | Scene names, other devices, HA entity assignments, screen text |
| Room policy | The four scene targets, timing, volume limits, retries, interlocks and routing | Network calls, threads, rendering, system clocks |
| Display and input | Round hit map, view data, LVGL drawing, volume step batching and pending dial changes | Device protocols, secrets, deciding which equipment to power |
| Windows and P4 | Clocks, storage, network I/O, physical inputs, scheduling and wiring the parts together | Duplicated scene or volume rules |
| Closet IR | ESPHome package, capture history, durable command format and client | Household codes, Denon fallback decisions and plug timing |

**Example.** A project can copy `modules/denon` to handle input, volume, mute, sound processing, power and readback together. Room wiring, the volume ceiling and subwoofer timing stay with the calling application.

**For each reusable change** keep a narrow public header or import, an example with fake data and a test that runs without the room. Pass time and results into decisions. Keep dependencies private to the target that uses them. Prefer plain values, explicit units and named functions. Extract shared code when two real uses agree. Skip plugin registration, a generic device hierarchy, a message broker, a required PC service and separate repositories. Keep room-specific labels, addresses, credentials and captures out of the examples.

**Where to put code**

- Give a reusable device client a folder such as `modules/denon/` with its own sources, tests, short README and minimal build instructions. Do the same for another protocol when its first real use arrives.
- Keep personal decisions in `src/`. A rule like “Phone leaves the TV off” belongs in a scene target. A rule like “never shut down before the last switch confirmation” belongs in one policy function shared by IP and IR.
- Keep sample data, virtual time and Win32 event handling under `desktop/`. Use the board project only for hardware and platform concerns. Wire concrete functions together at startup. A new player should require a route, a client and a focused test, with no edits to other device clients.

## First fixes

- [x] **FIX-01 — Reject duplicate plug IDs** · Offline
  - In `desktop/observe.cpp`, validate uniqueness in `parseEndpoint` and keep the identity of each switch through decoding. Allow an empty list for observation. Require the two distinct configured switches for this room's automatic power sequence.
  - **Verify** with `tests/test.cpp`. Repeating `switch.sub_a` fails configuration. A missing or mismatched B stays unknown even if A replies twice. The optional observer still runs without plug IDs.

  - **Completed**. The observer rejects repeated switch IDs and checks each reply against its assigned entity. Missing, repeated and swapped replies cannot stand in for a second plug. The offline sequencer takes two distinct readings. HA-02 still needs verified physical outlet assignments.

- [x] **FIX-02 — Account for elapsed time before changing tracks** · Offline
  - In `desktop/room.cpp`, advance the old playback state to the event time exactly once before pause, resume, seek or selection. Keep the simple integer clock.
  - **Verify** with the review timeline and no intervening ticks. Expect 3:55 on pause and resume, then 3:56 on skip. Repeat with frequent ticks and a second update at the same timestamp. Results must agree.

  - **Completed**. The simulator accounts for elapsed time before changing playback state. The regression passes with and without intermediate ticks.

- [x] **BASE-01 — Make the current checkout reproducible** · Offline
  - Review the untracked root build files, sources, sample config, tests, docs and ignore rules. Save the intended baseline in Git. Exclude build products, local configuration, virtual environments, secrets and learned commands. Record the dependency pins and clean-build commands.
  - **Verify** from a fresh local checkout with only documented prerequisites and a fresh build directory. Check all registered CTest targets and run the IR tests with the pinned dependency so the transmitter-selection test cannot silently skip. Record any first-build downloads.
  - **Verified from a local clone of `da943d5`**. The 105 tracked files include the simulator, tests, standalone modules, example configuration and build instructions. The working tree stayed clean after the build. Private connection settings, pairing data, local IR libraries, populated ESPHome secrets, build directories and Python environments stay outside Git.
  - **Reproduce** with the full test setup in `README.md`. A fresh Windows build fetched the pinned LVGL, nlohmann/json and TinyXML-2 archives. Four separate Python 3.12 environments installed the client requirements. The direct packages are pinned. Transitive versions can change. Visual Studio 2022 reported C5287 enum warnings in LVGL 9.5.0.
  - **Results**. The dependency-free build passed all three tests. `.\run.ps1 -TestAll` passed all 14 targets. A separate verbose run passed all nine IR tests, including node identity and transmitter selection, with no skips. The full check rejected a missing library, a mismatched version and a missing Android TV test registration.

- [x] **CORE-01 — Separate the reusable code from the Windows dashboard** · Offline
  - Keep `src/puck.*` pure. Move the desktop `Dashboard` out of `room.h`. Keep `Face` as view data. Put the shared observation types next to their first consumers. Move demo JSON and sample tracks out of the observation path. Remove header-wide namespace imports that mask ownership.
  - **Verify** in `CMakeLists.txt` and tests. A core-only build runs timing and hit tests without fetching LVGL or JSON. A Windows observer can start without constructing `Room` or validating `demo`. Normal launch still opens the same four scenes.

  - **Completed**. The observer bypasses the demo. `PUCK_CORE_ONLY=ON` runs input, timing, scene and volume tests without fetching desktop dependencies.

- [x] **HA-01 — Return observations independently of the screen** · Offline · Needs FIX-01, CORE-01
  - Split `desktop/observe.cpp` into HA decoding and presentation. Keep WinHTTP in `desktop/home_assistant.cpp`. Map replies by configured role and entity. Replace the label comparison in `desktop/main.cpp` with an explicit poll outcome. Retry transient failures with bounded backoff. Stop on invalid credentials or configuration.
  - **Verify** with `tests/mock_ha.py`. A delayed player, malformed response, 401, redirect and disconnect have distinct outcomes. Healthy readings retain their own timestamps and expire independently. Changing the status text never changes scheduling. Observer mode sends only GET requests.

  - **Verified offline**. `modules/ha_observer` decodes and times individual entities. The Windows loopback test stalled a player past the HTTP timeout, then confirmed recovery with the Denon and TV still visible. It also covered invalid JSON, a closed connection, 401 and a blocked redirect. Standalone tests cover freshness, backoff and the three-attempt limit. **Retry reads** or **R** restarts exhausted reads only. The observer makes no device changes. HA-02 remains separate.

## Direct receiver

- [ ] **ROOM-01 — Write down the actual wiring and operating limits** · Room
  - Record the Denon main zone, input names and devices on each HDMI port, LG model and ARC/eARC route, CEC behavior, player models, always-on equipment and the two existing HA plug roles. Compare the physical displays in standby, active and muted states. Agree on a conservative live volume ceiling.
  - **Verify** by mapping all four scene names to real routes. Keep unknowns explicit. Put private mappings in ignored local settings and only anonymized examples in tests. Check whether powering down the TV also puts the AVR in standby.

- [x] **AVR-01 — Read a Denon response without the puck** · Offline
  - Start `modules/denon` with a small main-zone request builder and parser. Keep the wire format in this folder. Return power, native input, volume with units, mute and sound mode when present. Represent missing fields explicitly. Keep transport and retry decisions at the caller.
  - **Verify** with a tiny consumer and recorded or synthetic responses for standby, active, mute, alternate zones, missing values, a half-step and invalid input. Build the example without Win32, LVGL, HA or scene code. Neither silence nor a parse error means standby.

  - **Completed** in `modules/denon`. Standalone C++17 parser and Windows HTTP tests passed. The CLI decoded a live standby response without HA or LVGL.

- [ ] **AVR-02 — Observe the installed receiver directly from Windows** · Room · Needs AVR-01, CORE-01
  - Add an opt-in direct read mode beside the demo and HA observer. Read a main-zone host from ignored local settings. Start with bounded local HTTP reads so HA can keep its existing connection. Capture sanitized standby and active responses. Check standby reachability without changing receiver settings. Time-stamp each result and expire it visibly.
  - **Verify** against the front panel and a manual mute or input change. Block the test endpoint, restore it and confirm recovery without freezing the face. With HA absent the reading still updates. This mode issues no control commands and never substitutes demo values.

  - **In progress**. The read-only `--denon` viewer and standalone reader confirmed the installed receiver in standby. In a separate loopback trial, the packaged viewer received a simulated HTTP 503, checked the model again 5.1 seconds later and resumed polling. It stopped requesting diagnostics when the fake receiver entered standby. Still check the physical front panel, a manual state change and recovery on the room network.

- [x] **AVR-03 — Bound each turn of the dial** · Offline · Needs AVR-01
  - Implement volume policy as a pure calculation over confirmed level, step, ceiling, pending request and time. Start with 50–100 ms batching, a tested batch cap and one outstanding write. Reconcile manual remote changes. Treat mute as a separate explicit desired state.
  - **Verify** single steps, direction reversal, a large burst, an external level change, stale state, mute, timeout and reconnect with a fake receiver. Never exceed the configured ceiling, resend an ambiguous relative command or replay an old burst. No live ceiling means volume writes stay disabled.

  - **Completed**. The independent `modules/ui_volume` tests and `--denon-demo` cover single steps, reversal, mute, bounds, lost confirmation, standby, disconnection and remote takeover. Confirmed a single request after dropping a reply in the Windows app. No live controls were armed.

- [x] **AVR-06 — Unify receiver controls** · Offline
  - One Denon library owns absolute volume, mute, input, power, listening mode, compression, Loudness Management, Dynamic EQ and Dynamic Volume. The simulator translates UI dial requests into these commands. Neither library depends on the other.
  - **Verified** the X3900H metadata and combined read request in standby. Loopback tests cover source selection, both compression controls, unchanged settings, missing fields and standby. Active hardware trials remain open under AVR-07.

- [ ] **AVR-07 — Check the installed receiver's source and processing controls** · Room · Needs AVR-02, AVR-06
  - With the receiver already on at a comfortable level, record the current route and settings. Confirm factory input IDs against the wiring. Compare the read-only viewer with the receiver menu for PCM and a compatible Dolby or DTS source.
  - **Verify** one explicit change at a time. Check the reported source, compression, Loudness Management and Audyssey options, and restore the original settings. Record any mode-specific availability and automatic decoder names.

- [ ] **AVR-04 — Try one deliberate downward step** · Room · Needs AVR-02, AVR-03
  - Add a separate, visibly armed control mode. Confirm main-zone identity, current power, scale and configured bounds before sending anything. Start with an already-on, quiet receiver. Change one step downward and request an immediate `readFor(command)` on the worker. Defer diagnostics until the step is confirmed or times out. Only after the step is confirmed, check explicit mute against an independently observed state.
  - **Verify** that the front panel and display agree, a second remote can take over, and disconnect discards pending steps. Demo and observer modes cannot write. Restart disarms the controls. Leave source selection, automatic wake and playback outside this trial.

- [x] **SIG-00 — Read main controls before optional signal data** · Offline · Needs AVR-01, AVR-06
  - Show volume, mute, input, mode and power from a single main-zone query after identification. Use the same read for input and mode confirmation. Read the signal separately, then check the active input and listening mode again before attaching it.
  - **Verified** with a loopback receiver. Switching from BD to MPLAY mid-query discards the old PCM and processing data. An absent diagnostic endpoint leaves the main zone readable. The desktop tests cover a volume change during playback, independent expiry of signal and main-zone data, and a failed read followed by recovery.

- [ ] **SIG-01 — Separate the incoming signal from the listening mode** · Room · Needs AVR-02, SIG-00
  - Compare the receiver's INFO screen with direct diagnostic responses for stereo, multichannel and HDR examples. Record confirmed codec, channels, sample rate, processing mode, HDMI input/output resolution and HDR separately. Keep slow diagnostics off the dial's request path.
  - **Verify** with redacted fixtures. A listening mode never fills a missing codec. A TV app never supplies an inferred resolution. Old diagnostics disappear during an input change and unsupported fields stay blank.

  - **In progress**. The audio and video queries were accepted in standby. Retained fields were observed and are suppressed. SIG-00 covers input changes offline. Compare active formats with INFO, including a format change on the same input, before closing this item.

## Safe scenes

- [x] **SCENE-01 — Describe targets separately from observations** · Offline · Needs CORE-01
  - Replace `Equipment::input` as a scene identifier with an observed route. Extend `config.example.json` with versioned targets for Disc, Shield, Roku, Phone and All off. Give each device an explicit on, off or leave-alone target, plus an optional input, playback recipient and sound requirement. Keep examples inert. Preserve existing version 1 demo files.
  - **Verify** table-driven plans for each scene, a mismatched route and an already satisfied room. Phone leaves the TV off. Devices assigned leave-alone receive no power command. Invalid routes report the offending field and never enter live mode.

  - **Completed**. Version 2 defines the desired receiver, TV, input, sound and playback recipient for all five targets. The simulator uses the observed input separately and still accepts version 1 files. All 25 simulated starting and ending combinations pass.

- [x] **SCENE-02 — Run the same decision logic with slow or missing replies** · Offline · Needs SCENE-01
  - Store the desired scene. On each tick, compare the latest equipment readings with that target. Retry an explicit state change only while the difference remains. Keep the timing rules in the portable worker.
  - **Verify** a scene change during shutdown, feedback at a retry deadline and a stuck device. A later physical remote change is respected once the worker finishes.

  - **Completed**. The demo shows the current attempt. The defaults are three attempts per device and four seconds per attempt. A user can retry after failure or choose another scene. A future live adapter must account for commands already transmitted.

- [x] **SCENE-04 — Apply audio preferences after the input changes** · Offline · Needs SCENE-02, AVR-06
  - Support optional sound mode, Loudness Management, compression, Dynamic EQ and Dynamic Volume on each active target. Leave playback volume and mute alone. Use the existing worker to confirm one change at a time and stop after the configured attempt limit.
  - **Verified** with a delayed CBL/SAT input, a new scene during a pending command, separate retry counts for successive settings and simulated Bluetooth without compression. The remaining supported settings still take effect. Physical controls and per-source availability remain under AVR-07.

- [x] **SUB-01 — Require both plug confirmations around receiver power** · Offline · Needs FIX-01, SCENE-02
  - Give each switch its own value and observation time. With the AVR off, resolve unexpectedly live subs first. On startup wait for the route and the configured delay from confirmed AVR on. On shutdown start the lead at the last confirmed plug off. Recheck before every power action, including IR and TV commands that can trigger CEC.
  - **Verify** with default 3 s intervals. AVR on at 1 s permits subs no earlier than 4 s. A off at 2 s and B off at 5 s permit standby no earlier than 8 s. Unknown, stuck or re-enabled B blocks it. Selecting Shield at 7.9 s cancels the shutdown. Switching between active sound scenes keeps both plugs up.

  - **Completed**. The last confirmed off reading starts the lead. Both switches need fresh reports at the deadline. A delayed response uses its arrival time. Tests cover interrupted waits, disconnected plugs, an outlet returning to on and a linked TV. All power actions in this test are simulated.

- [x] **SCENE-05 — Rehearse a sequence and show why it waits** · Offline · Needs SCENE-02, SCENE-04, SUB-01
  - Run `puck_plan.exe` from the Windows bundle for Off → Shield → Off. The console and dial share the room, scene parser, mock devices and worker. The console advances virtual time and shows requests, readings, wait reasons, attempt counts and the final state. It omits connection details and custom input names.
  - **Verified offline** with normal, slow, missing and stuck Plug B. A two-second response plus the three-second lead delays receiver standby until five seconds after requesting B off. A missing reading or a stuck plug prevents standby and stops the sequence. No network client runs.
  - **Fixed during rehearsal**. With one 125 ms attempt and no added delays, a valid scene previously ran out of time before all five sound settings were tried. The whole-scene deadline now budgets for each step, including named settings. An on-time final reading wins and a changing target still reaches the hard stop.

- [ ] **HA-02 — Use the two existing HA switch entities** · Room · Needs HA-01, SUB-01
  - Keep the current Home Assistant Tapo integration unchanged. Require exactly two distinct, verified outlet IDs for control. In the opt-in controller only, request explicit on/off for the configured pair through HA. Verify each returned state independently. A service acknowledgement only confirms submission. Start with fresh reads and add a subscription only if measured latency needs it.
  - **Verify** first with the loopback service, then with the loads disconnected. Loss of HA or one entity holds dependent power actions and identifies the missing switch. Direct AVR volume remains usable. No plug credentials, direct Tapo client or HA configuration changes are needed.

- [x] **TV-00 — Integrate the webOS client for desktop observation** · Offline
  - `modules/lg_webos` installs [aiowebostv 2.0.3](https://pypi.org/project/aiowebostv/2.0.3/) from a requirements file. Use `pair` for explicit registration, `status` for one reading and `watch` to observe the physical remote. Keep the local key out of output and shared files. The C++ simulator remains independent.
  - **Verified offline** with the installed library and mocked connections. Covered app and input changes, retained state in standby, saved key reuse, failed registration, disconnection and duplicate updates. Physical pairing and route checks remain open.

- [ ] **TV-01 — Identify the actual LG route** · Room · Needs TV-00
  - With the TV already on, use `pair` once. Run `status` from a fresh process, then `watch`. Compare a built-in app and the HDMI input that carries the AVR. Switch sources on the Denon using the existing remote. Record which fields change, the LG model, input ID, sound output and any CEC side effects for ROOM-01. Leave missing data unknown.
  - **Verify** key reuse after reconnect, app-to-input mapping against the TV menu and how the receiver route differs from the TV route. Check whether the TV reports standby before losing the connection. A lost connection alone cannot confirm power off.

- [ ] **TV-02 — Check whether a separate LG command is needed** · Room · Needs TV-01, ROOM-01
  - If the TV already follows the receiver reliably, record that observation and close this item. Otherwise use the existing library for the first missing action. For an input change, check the current route before sending and wait for a matching reading. Only test wake or standby after verifying the CEC and subwoofer power rules.
  - **Verify** the physical display and receiver agree, a failed TV request leaves direct receiver controls responsive, and no always-on PC is required by the proposed board path. Select a board-compatible dependency separately during BOARD-03.

- [ ] **AVR-05 — Verify explicit wake, standby and input commands** · Room · Needs AVR-02, HA-02
  - Keep command encoding in the Denon module and the interlock in room policy. Use observed standby behavior to choose a direct main-zone wake method. Test one explicit command at a time behind the subwoofer checks. Measure readiness before selecting an input. Read back the native source, power and zone. Record any CEC effects. Keep IR optional.
  - **Verify** on an idle system. An already satisfied target sends nothing. A lost response triggers a read, never a power toggle. Other zones stay unchanged. Restore the initial state and document which operations worked with HA media entities unavailable.

  - **In progress**. The discrete main-zone power paths are covered by offline tests. No sender is connected to the viewer. Both subwoofer devices exposed two outlet channels, so confirm load mapping before an automated sequence.

- [x] **SHIELD-00 — Observe Android TV power and foreground app directly** · Offline
  - Install [androidtvremote2 0.3.3](https://pypi.org/project/androidtvremote2/0.3.3/) under `modules/android_tv`. Provide separate pairing, status and watch commands. Keep the local client identity private. Report the package ID independently of playback and receiver routing.
  - **Verified offline** with the installed library, temporary certificates and in-memory device messages. A failed pairing keeps the previous host. Late app updates appear, duplicate reports stay quiet, standby clears the app and a disconnect ends the session. The tool never sends player keys.

- [x] **CAST-01 — Check a known Cast receiver without pairing** · Room
  - `modules/cast_status` uses [PyChromecast 14.1.1](https://pypi.org/project/PyChromecast/14.1.1/) for read-only HDMI, app and volume reports. Keep missing flags unknown and leave control decisions to the caller.
  - **Verified** on the installed Shield and with three offline cases. See the Shield wake trial in `docs/design.md`. The Cast app ID and the native foreground app describe different things.

- [x] **SHIELD-WAKE-CLI — Prepare a manual wake command for a paired Android TV device** · Offline · Needs SHIELD-00
  - `modules/android_tv/wake.py` previews by default. A fresh asleep report and `--send` together allow one short `WAKEUP`. Only a later Android power report can confirm the result. No automatic retries or alternate commands.
  - **Verified offline** with the installed client. The tests decode the outgoing key, ignore app changes and repeated off reports, skip writes when awake or missing a reading, and leave timeouts and dropped connections unconfirmed.

- [ ] **SHIELD-WAKE — Confirm sleep, wake and HDMI behavior with the display visible** · Room · Needs SHIELD-WAKE-CLI, CAST-01
  - Pair Android TV Remote. Compare its power report, both Cast HDMI flags, the physical screen and the Denon input at Home, asleep and awake. Record the actual network connection and CEC effects. Confirm whether [simplified wake buttons](https://www.home-assistant.io/integrations/androidtv_remote/) affect the installed remote.
  - **Trial so far**. One Wake-on-LAN packet caused no observable change. An empty Cast launch returned an error while the HDMI reports changed to active. No media session started. Neither method is a confirmed wake action.
  - **Verify** with `wake.py` for the preview and `wake.py --send` for the trial. Check the display after the asleep case. Repeat while already on and expect no key. Check that an existing app stays in place and that the receiver and plugs follow the intended power sequence. Leave automatic wake disabled until confirmed.

- [ ] **SHIELD-01 — Route transport to the selected Shield app** · Room · Needs ROOM-01, CORE-01, SHIELD-00
  - With the Shield visible, pair the observer once. Start `status` from a new process, then use `watch` while switching apps, opening search, entering standby and waking with the physical remote. Record model, package IDs, keyboard behavior and whether standby drops the connection. Switch the Denon away and back to check which observations identify the active route.
  - Test direct Android TV navigation, play/pause and skip on the actual apps. Record separate capabilities for accepting a key and reporting playback. Use a small mapping at the app boundary. Evaluate Bluetooth output only if a concrete key or offline path is missing.
  - **Verify** play, pause, previous and next against each app used. Unavailable actions are disabled. Changing source mid-press cannot send the release or the next command to Roku. Volume and mute always stay with the AVR.

- [ ] **SCENE-03 — Rehearse one complete evening on Windows** · Room · Needs AVR-04, AVR-05, TV-02, SHIELD-01, SCENE-05
  - Use the offline trace from SCENE-05 as the reference for Off → Shield → All off. Compare the actual ordering and waits with the loads disconnected before normal use. Exercise a manual input change, a scene switch during shutdown, an HA outage, a TV timeout and a full LAN outage.
  - **Verify** actual device state against a timestamped, redacted sequence. No pending action survives cancellation or reconnect. Unknown power never displays as confirmed off. Losing the LAN leaves local navigation and a visible retry. No PC service is required by the eventual board.

## Sources and display

- [ ] **ROKU-01 — Add the Roku route** · Room · Needs SCENE-01, ROOM-01
  - Check the installed model, power behavior and mobile-control setting. [Roku's ECP guidance](https://developer.roku.com/dev/docs/external-control-api) restricts third-party commands. Clarify whether this controller can use ECP before implementing direct keys. Check available app observations and test the supported remote path. Allow a continuously powered player to stay on.
  - **Verify** navigation, play and replay in the channels used. An unsupported skip never becomes a guessed second press. Switching away leaves other players untouched.

- [ ] **DISC-01 — Add the Panasonic route** · Room · Needs SCENE-01, ROOM-01
  - Check the model's IP support for power, play, pause, chapter, disc menu and time. Record unsupported actions for manual IR learning. Prefer named buttons over menu macros.
  - **Verify** no disc, menu, paused and playing states. A missing duration hides remaining time. An ambiguous chapter response never triggers a second skip. Eject and power toggles stay manual.

- [ ] **PHONE-01 — Play phone audio with the TV off** · Room · Needs AVR-05, SCENE-01
  - Pair the phone directly to the AVR and select the confirmed Bluetooth input. Keep audio off the puck. Check reconnection, metadata and which endpoint actually accepts transport keys. Leave unsupported buttons disabled.
  - **Verify** a switch from Shield to Phone retains the subs, avoids an unintended CEC shutdown and clears the video fields. A disconnected phone never appears as playing.

- [x] **VIEW-01 — Show only confirmed controls and playback data** · Offline · Needs CORE-01, SCENE-01, FIX-02
  - Build `Face` from real or simulated values in one place. Route by the confirmed source. Show pending and unavailable states on the 466 px face as well as the desktop panel. Calculate remaining time from a timestamped position only while playing. Show an upcoming title only for a real queue.
  - **Verify** with fake clocks and representative renders for long UTF-8 titles, unavailable fonts, paused playback, seek, track change, live streams, partial faults and stale fields. Assert meaningful labels, enabled sectors and hit regions. Holding a Windows key cannot repeatedly toggle mute or playback. Unknown state keeps navigation available. Confirmed room off returns to scenes.

  - **Completed offline.** The shared face uses timestamped playback samples and explicit control availability. The simulator waits for a fresh matching input, drops early playback keys and keeps confirmed controls available when a plug drops out. The scene picker shows a stalled shutdown. Portable and Windows tests cover the clock, all 25 scene pairs, cancellation, stale data and disabled hits. Windows checks key repeat at compile time. Headless captures include a seek, track change, live stream, partial faults and missing glyphs. The built-in font uses `?` for unsupported characters. Real player capabilities remain with the device trials.

- [ ] **ROOM-02 — Check all scene changes and physical overrides** · Room · Needs SCENE-03, ROKU-01, DISC-01, PHONE-01, VIEW-01
  - Keep the 25 simulated start and end pairs passing in `tests/test.cpp`. Check the distinct physical paths in the room, including video → audio, audio → video, player → player and partially completed shutdown. Record actual timing and discrepancies.
  - **Verify** a source change clears old titles and routes controls only when confirmed. A manual change can supersede the target. Repeated selection does not cycle sound equipment. All off leaves independently owned devices alone.

## Closet IR

- [x] **IR-01 — Make the existing package easy to copy safely** · Offline
  - Keep `modules/closet_ir/esphome/iotorero_history` independently includable. Document the receive hook and transmitter ID. Let the client accept another expected node name while retaining identity checks. Keep `ir_library.py` independent of the network. Give RAM replay the same explicit transmission gate as named sends, with a migration note for old scripts.
  - **Verify** by copying the module alone into a clean directory. Generate ESPHome code with placeholder credentials, run the ring and Python tests, and use a fake second node. Preview makes no send call. Wrong node, ambiguous transmitter, expired ID and malformed timing pages fail closed. The installed firmware stays untouched.

  - **Verified offline**. The standalone C++ ring and nine Python tests pass with the pinned API client. A fake second node covers identity, single-transmitter selection and expiry just before replay. ESPHome 2026.11.3 generated code with temporary credentials for the AR01V3 config and a minimal second node. No device was contacted or flashed.

- [ ] **IR-02 — Learn and confirm one reversible button** · Closet
  - Use the current learning guide in `modules/closet_ir/README.md`. Capture two short presses of Denon Info, compare frames and save one in the ignored local library. Preview, then explicitly transmit once with the doors closed while observing the display. Record placement and carrier assumptions. Both CLI paths preview by default. Named `send` works offline for preview, while `replay` reads node RAM. Add `--transmit` only for the physical trial. The firmware's direct `ir_replay` action is always live.
  - **Verify** a visible result without relying on the blaster hearing itself. Confirm that a saved waveform survives a client restart, while an expired RAM reference is rejected. Keep device keys and learned signals out of the shareable package.

- [ ] **IR-03 — Qualify individual backup commands** · Closet · Needs IR-02, HA-02
  - Test Denon discrete on, standby and input selection separately from Panasonic menu, audio and subtitle buttons. Classify each as repeat-safe, manual only or unverified. Check optical reach. Keep RF433 disabled. Treat received remote keys as reasons to refresh state.
  - **Verify** repeat-safe power commands from both starting states under the plug interlock. Retain only independently observed successes. Volume steps, toggles, play/pause and menu sequences remain excluded from automatic recovery. Self-echo never produces another burst.

- [ ] **IR-04 — Use one qualified fallback without a permanent bridge** · Room · Needs IR-01, IR-03
  - Test a narrow direct ESPHome send path usable by the target board. Keep learning and editing in the desktop tool. Check API availability and memory cost before adding a board dependency. If impractical, keep manual IR available separately. Refresh state before and after one approved fallback per action and selection.
  - **Verify** a dropped IP response, confirmed success before fallback, no Wi-Fi, unavailable blaster, delayed acknowledgement and cancellation. Never equate an accepted IR send with a changed appliance. No duplicate or delayed output. HA failure still blocks plug-dependent shutdown.

## Physical puck

- [ ] **BOARD-01 — Establish a recoverable hardware baseline** · Board
  - Check the exact Waveshare revision, battery and radio module. Build the vendor example first. Record working ESP-IDF, BSP, wireless and LVGL versions, USB orientation, restore steps and a known-good artifact outside source control. Test panel, touch, direction pulses, IMU and wireless in isolation.
  - **Verify** clean rebuild and repeatable boot. Record actual encoder pulses per revolution, direction, bounce, button behavior and baseline memory. Do not assume the simulated 60 steps or a pushable knob.

- [ ] **BOARD-02 — Drive the shared face and input map** · Board · Needs BOARD-01, CORE-01
  - Add an ESP-IDF target beside Windows. Map touch, CW/CCW pulses, motion and power to the existing actions. Keep interrupts short. Give LVGL one owner. Check color format, clipping, font availability and memory. Keep haptic feedback optional.
  - **Verify** the same input traces on both hosts across center, edges, directions, long turns, and wake tap. A real turn counts once per detent. Haptics cannot trigger a motion loop. No physical media commands are needed for this test.

- [ ] **BOARD-03 — Run the proven network paths on the puck** · Board · Needs BOARD-02, AVR-02
  - Start with a read-only Denon session using board storage and network I/O. Reuse the desktop parser and policy. Add other paths only after their Windows trials. Keep keys private and refresh observed state after reconnect. Measure peak RAM and response time during network timeouts.
  - **Verify** with the PC off. The face remains responsive through HA restart, lost Wi-Fi and receiver standby. No stale command survives a reboot. Repeat the one-step and Shield trials only after AVR-04 and SCENE-03 pass.

- [ ] **BOARD-04 — Measure wake, idle power and first-turn behavior** · Board · Needs BOARD-03
  - Compare panel-off, light sleep and deep sleep with the actual battery and IMU. Start at 60 s dark and four idle hours to sleep. Inhibit deep sleep during active AV or a transition. Bound the grace period for stale readings. Test PWR and motion separately. Treat overnight knob wake as unproven.
  - **Verify** first detent applied once against fresh state after a dark-screen turn, wake tap consumed and no startup from an off-room turn. Record first-action latency, false wakes, idle current and runtime for each mode. Choose a measured light-sleep option if deep sleep loses the required input.

## Optional work

- [ ] **HID-01 — Accept one external keypad** · Board · Needs BOARD-02
  - Try one Bluetooth or USB keypad after checking the board's host support and power wiring. Add physical pairing mode, cancel, forget and rebind. Reuse the semantic input map.
  - **Verify** reconnect, a held key, disconnect and one changed binding without stuck keys, double presses or new scene logic.

- [ ] **HID-02 — Send navigation and text to Shield** · Board · Needs BOARD-02, SHIELD-01
  - Test Bluetooth keyboard output only for a demonstrated gap. Keep sending independent of keypad input. Check pairing, radio coexistence and a small allowlist of key reports. Attempt simultaneous relay only after HID-01 also works.
  - **Verify** each press is released when the source changes or a link drops. Disable relay if input and output cannot coexist reliably.

- [ ] **TEXT-01 — Try a paired phone keyboard** · Room · Needs SHIELD-01
  - Start with an existing paired control surface for D-pad, Back, Select, Next and short text. Show the destination before sending. Consider a wired USB HID output only after checking native-port availability and the cable to the target.
  - **Verify** changing the scene cancels unsent text. Keep text out of logs and saved settings. The physical remote remains usable without the phone.

- [x] **ADMIN-00 — Preview and recover simulator settings offline** · Offline · Needs SCENE-05
  - `puck_config` checks a complete simulator file and previews changes to scene targets, audio preferences, display timing, plug delays and worker limits. `apply` and `restore` write only with `--save`. A save stages a replacement beside the destination and keeps the previous valid scene settings in an ignored file. Connection details stay local.
  - **Verified** with temporary files and the compiled planner. A version 1 file migrates to version 2. An invalid interval and a blocked temporary write leave the active file intact. A second identical apply preserves the backup. Recovery keeps later observer changes, and a connection-only file can accept its first set of scenes. An exported scene file hides custom route names and still runs in `puck_plan`.
  - **Limits**. Use one writer at a time. The active document must remain readable JSON to preserve unrelated fields. The recovery copy retains private input labels. Use `export` for sharing.

- [ ] **ADMIN-01 — Use one validated configuration for edits and recovery** · Offline · Needs ADMIN-00
  - Reuse the scene parser and recovery behavior from ADMIN-00. As each feature arrives, extend the editable fields to cover confirmed volume bounds, button bindings, feature switches and administration settings. Use the same validation for forms and JSON. Keep pairing material and credentials outside exports. Keep the two existing HA plug assignments under the HA observer’s own validation.
  - **Verify** version migration, invalid timing, duplicate assignments, interrupted save and redacted export. A restore preserves unrelated settings and never silently enables writes.

- [ ] **ADMIN-02 — Enable local administration temporarily** · Board · Needs ADMIN-01, BOARD-03
  - Open a trusted-LAN HTTPS listener only on physical request. Show a one-hour countdown and immediate off action. Support initial password setup and change, bounded login attempts, session expiration and protected writes. Keep normal controls independent.
  - **Verify** closed by default and after reboot. Test timeout, manual closure, untrusted clients, repeated login failures and stale sessions with a local test setup. Keep it disabled if the intended trust arrangement cannot be established.

- [ ] **ADMIN-03 — Add a small setup page** · Board · Needs ADMIN-02
  - Expose the existing settings with form and JSON views. Offer manual hosts and optional confirmed Denon/LG suggestions. Show the matched model before saving. Expose pairing and rebinding only for implemented hardware.
  - **Verify** both editors produce the same validated file. A mistaken suggestion is dismissible, no background network sweep runs, and the previous configuration survives a rejected edit.

- [ ] **LIGHT-01 — Offer an optional Lutron scene through HA** · Room · Needs SCENE-03
  - Map one existing HA light or scene after confirming the bridge and desired behavior. Keep lighting outside the power interlock.
  - **Verify** loss of the light or HA cannot delay independent AV operations. The plug safeguards still apply.

- [ ] **DOCK-01 — Compare a removable Qi receiver with USB-C** · Board · Needs BOARD-04
  - Use the measured wired baseline. Check physical clearance, alignment, temperature, charging time, strain and continued access to the recovery port before choosing a dock.
  - **Verify** consistent charging and easy wired recovery. Keep the wired setup if the dock adds heat or unreliable contact.

## Sharing a module

Before offering any one module to another project, export just the module's own files and dependency declarations to a scratch project. Install the declared packages there using the documented commands. Build or import the smallest example, run the offline tests and confirm that the public API contains no personal scene names, addresses or hidden global state. Include supported versions, error behavior, limitations and attribution. Confirm licensing before distribution. Keep this a per-module check when sharing is useful.

The device research and initial wiring assumptions live in `docs/design.md`. The IR learning and restore procedure lives in `modules/closet_ir/README.md`. Check off an item after its verification passes and record the test or room observation alongside it. Keep protocol details with the module that owns them.
