# Finding an IR remote for the media puck

## Decision

The [Rust timing matcher](../rust/libs/ir-match/README.md) can search
a local pack on the puck. It streams one profile at a time. See the
[P4 measurements and storage decision](../modules/closet_ir/tests/direct/README.md#measure-raw-matching).
The desktop tools below provide offline comparisons.

Use [OpenInfrared at 31929ce275](https://github.com/openinfrared/database/tree/31929ce275a9addc79d13ef3ca559974ff89e4ec) as an optional desktop build input. The pinned archive has 5,368 JSON profiles. Its [Pronto Hex format](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/README.md) lets one small decoder handle unrelated brands. This set has separate power labels, inputs and receiver settings that are hard to learn from the buttons on a handset. A family name is a search lead. The archive contains no profile named AVR-X3900H, UB420 or UB820.

I compared two actual snapshots. [Flipper Devices IRDB](https://github.com/flipperdevices/IRDB/tree/f7b15366521cc81ba11b341538f0097bddbb748b) has 5,433 profiles, including ten Denon receiver profiles, thirteen Panasonic DVD profiles and thirty LG TV profiles. Its [MIT license](https://github.com/flipperdevices/IRDB/blob/f7b15366521cc81ba11b341538f0097bddbb748b/LICENSE) is attractive for reuse. The Denon receiver folder mixes raw, Kaseikyo and NECext signals and offers fewer explicit settings. The 196-label set is in OpenInfrared. A separate [community Flipper collection](https://github.com/Lucaslhm/Flipper-IRDB#readme) has a date boundary on its CC0 notice. The [guided picker](#guided-identification-with-beamhound) uses the Flipper Devices snapshot for broader identification.

[OpenInfrared's license](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/LICENSE.txt) is GPLv2. The generator keeps the upstream notice beside the generated menu. It records the source and revision in the menu and in each imported button. The ZIP, generated data and private command library stay outside tracked source. Before publishing a pack of derived data, check redistribution terms, source availability and attribution separately from the controller code.

## Links from pictured remotes

[Handset profiles](../modules/image_remote/README.md#protocols-and-buttons) record a default profile at this pinned revision. A key can name a different profile and must give the exact label. Check references and aliases offline with `python -B -m desktop.remotes check --archive PATH_TO_PINNED_ZIP`. The [assignment preview](../modules/image_remote/README.md#check-ir-candidates-and-prepare-assignments) matches worked trials by both origin and waveform. The puck only needs its checked actions and the household's named emitter assignments.

## What the snapshot actually contains

The dial offers four room shortcuts. The desktop search sees the full archive, including entries under Other. The table covers the four corresponding folders plus three additional Denon remotes and two Panasonic remotes selected from Other. The device-folder choice and menu order live in `desktop/ir/build_ir_menu.py`.

| Shortcut | Profiles with candidates / examined | Labels converted / read | Distinct frames within this group | Where to look first |
| --- | ---: | ---: | ---: | --- |
| Denon AVR | 18 / 24 | 836 / 1,257 | 768 | [DNK-04-01](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/AV%20Receiver/Denon/DNK-04-01.json) for Info, power, Quick Select, BD, Bluetooth, Dynamic EQ and Dynamic Volume. Compare [RC1120](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/Other/denon/DENON_RC1120_2.json) for Quick Select and [RC-896](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/Other/denon/RC-896.json) for receiver on/off. |
| Panasonic disc | 13 / 13 | 315 / 315 | 273 | [PAN-B0-00](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/DVD/Panasonic/PAN-B0-00.json) has audio, subtitle, skip, top menu and power labels. Check the actual player and its remote-control mode. A DVD listing alone cannot establish Blu-ray compatibility. |
| LG TV | 9 / 9 | 539 / 556 | 331 | [NEC-04](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/TV/LG/NEC-04.json) has HDMI choices and separate power labels. Check whether the closet emitter reaches the TV before spending time here. |
| Roku box | 7 / 7 | 119 / 119 | 105 | [Roku_4k](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/Cable%20Box/Roku/Roku_4k.json) has Home and navigation. Some other entries are for TVs or SoundBridge. Identify the actual box and IR receiver first. |

**47 profiles, 1,809 labels.** These are candidate counts after conversion. Equality here means the same carrier and signed microsecond timings after rounding and trimming the final idle gap. Two slightly different captures can still represent the same command. A family preview shows exact aliases in that profile. Find by function compares all families in the selected room shortcut. It collapses repeats of the same label and frame while keeping other spellings searchable. The function filter stays within one room shortcut. The 438 rejected labels had inconsistent pair counts or durations. No entry has been tested on the room hardware.

Leave the Shield on the Android TV / Bluetooth path. A remote that emits IR toward the receiver does not establish an IR input on the player. Keep the existing HA plug integration unchanged.

### Two findings that affect fallback

- **Denon frame length.** DNK-04-01 has 196 labels and 195 distinct frames. All 196 use 46 Pronto pairs, leaving 44 data pairs after a leader and trailer. The [Denon-K reference](https://hifi-remote.com/wiki/index.php/Denon-K) describes 48 data bits. Across the chosen Denon profiles 741 labels show **Check 44-bit frame**. This is a reason to compare with a capture. The importer leaves those pulses unchanged. Compare two short INFO captures and a second key against the database. Inspect leader, number of data pairs, repeats and the remote mode. If they disagree, use the learned frame and keep the discrepancy recorded.
- **A misleading LG label.** In NEC-04, `power_on` has exactly the same waveform as `POWER TOGGLE`. Uppercase `POWER ON` and `POWER OFF` have distinct waveforms. Preserve exact spelling and compare actual effects from both initial states. Exclude the ambiguous alias from automatic use. Other aliases can be harmless, such as two names for a menu key.

### Catalog coverage in the illustrated remotes

The [six profiles](../modules/image_remote/README.md#protocols-and-buttons) keep exact database labels, including useful references for guarded keys. The editor marks uncertain equivalences with the reason for checking them. Runtime eligibility is independent. A matching trial cannot turn a protected button into an IR fallback.

| Layout | IR references / keys | Notes |
| --- | ---: | --- |
| Denon RC-1262 | 41 / 45 | Bluetooth has `INPUT BLUETOOTH`. `INPUT NET` for HEOS and `INPUT V.AUX` for AUX1 are tentative. Main and Zone 2 select a target, the light is local, and Game sound mode differs from `INPUT GAME`. |
| LG MR26GA / MR23GN | 16 / 24 and 32 / 38 | Both have level and power references. Disney+ and LG Channels are from MR21GC. Its Netflix and Prime frames fail the Pronto reader. |
| Panasonic UB420 / UB450 | 40 / 46 and 32 / 34 | The N2QAYB000329 recorder provides tentative color, Option and Status matches. UB420 TV keys refer to a separate Panasonic TV code set. A disc subtitle toggle does not establish a CC setup command. |
| Shield 2019 | 0 / 16 | No matching IR receiver profile. The TV and volume target depend on the installation. |

The Denon `DNS-04` surround mode labels also fail the Pronto reader. The RC1120 Cinema and Music keys and the Pure Direct key may select individual modes. Compare against actual key behavior before assigning them. Denon NET/USB Skip and tuner tuning commands depend on the active source. Use the tuner-specific `TUNER PRESET SKIP/TUNE DOWN` or `TUNER PRESET SKIP/TUNE UP` for a separate capture comparison.

### Compare handset keys

For REMOTE-06 through REMOTE-08 and IR-07, these are **catalog labels only** from the pinned snapshot. The [four-press report](../modules/closet_ir/README.md#compare-with-specific-catalog-keys) checks exact timing counts, warnings and aliases. Keep each receiver zone and handset mode separate.

| Handset area | What the catalog can help test | Gap to check on the handset |
| --- | --- | --- |
| RC-1262 overlays | DNK-04-01 lists `INFO / OSD`, `RETURN / BACK`, `OPTION` and `GUI MENU / SETUP`. | Its directional labels specify NET/USB or iPod. Compare the general arrows and Enter in DNK-04-05 and DNK-04-07 separately. DNK-02-03 lists Page Up and Down. |
| Receiver inputs and playback | DNK-04-01 lists BD, Game, Bluetooth and a shared VCR/DVR/Media Player label. DNK-04-07 lists Phono, Tuner, CD and USB. | Check the factory source ID. A NET/USB skip label says nothing about phone transport. Keep input, mute and level on the guarded receiver path. |
| Modes, zones and presets | DNK-04-01 has Pure Direct, individual surround modes and five Quick Select labels. RC1120 has three Quick labels. | Neither inventory establishes the RC-1262's four sound-button cycles or preset levels. Keep Quick Select guarded, the side light local and Zone 2 out of main-zone trials. |
| Panasonic disc menus | In PAN-B0-00, `TOP MENU/DIRECT NAV` shares a frame with `TITLE`. `MENU` shares a different frame with `MENU/PLAY LIST`. | No explicit Home or Pop-up label here. Test the UB420's separate keys and the UB450's combined key only on the matching model. `SUBTITLE OFF/ON` shares a frame with `ON/OFF`. |
| LG navigation | In NEC-04, `ENTER` and `OK` share a frame. `RETURN` and `EXIT` also share a frame. `CC`, `CAPTION` and `CLOSED CAPTIONS` are one signal. | Check Back against Exit on the actual app. Wheel movement, the heart shortcut and long presses need separate observations. See [subtitle checks](button-actions.md#subtitle-controls). |

The first mark and space give a quick way to distinguish a length discrepancy from an entirely different family. These examples all specify 38,029 Hz. Timings below exclude the last idle space.

| Profile and label | Timing count | First mark / space (us) |
| --- | ---: | ---: |
| DNK-04-01, INFO / OSD or SLEEP | 91 | 3445 / 1736 |
| DENON_RC1120_2, BTN SLEEP | 99 | 3445 / 1604 |
| RC-896, RCVR STATUS | 31 | 263 / 763 |
| Denon_RC-1075, Display | 31 | 316 / 736 |

Even the two Sleep entries disagree on frame length. Preserve the difference until a physical capture explains it. Use reversible keys for the first trial.

## Guided identification with Beamhound

Try `.\build\Release\puck.exe --ir-picker-demo` or `.\puck.exe --ir-picker-demo` in the Windows download. Choose **Start with Power > Sample Power > Sample Vol + > TV > Aster > Panel 100**. The fictional set has thirteen profiles, including a second name for Panel 100. Try **No such button**, **Skip question** or **Back**. The next question changes with the evidence. **Choose by brand** works without a handset.

![An extra button splits the remaining sets](screenshots/ir/picker-press.png)

[Beamhound's C++ matcher](https://github.com/bfeller/beamhound/tree/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7/src/core) decodes a Power signal and weighs how much a second press, a category or a brand would narrow the list. The puck displays the library's labels and options on its scrolling touch list. It uses the public core directly. The Cardputer's [screen builders](https://github.com/bfeller/beamhound/blob/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7/src/app/app.hpp) are private to the keyboard and hardware app and use a 320 x 170 layout.

**Test suggested** is a preview. Skip it or view candidates. No key is sent and a skipped test provides no evidence. **Possible match** groups compatible results. Inspect a profile for aliases and the indexed button classes. Distinct profiles with no decoded buttons stay separate even if the builder assigned them the same empty set. Confirm any proposed command independently before assigning it.

### Choose an index

For broad identification use [Flipper Devices IRDB](https://github.com/flipperdevices/IRDB/tree/f7b15366521cc81ba11b341538f0097bddbb748b) ([MIT](https://github.com/flipperdevices/IRDB/blob/f7b15366521cc81ba11b341538f0097bddbb748b/LICENSE)). The Windows bundle includes its generated index and license. No additional download is needed there. For a checkout, the following opt-in build prepares the index. The source archive is pinned by revision and SHA-256.

```powershell
cmake -S . -B build -DPUCK_FLIPPER_DATA=ON
cmake --build build --config Release --target ir_flipper_data
.\build\Release\puck.exe --ir-picker .\build\ir\flipper.bin
```

For the existing OpenInfrared room shortcuts, the second target writes checked raw timing files under the ignored build directory. This keeps the same profile names as the function finder. Use the ordinary directory for quick experiments or `puck_ir_index FOLDER OUTPUT.bin` for a larger tree of `category/brand/model.ir` files. Use trusted, locally generated indexes.

```powershell
cmake --build build --config Release --target ir_picker_data
.\build\Release\puck.exe --ir-picker .\build\ir\picker
```

| Offline input | Profiles | Indexed | Decoded Power | Raw Power only |
| --- | ---: | ---: | ---: | ---: |
| Flipper Devices, all categories | 5,433 | 5,353 | 3,994 | 1,359 |
| OpenInfrared, four room shortcuts | 47 | 24 | 21 | 3 |

The Flipper index includes 20 Denon, 52 LG, 48 Panasonic and one Roku profile across categories. The room conversion includes three Denon, nine LG, eight Panasonic and four Roku profiles with a recognized Power label. All three indexed Denon room profiles have no decoded buttons. A raw Power match is only a lead. Use the [two-button comparison](#match-two-learned-buttons) for a second opinion, especially on Denon. The original OpenInfrared finder still covers profiles with no Power button. These counts measure index coverage only.

### Compare guided and four-press results

For IR-14, the [standalone picker test](../rust/libs/ir-picker/src/bin/ir_picker_tests.rs) can answer the real picker from one generated handset. It takes the first matching label for each question. If a key is missing or the picker suggests a transmission, it opens the candidate list. It sends nothing. After building the room index above and `ir_picker_tests`, run from the checkout root on Windows.

```powershell
$picker = ".\build\modules\ir_picker\Release\ir_picker_tests.exe"
& $picker --questions build/ir/picker Audio_and_Video_Receivers/Denon/DNK-04-01.ir
& $picker --questions build/ir/picker DVD_Players/Panasonic/PAN-B0-00.ir
& $picker --questions build/ir/picker TVs/LG/NEC-04.ir
```

All 24 indexed room profiles kept their original handset or decoded code set on the shortlist. A raw-only profile had to keep its own entry. The other 23 lacked indexed Power. For comparison, the four-press search used all 47 converted profiles with two synthetic presses per key, offset by -7 and +7 us. Both tests used the same catalog snapshot. The first answer below is always the simulated Power signal.

| Example | Guided answers and results | Four-press result |
| --- | --- | --- |
| DNK-04-01 | 1 answer, Power On. DNK-04-01 and DNK-07-06 stayed separate as raw Power matches. | Power On and Info left DNK-04-01. Its frame warning still applies. |
| PAN-B0-00 | 2 answers, Power toggle and Play. EUR511515A.DVD, PAN-B0-00 and Panasonic EUR511224.DVD remained. | Power toggle and Play left PAN-B0-00. |
| NEC-04 | 3 answers, Power toggle, Info and Return. NEC-04 remained. | Power toggle and Info tied NEC-04 with LG_32LF650V. Swapping Info for Return kept that tie. |

These are catalog comparisons. A physical run still needs independent presses, a second reversible key and a check of the actual handset labels. Keep the raw Denon cases unresolved until the length check passes.

#### P4 follow-up questions

The [P4 guide](ir-library.md#reading-a-match) starts with two pairs of raw
presses and asks about printed key names. The Windows picker above starts
from a Power signal, so its answer counts have a different starting point.
A host replay used the firmware worker and guide with all 5,368 pinned
profiles. Each signal came from the named catalog entry, twice, with
the [replay offsets](../tools/ir_raw_replay.py) of -8 and +8 us.
The replay supplied the pairs directly to the matcher. The emulated
receiver itself still supplies fictional Info and Menu presses.

| Source and key pair | Matches before questions | What the guide could distinguish |
| --- | --- | --- |
| Denon DNK-04-01, Info / OSD and Return / Back | One AV receiver profile | No question needed. This raw match leaves the frame length discrepancy open. |
| Panasonic PAN-B0-00, Play and Stop | Three DVD profiles with the same final name under Denon, Panasonic and Yamaha | No recognized key split these profiles. All three remained available for preview. |
| LG NEC-04, Info and Menu | Four TV profiles under Haier, LG and SkyVue | Two hypothetical Yes answers, Play then Subtitle, left LG_32LF650V. Skipping all ten questions kept the four matches. |

The LG answers exercise a branch of the guide. They do not identify the
source handset. Even a single remaining listing needs independent checking.
The [firmware rehearsal](../tests/standalone/check_ir_learning.mjs) checks
a second question, missing keys, undo and a stale answer without an emitter.

### Filter by listed buttons

In the extracted Windows folder, run `.\puck.exe --ir-picker .\ir\flipper.bin`. Try **Choose by brand > P > Panasonic > Disc player / VCR**. If a test is suggested, tap **See candidates**. Then tap **Filter by button > Menu > Add a button > Next**. You can stop at one key and inspect a profile. **Back** restores the previous page and dial position. **Clear filters** returns to all candidates for the answers you already gave.

![Three Panasonic disc profiles list both Menu and Next](screenshots/ir/picker-panasonic.png)

Counts refer to distinct decoded code sets. Two models sharing the same codes appear together in the preview. Each choice shows how many sets would remain. The menu offers a key only when it can shorten the current list and leave at least one result. A missing key can mean incomplete catalog data. Profiles with only raw Power timings remain in the unfiltered list.

| Flipper Devices group | Decoded sets | First key | Both keys | Raw-only profiles outside the filter |
| --- | ---: | --- | --- | ---: |
| Panasonic disc player / VCR | 12 | Menu -> 10 | Menu and Next -> 3 | 0 |
| Denon AV receiver / amp | 5 | Menu -> 2 | Menu and Info -> 1 | 5 |
| LG TV | 29 | Home -> 14 | Home and Info -> 5 | 0 |

Of 434 brand and device-type lists with at least two decoded sets, 404 had a key that could reduce the list. In 180 lists, at least one pair left fewer sets than either key alone. These counts measure the usefulness of a filter for browsing. Even one remaining set is an unverified candidate. Use the [learned button comparison](#match-two-learned-buttons) when a handset is available.

The [dial test](../rust/desktop/src/bin/puck_tests/infrared.rs) starts both searches on the same candidate page. It scrolls one row per detent, taps each decoded profile, stops reading as soon as it sees both keys or reaches the end and checks the exact row after Back. It scans the whole results list including the controls at the bottom. Raw-only profiles stay out of both comparisons. Every pair below gives **detents / taps**.

| Group and keys | Reach candidate page | Browse and check | Filter and check before | Filter and check now |
| --- | ---: | ---: | ---: | ---: |
| Panasonic Menu + Next | 17 / 5 | 258 / 24 | 63 / 10 | 20 / 10 |
| Denon Menu + Info | 16 / 5 | 91 / 10 | 12 / 6 | 0 / 6 |
| LG Home + Info | 10 / 5 | 480 / 58 | 90 / 14 | 22 / 14 |

Add the common approach once for a complete path from the picker home page. The first four rows now show the model, the warning and both selected keys before the other models and remaining keys. No scrolling inside the filtered previews was necessary. Each method found the same models and left volume unchanged. These simulated gestures measure travel only. A person still needs to check one-handed reach, wrong taps and time.

Reproduce the survey and the three dial paths after building the [pinned index](#choose-an-index) and the Release test executables.

```powershell
.\build\modules\ir_picker\Release\ir_picker_tests.exe --buttons .\build\ir\flipper.bin
.\build\Release\puck_tests.exe --ir-picker .\build\ir\flipper.bin
```

### Use saved presses or the Athom

Pass the optional second path to read a version 1 local command library. The picker ignores imported entries tagged with `origin` and repeats flagged by the receiver. Each time it reads the library, it keeps the first name saved for each pair of boot and capture numbers. The same capture number can appear again after a reboot. Recordings without these numbers remain separate even if their timings match. Use distinct names for newly learned presses. **Refresh presses** replaces the choices with the current recordings, newest first. It picks up a replacement under the same name and drops removed entries. The picker keeps your earlier answers and hides recordings already used for them, even if you rename a recording with a known boot and capture number. Use Back to undo an answer. If the library cannot be read, refresh again once it is available.

```powershell
.\build\Release\puck.exe --ir-picker .\build\ir\flipper.bin .\modules\closet_ir\commands.local.json
```

To listen during a session, set up the [closet client](../modules/closet_ir/README.md) and use its Python environment. In the extracted Windows folder use `.\ir\flipper.bin` as the index path.

```powershell
.\modules\closet_ir\.venv\Scripts\python.exe -B -m desktop.ir.ir_listen .\build\ir\flipper.bin
```

The launcher uses the existing ESPHome key prompt. Supply `--host` if needed. It reads the current history ID before opening the window. **Aim the handset away from equipment that might respond to Power or volume.** Choose **Start with Power**, press the key briefly at the receiver, tap **Refresh presses** and select the new ID. Repeat only if the picker requests another button. No text entry is needed. Noise can appear as another press. If in doubt use Back and try again.

The session file holds at most eight recent recordings. The listener skips close repeats flagged by the receiver (similar timings within 300 ms). Pause briefly before another deliberate press. The receiver's history is unchanged. A repeat that looks different can still appear as a separate recording. A restart or out-of-order IDs invalidate the whole page being read. The picker keeps selected evidence in memory for Back. Closing the window ends polling and removes the temporary file. A changed boot ID ends the listener. There is no replay, send, assignment or change to the normal command library. The physical Athom trial is still open.

## Browse without typing

Build and open the preview from the checkout after the normal Windows build. Python 3.11+ and the existing CMake build directory are sufficient. The first catalog build downloads the verified ZIP. Ordinary builds and starting the simulator never request it.

```powershell
cmake --build build --config Release --target ir_catalog
.\build\Release\puck.exe --ir-catalog .\build\ir\menu.json
```

In the Windows bundle use `.\puck.exe --ir-catalog .\ir\menu.json`. The preview starts at IR remotes. Tap **Back** to return to Settings. In this mode the last row under **Scenes > Settings** reopens the IR menu. Use the wheel, rim, arrow keys, sidebar arrows or a vertical drag. Back restores the previous list position. These pages emit no IR and do not edit your library.

### Link an IR button to Home

1. For an OpenInfrared key, open the catalog as above. Try **Panasonic disc > Find by function > Info and menus > TOP MENU... > TOP MENU/DIRECT NAV**. For your own recordings, open `.\build\Release\puck.exe --ir-catalog .\modules\closet_ir\commands.local.json` and select a learned press. That view skips catalog imports.
2. Review the key and any warnings. Scroll to **Link to Home**. The next screen shows which action each position would replace. Back cancels. The Scenes position stays reserved.
3. Tap **Save to right** or another available position. The app saves one button in `config.local.json`, backs up the previous simulator settings and returns Home. Tap the button to preview it. A save failure leaves the position picker open. Use `puck_config.exe restore` to preview undoing the last save.

The [JSON format](../modules/page_config/README.md#ir-buttons) keeps the exact catalog key even when another name has the same signal. Learned keys carry a private frame. Neither kind can transmit or mark a trial as successful. The Beamhound shortlist identifies possible families. Choose a specific key separately in the catalog or use your own recording.

After testing the buttons, [check the layout against a private pack](../modules/closet_ir/README.md#bind-home-positions-to-a-manual-pack) using `python -m modules.closet_ir.ir_pack` with the trial numbers and `--layout`. The preview lists the trial behind each position. Renaming a label leaves the match intact. Changing to an alias requires its own observation.

### Which route to use

- **You know the function.** Choose **Denon AVR > Find by function > Inputs and presets > INPUT... > INPUT B...**. All three results fit on the dial, including **INPUT BD** and **INPUT BLUETOOTH**. The line below each result identifies its remote family or flags a toggle alias. Longer lists split at the first differing letter. The filter covers all the families in that room shortcut. Look under **Other** or use the desktop importer for unusual spellings.
- **You know the remote.** Open a room shortcut and choose a family directly. For other devices scroll below Roku to **Browse by brand > AV Receiver > D > Denon**. A catalog name may identify a code family, remote control or device. Check the handset ID inside the battery cover. **Brand missing?** offers alternatives. A family with no convertible keys stays visible with its row disabled.
- **You just had it open.** Scroll down to **Recent buttons**. This appears after the first preview. The last four distinct profile and button pairs stay in memory until the simulator closes. Reopening a result moves it to the front when you return to the root.

Tap any button to see the original label, remote family, warnings, carrier, timing count, duration and matching labels. Scroll for the full catalog path. **Power on / off** contains labels for a single state. A matching toggle, contradictory label or unclear power command belongs in **Toggle or unclear**. Try **LG TV > Find by function > Toggle or unclear > power_on**. Both lists contain unverified candidates. A receiver mode, zone or even a TV key can be present in another device's profile.

### Comparing the routes

Each run started at the top of **IR remotes**. The wheel column counts single-row movements. Times are the median of five automated runs using the Windows simulator with a repaint after each input, excluding launch and Back. They measure input processing on this PC. Human search time and wrong taps need a separate playtest.

| Task | Entry point | Taps | Wheel steps | Median |
| --- | --- | ---: | ---: | ---: |
| Denon INPUT BD | Find by function | 6 | 0 | 60 ms |
| Denon INPUT BD | DNK-04-01 | 4 | 15 | 187 ms |
| Denon INPUT BD | Browse by brand | 7 | 16 | 224 ms |
| Panasonic TOP MENU/DIRECT NAV | Find by function | 5 | 5 | 96 ms |
| Panasonic TOP MENU/DIRECT NAV | PAN-B0-00 | 4 | 13 | 159 ms |
| LG power_on | Find by function | 4 | 5 | 87 ms |
| LG power_on | NEC-04 | 4 | 0 | 38 ms |
| Missing receiver brand under D | Browse by brand | 4 | 1 | 48 ms |

Keep the four room shortcuts at the top. The filter saves scrolling on crowded remotes. A known family can be quicker for a short list like LG power.

### Offline files

The generator writes two local files beside the license. `menu.json` contains the room shortcuts, function results, simulated matches and the brand index (about 1.9 MB). `brands.jsonl` holds one line per device type and brand (about 54 MB). The desktop reads only the chosen brand by byte offset and releases that page on Back. Keep these files together and regenerate them as a pair. The room filter still works if the directory file is unavailable. The index lists 5,368 profiles in 24 categories. Of these, 4,733 have convertible keys, with 150,633 converted labels in total. No Pronto strings or signed timing arrays are included. Only the four visible rows, heading and scroll position reach the shared view.

For an offline rebuild, set `-DPUCK_IR_ARCHIVE:FILEPATH=C:/path/to/the/pinned.zip` when configuring the existing CMake build. The same digest is required. The [module guide](../modules/closet_ir/README.md#look-up-a-button-in-openinfrared) covers desktop search and importing one selected button.

## Match two learned buttons

To rehearse without the hardware, scroll past **Browse by brand** to **Match examples**. The examples use signals from the pinned database with small synthetic timing offsets. No recording from the room is included.

| Example | What to check |
| --- | --- |
| Denon keys | Info and Back identify one candidate. Open DNK-04-01 to see both errors and browse its other keys. The 44-bit warning still applies. |
| Shared LG keys | Two families explain Info and Menu equally well. The NEC-04 Info frame has two names. Keep both families on the shortlist. |
| Mixed families | Each button has a match in a different Denon profile. The dial shows No match. Open Press details to compare the two pairs. |

For a real comparison, [save four separate presses](../modules/closet_ir/README.md#identify-a-remote-from-two-buttons) in A1 A2 B1 B2 order. After caching the ZIP, run the following from the checkout root. The same Python command works from the extracted Windows folder, where the simulator is `.\puck.exe`.

```powershell
python -B -m desktop.ir.ir_match_menu denon.info_1 denon.info_2 denon.back_1 denon.back_2 --contains denon
.\build\Release\puck.exe --ir-catalog .\build\ir\matches.local.json
```

The tool reads the local library and creates a separate result menu. Rebuilding a preview can replace an earlier preview of the same kind. Choose a different path if the destination contains a command library, settings, another menu or an unrelated catalog notice. Use `--library PATH` or `--archive PATH` to point it at other local files. Omit `--contains` to search all profiles. The tool accepts the matcher's repeat and tolerance options. It does not change the normal room menu. The result contains summaries and catalog labels. The value shown in **us** is the largest timing error in microseconds. The value in **Hz** on a key preview comes from the catalog. The receiver cannot measure the carrier.

In **Press details**, check how many capture IDs were available. The matcher refuses reuse of a known boot and capture number or a frame the receiver flagged as a possible repeat. If fewer than four IDs are known, check the original presses. [Compare named keys and later frames](../modules/closet_ir/README.md#compare-with-specific-catalog-keys) to inspect a repeat gap or a length mismatch without changing the shortlist.

A result is a lead for a physical test. Try a third, different button to narrow a tie by rerunning the comparison with one key replaced. Keep learned signals locally if the catalog cannot explain them.

## Review IR trials on the dial

Choose **Trial examples** under IR remotes. Open **3. Back** to see an example where pressing Back opened Setup instead of closing a menu. The examples are fictional and never read your journal.

For a real test, [prepare one saved button](../modules/closet_ir/README.md#test-one-saved-button-and-keep-the-result). The separate client previews the exact command and requires an explicit `--transmit` to request a single frame. Record what happened on the appliance. An attempted test with no result stays visible as **Needs observation**.

Build a private snapshot from the checkout root. The command reads the local journal without opening a connection or loading the catalog.

```powershell
python -B -m desktop.ir.ir_trial_menu
.\build\Release\puck.exe --ir-catalog .\build\ir\trials.local.json
```

In the extracted Windows folder run the same Python command, then use `.\puck.exe` with the same arguments. To read a different journal, pass `--journal PATH` to the generator. Choose a different output folder with `--directory PATH`.

Trials appear newest first. Open a button to compare the observation with the expected effect and how to check it. Tap a long note to read all of it. **Button details** shows the target, remote mode, saved name, catalog warnings and aliases when available, plus the carrier, timing count and a shortened fingerprint. Run the generator again and reopen the preview after changes. It contains local device names and notes, so keep it private. The trial view cannot send, record or assign buttons.

### Take selected buttons to the P4

After reviewing physical observations, [preview a private pack](../modules/closet_ir/README.md#build-a-private-manual-button-pack) by trial number. The generated header contains only the selected named frames and their source details. Keep the file private because it includes the raw timings. A pack is a build input. It does not authorize a fallback or update deployed firmware.

## Review catalog updates

Open **IR remotes > Update examples** in the full catalog. Try **demo.power**. The signal stayed the same, but the updated profile also calls it **POWER TOGGLE**. That is a reason to recheck the effect before using it as a discrete power command. **demo.menu** has changed timings. **demo.info** lost its exact key and its old signal now appears under **DISPLAY**. **demo.input** is unchanged. These fictional revisions are built without reading your library.

![Four simulated results on the dial](screenshots/ir/ir-updates.png)

![The unchanged Power signal has a new toggle alias](screenshots/ir/ir-update-alias.png)

For your own saved imports, use the [standalone comparison](../modules/closet_ir/README.md#review-saved-imports) or generate a private dial menu. Run these commands from the checkout root with Python 3.11+ and the pinned ZIP cached locally.

```powershell
python -B -m desktop.ir.ir_review_menu
.\build\Release\puck.exe --ir-catalog .\build\ir\review.local.json
```

In the extracted Windows folder, use `.\puck.exe` for the second command. The generator accepts `--library PATH`, `--archive PATH` and `--directory PATH`. It defaults to `modules\closet_ir\commands.local.json`, checks the archive digest and works offline. After the project changes its pin, use `python -B -m modules.closet_ir.catalog_cli fetch` once if you need to cache the new ZIP.

Changes come first. Open a button to inspect the profile, label, warnings and both revision IDs. Tap long values to read them in full. Matches for an old signal stay within its original profile. A shared signal alone cannot identify the physical effect. The review never replaces a button, transfers a trial result or sends a command. Keep the generated file private because it contains your local names. Regenerate it after importing buttons or updating the catalog.

## How to find the right device next

**If you have the handset**, compare the matcher's results with two buttons from the actual remote. Measure the effect of repeat gaps and capture variation before adding any on-device learning prompts.

**If you have a model number**, compare the existing brand directory with the markings on the handset. Use the [button filter](#filter-by-listed-buttons) to narrow similar profiles. Compare wheel travel and wrong taps with the full model list during the one-handed trial.

**If the remote is missing**, shortlist profiles by model or function. Use the separate trial client with a reversible overlay first. Keep negative results so you can pick up where you left off. Never run an unattended sequence of power or volume codes. A reply from the Athom confirms submission only.

**After a match**, qualify each button separately. Store the profile, exact label, waveform identity, physical target, remote mode, path and evidence. Keep the generated catalog separate from learned signals and the user's assignments. [Review changes](#review-catalog-updates) before replacing a saved candidate. Retain a last working local set for offline use.

## Research order

| Question | Experiment and stopping point |
| --- | --- |
| Can the closet receiver distinguish families? | Compare repeated signed captures, remove the trailing gap and separate repeats. Measure timing variation on the actual node before setting a tolerance. Keep the carrier as a separate hypothesis. Test similar remotes and noise as negative examples. |
| Are Denon and Panasonic candidates usable? | Compare an INFO frame to Denon-K and a disc menu key to Panasonic. Record the player's model, remote ID and operating mode. Compare individual commands even after a family match. Stop at the first unresolved protocol disagreement. |
| Can we narrow a large list without typing? | Time a search from a room role with the handset, with only a model number and with neither. Count wrong taps, wheel steps and ambiguous results. Compare a second learned key with another level of browsing. |
| What belongs on the board? | The emulated P4 kept three synthetic button records and all 233 timing values in flash. Measure with the actual selection and network stack. Compare with a streamed index on SD only if discovery must work on the board. Normal controls must still work when the catalog, PC or internet is absent. |
| Which fallback is reliable? | Measure optical reach with doors shut, observe the physical target independently and check CEC side effects. Keep direct IP first and the existing two-plug shutdown interlock. An AP outage can isolate both the puck and the Athom. |

See the [completed import and browser](done.md#closet-ir) and the [remaining field verification and board work](backlog.md#closet-ir).
