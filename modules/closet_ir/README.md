# Media closet IR controller

The Athom / IoTorero AR01V3 in the closet already runs this ESPHome extension. **No flash is needed** to learn a button or use this client. The offline gallery and setup previews never transmit. In the live Webmin room, a configured full remote can submit a named IR key through [Home Assistant](home_assistant/README.md). The client below talks directly to the controller over the encrypted ESPHome native API on TCP 6053. Home Assistant can stay connected independently. The ESPHome outlets remain in Home Assistant.

Run the Python commands from the repository root. The [device CLI](cli.py) still uses `modules/closet_ir/commands.local.json` by default. To use another library, put `--library PATH` before the device subcommand. Both `send` and `replay` preview by default. Only `--transmit` requests physical output. The ESPHome `ir_replay` service itself remains immediate.

## Reuse in another remote

Place the `closet_ir` package on the application's import path. In this repository, use `from modules.closet_ir ...` from the root. The examples below assume the application is beside `closet_ir`.

### Portable Rust records

Use [ir-records](../../rust/libs/ir-records/README.md) for the data shared
by a receiver, a future matcher and private button storage. It borrows a
bounded buffer. The [example](../../rust/libs/ir-records/examples/capture.rs)
needs no emitter, catalog or desktop service. No raw household capture
belongs in the repository.

| Existing component | What carries over |
| --- | --- |
| [Receiver ring](esphome/iotorero_history/history.h) and [command library](ir_library.py) | The ring has 7,168 timing words in total. Check the advertised length before dropping idle. Scope boot and capture numbers to one receiver. Preserve a missing repeat flag as unknown. |
| [Waveform validator](waveform.py) and [Home shortcuts](../../rust/app/config/src/buttons.rs) | Validate signed microseconds, the one-second limit and the 20 to 60 kHz carrier range. An operator-supplied frequency for a demodulated recording is an assumption. |
| [Matcher](ir_match.py) and [guided picker](../../rust/desktop/src/infrared/guided.rs) | Split only at a caller-selected gap. A later burst shares the press ID. The picker converts validated signed timings to magnitudes at its boundary and filters duplicate IDs and flagged repeats. Anonymous recordings cannot establish four distinct IDs. |
| [Trial journal](ir_trial.py) and [manual pack](ir_pack.rs.in) | The journal binds a snapshot of a named frame and its origin to a trial. The pack selects observed trials. Keep names, aliases, license notes, effect reports, selection and approval outside the raw record. |
| [Catalog](ir_catalog.py) | A catalog button keeps its declared frequency, exact revision, profile, key and timing slice. Keep tied keys as separate candidates. Matching a learned signal never supplies trial evidence. |

For an offline reference check, use the pinned OpenInfrared archive with
the existing [catalog reader](catalog_cli.py). The Denon DNK-04-01 entries
have 91 timings, including the leader and final mark. Panasonic PAN-B0-00
has 99. Preserve both lengths. For each decoded key compare the signed
slice, duration and boundaries with `checked_signal` and `segments` for
the original, a copy with -65000 us idle, and two copies separated by
-40000 us with the same idle and a 40000 us split threshold. Compare
the groups of identical timings and carrier without merging the labels.
The crate's [tests](../../rust/libs/ir-records/tests/records.rs) use
fictional timings only. These checks do not identify a household handset
or confirm a physical effect.

### Learned buttons

The [waveform checks](waveform.py) and [command file](ir_library.py) need only the standard library. A preview strips the trailing idle gap just as the transmitter does. Install the pinned [ESPHome dependency](requirements.txt) only for hardware access. The [node](ir.py) takes an explicit expected name and key. The CLI supplies the household default and handles its own key prompt.

```python
from closet_ir import ir_library, waveform
from closet_ir.ir import Node


def preview_saved(path, name):
    signal = ir_library.lookup(name, path)
    return waveform.preview(signal)


async def learn(path, name, expected_name, key, boot, capture_id, carrier_hz):
    async with Node(expected_name, key) as node:
        frame = await node.frame(capture_id)
    return ir_library.save(name, boot, capture_id, frame, carrier_hz, path)
```

Pass a `pathlib.Path` for the command file. Take `boot` and `capture_id` from the same history response. The caller supplies the carrier and can override the address with `host=` while retaining the identity check. For one approved send, call `node.transmit(signal)` on a connected node. Supply the exact checked frame you previewed. There is no automatic retry.

### Offline search

The [catalog](ir_catalog.py) reads an open ZIP and the revision that was verified with it. The [matcher](ir_match.py) needs two separate recordings of each of two buttons. It uses signed timings and reports candidate families. Neither operation imports the transmitter, picker or project pins.

```python
from closet_ir.ir_catalog import Catalog
from closet_ir.ir_match import search


def candidates(verified_zip, revision, a1, a2, b1, b2):
    catalog = Catalog(verified_zip, revision)
    return search(catalog, [a1, a2, b1, b2])
```

The caller verifies the archive and keeps its `zipfile.ZipFile` open during the search. Each recording is a signal with `carrier_hz` and `timings_us`. In this project, [catalog_cli.pinned](catalog_cli.py) opens the exact bytes checked by [third_party](../../third_party/python/openinfrared.py). A layout with several catalog buttons shares one verified copy. A layout containing just learned buttons opens no ZIP.

## Look up a button in OpenInfrared

The optional importer uses Python 3.11+ and the standard library. The [download helper](../../third_party/python/openinfrared.py) reads the archive pin from [versions.json](../../third_party/versions.json). The first command alone can access the internet. It caches the [pinned OpenInfrared archive](https://github.com/openinfrared/database/tree/31929ce275a9addc79d13ef3ca559974ff89e4ec) under the system temporary directory in `media-puck-ir`. For a persistent or air-gapped cache, pass `--archive C:\path\to\the.zip` before each subcommand. A missing cache stops local searches. A digest mismatch stops the import.

```powershell
python -B -m modules.closet_ir.catalog_cli fetch
python -B -m modules.closet_ir.catalog_cli find denon dnk
python -B -m modules.closet_ir.catalog_cli keys "AV Receiver/Denon/DNK-04-01" dynamic
python -B -m modules.closet_ir.catalog_cli preview "DVD/Panasonic/PAN-B0-00" "TOP MENU/DIRECT NAV"
python -B -m modules.closet_ir.catalog_cli preview "TV/LG/NEC-04" "power_on"
```

`find` matches words in profile paths. Use the exact path and key spelling from `find` and `keys` for a preview. Check the status, alias list, duration and carrier. For example LG's lowercase `power_on` shares a waveform with a toggle. The Denon DNK family needs a frame length check against a physical capture. A label alone cannot confirm an effect.

Only **save** adds a name to `commands.local.json`. It refuses existing names. An optional `--library PATH` after the new name selects a separate file. To import a single unverified candidate into the usual local library and then preview it offline, use these commands.

```powershell
python -B -m modules.closet_ir.catalog_cli save "DVD/Panasonic/PAN-B0-00" "TOP MENU/DIRECT NAV" panasonic.menu_candidate
python -B -m modules.closet_ir.cli send panasonic.menu_candidate
```

The importer has no transmission command. Named previews retain the source revision, [GPLv2 notice](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/LICENSE.txt), exact spelling and warnings. The native API receives only the checked signal when the separate client is explicitly asked to transmit. A database entry has no scene binding.

`pronto.py` accepts one [modulated Pronto Hex sequence](https://www.hifi-remote.com/wiki/index.php/Pronto_IR_Formats). It checks pair counts, converts carrier cycles using [0.241246 microseconds per divider tick](https://www.harctoolbox.org/wholesite.html), rounds each duration, alternates marks and spaces, and removes the terminal idle gap. Malformed frames, other formats and separate repeat sections are rejected. Existing carrier and length limits still apply. The current archive has no separate repeat sections.

## Make or check a dial button

The first two print one [Home button object](../page_config/README.md#ir-buttons). Put that object in `pages.home.left` or another ring position. The third checks the IR sources in the example. This helper never downloads a catalog, opens ESPHome or edits a file.

```powershell
python -B -m modules.closet_ir.ir_button catalog "DVD/Panasonic/PAN-B0-00" "TOP MENU/DIRECT NAV" Menu
python -B -m modules.closet_ir.ir_button saved panasonic.menu_candidate Menu
python -B -m modules.closet_ir.ir_button check .\ir-buttons.example.json
```

`saved` reads `commands.local.json` or a supplied `--library FILE`. For a catalog import it checks the original revision, exact key, carrier and timings against the pinned ZIP. It refuses a changed import or an unknown origin. A learned or custom entry carries its checked signal directly and needs no archive. Its output includes the **private waveform**.

`check` resolves the Home IR objects and prints summaries, warnings and same-profile aliases without raw timings. Supply `--archive PATH` before the subcommand for another local cache location. Verify the entire layout separately with `puck_config.exe check FILE`. Neither check proves hardware compatibility or qualifies a command for the board pack.

## Review saved imports

Use `python -B -m modules.closet_ir.ir_review` to compare the OpenInfrared buttons in `commands.local.json` with the pinned archive in the cache. After an update to the project's pin, fetch that revision once with `python -B -m modules.closet_ir.catalog_cli fetch`. You can also choose both local files explicitly.

```powershell
python -B -m modules.closet_ir.ir_review --archive C:\path\to\the.zip --library C:\path\to\commands.local.json
```

The script works offline with Python 3.11+ and checks the archive digest. It uses the profile, case-sensitive button label, carrier and signed timings from each saved import. It ignores a final idle interval. It counts learned buttons and other sources as skipped and omits their names.

Changed entries come first in the JSON report. Check `changes`, `added_aliases` and `removed_aliases` together. For example, a power key can gain a toggle alias while keeping the same signal. If a key disappears or changes, `old_signal_labels` lists any exact matches still in that profile. A missing profile stays unresolved.

**Unchanged** means the signal, aliases and warning still match. The revision can differ, and the button may still need a hardware test. Keep the report private because it includes your local button names. The review leaves the library and trial journal alone. To try a replacement, save it under a separate name and [test the new candidate](#test-one-saved-button-and-keep-the-result).

## Identify a remote from two buttons

[The matcher](ir_match.py) uses Python 3.11+ and the standard library. It reads a pinned archive and a saved button library. It never fetches, connects to the blaster, sends a command or edits the library. Run `python -B -m modules.closet_ir.catalog_cli fetch` once if you do not have the cached ZIP.

1. Use the learning steps below to save **two separate short presses of Info**, then **two of Back** in the same remote mode. Pick different keys if those are unavailable. Use a separate capture ID and local name for each press. Pause between presses. The receiver flags similar frames within 300 ms. New saves keep the receiver boot number, capture ID and available repeat flag in the private library. Only the checked waveform and carrier reach the transmitter.
2. Run the following from the repository root, substituting the four names in A1 A2 B1 B2 order. The matcher rejects duplicate names, reused captures under different names, flagged repeats and imported database entries. A capture number can recur after a reboot. `capture_ids_checked` counts entries with a known boot and capture number. If fewer than four have IDs, check the original presses or record them again. The report and dial omit those identifiers.

```powershell
python -B -m modules.closet_ir.ir_match denon.info_1 denon.info_2 denon.back_1 denon.back_2 --contains denon
```

3. Check `frame_lengths` and `longest_space_us` before interpreting matches. A final idle gap is removed. The default uses the whole remaining recording. If the timings show a clear gap between repeats, supply that measured minimum with `--gap-us N`. The report lists the length of every segment, and the search then compares only the first one. A gap inside the data can cut away real bits, so inspect any split. A length disagreement is a reason to check the recording.
4. Check `spread_us`, the largest difference in any corresponding mark or space between the two presses. Each button starts with its own spread as the tolerance. Identical recordings require an exact match by default. `--tolerance-us N` sets an explicit limit for both buttons and also checks that each pair agrees within it. A large spread can hide differences between keys. Recapture a noisy pair before relaxing the limit.
5. Review the candidate labels and aliases for both buttons. A family must explain both presses of each button. The score is the worst timing error across both buttons, in microseconds. Lower is closer. All equal best frames are listed, including aliases. The report preserves tied families. A single matching button cannot identify a family. The saved carrier is a guess and does not affect ranking.

Omit `--contains` to search the full archive. Use `--archive PATH` and `--library PATH` to work from private copies. The report omits local capture names and waveforms. It never qualifies a command for automated use. Validate a candidate separately against the appliance.

### Compare with specific catalog keys

Use [ir_compare](../../tools/ir_compare.py) from the full checkout for IR-07 and IR-08. It reads the same four saved presses and cached archive as the matcher above. It can explain a length disagreement even when the shortlist is empty.

```powershell
python -B -m tools.ir_compare denon.info_1 denon.info_2 denon.back_1 denon.back_2 --contains denon --reference "AV Receiver/Denon/DNK-04-01" "INFO / OSD" "RETURN / BACK" --reference "Other/denon/Denon_RC-1075" Display RETURN
python -B -m tools.ir_compare disc.menu_1 disc.menu_2 disc.back_1 disc.back_2 --contains panasonic --reference DVD/Panasonic/PAN-B0-00 "TOP MENU/DIRECT NAV" RETURN
```

- `search` is the ordinary two-key result, including ties. `--contains` restricts only that search. Each `--reference` names a profile and its exact A and B labels. The first example intentionally requests `RETURN` on RC-1075 to show a missing key.
- `presses` shows the first mark and space in microseconds and the assumed carrier. A receiver capture cannot verify carrier frequency. The final idle gap is ignored. Set `--gap-us` only for a measured repeat separator. Inspect `gaps_us` alongside the per-segment lengths in `search.buttons`. Each `later_frames` entry compares that segment with the first frame of the same press using the button's tolerance. An unequal length is never scored. A different full frame might be a second button. Repeat the capture before relying on the first-frame match.
- `interior_pairs` counts pairs between the initial mark/space pair and final mark. This is a structural check only. `length_delta` counts extra or missing timings per press relative to that reference. A 99-timing capture against a 91-timing entry gives +8 and a null timing error. The tool never fits a common prefix or repairs a captured signal.

Keep the comparison with your private remote model, mode and trial notes. [Catalog comparisons](../../docs/ir-catalog.md#compare-handset-keys) list useful starting points. No command is assigned or sent.

## Learn one button

Start with a short press of **Info** on the Denon or Panasonic remote, aimed at the AR01V3 in the closet. Verify the blaster can see the equipment's front IR windows with the doors closed. The first test should be reversible and have an obvious on-screen result.

Use Python 3.11 or later from the repository root. Skip the first two lines if the local virtual environment already exists.

```powershell
python -m venv modules\closet_ir\.venv
.\modules\closet_ir\.venv\Scripts\python.exe -m pip install -r modules\closet_ir\requirements.txt
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli history
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli latest
```

The client prompts for the node's ESPHome **API encryption key** or takes `ESPHOME_IR_KEY` from the process environment. Use the existing key. Never paste it into chat, the code or a command line. The default node is `iotorero-ir-rf`. Use `--expected-name studio-ir` for a different ESPHome node. This also changes the default host to `studio-ir.local`. Put `--host <reserved-IP>` before the action to connect by address. The client still checks the configured node name. Use the ESPHome `name` field, which may differ from the friendly name.

Check the newest entry's age, waveform and ID. Aim the same key twice and compare the captures. The receiver can see noise and the blaster's own output. Use the `boot` value and `id` from the same history response. Replace the example numbers below.

```powershell
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli get 32
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli save denon.info 81 32 --carrier-hz 38000
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli list
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli send denon.info
```

`save` downloads the complete frame and rejects a changed boot ID, incomplete pages or an existing name. `commands.local.json` lives beside the script, is ignored by Git and survives node reboots. Back it up privately. Each entry stores a carrier in Hz and signed durations in microseconds. A positive number is a mark, a negative number is a space. The final idle gap is removed. One frame may include repeats. The client accepts short remote presses up to one second, 7,168 durations, 100 ms per duration and a 20-60 kHz carrier. The receiver cannot determine the carrier. 38 kHz is a starting guess.

**The preceding send is an offline preview.** The following command physically transmits the saved frame once. It discovers exactly one IR transmitter by capability, excludes RF entities and never automatically retries.

```powershell
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli send denon.info --transmit
```

A submitted transmission does not establish that the target received it. Verify the INFO overlay or another independent observation. The CLI does not feed the live scene engine.

A successful save replaces the library after the complete new file has been written and flushed. An interrupted save leaves the prior library in place. Use one writer at a time. The CLI does not merge concurrent edits.

## Test one saved button and keep the result

Use the [trial journal](ir_trial.py) for a trial you want to review later. It works with a learned button or one imported from the catalog. Use a reversible overlay you can see. The following example assumes you saved `denon.info` and the handset is in Main mode. Substitute the actual button, appliance and remote mode.

```powershell
python -B -m modules.closet_ir.ir_trial prepare denon.info --target "Receiver" --mode "Main" --expect "Info overlay opens" --check "Watch the TV"
python -B -m modules.closet_ir.ir_trial list
```

Copy the trial number returned by `prepare`. The examples below use 1. Inspect the plan, including any source warnings and aliases, with `python -B -m modules.closet_ir.ir_trial test 1`. This is an offline preview. Withdraw an unused plan with `python -B -m modules.closet_ir.ir_trial cancel 1`. A changed waveform, carrier or catalog entry needs a new trial.

**Physical output is separate.** With the equipment visible, the following command asks the existing ESPHome client to send one saved frame. Use it only for the trial you reviewed. Do not also run the plain send or replay commands for the same test.

```powershell
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.ir_trial test 1 --transmit
```

The journal marks the trial attempted before connecting. Even if the connection fails, the same trial cannot send again. A saved frame may itself contain repeats. Neither a successful submission nor the blaster hearing itself confirms an effect. Check the target independently. If the result is uncertain, record `unsure`. There are no automatic retries.

Record the actual observation once. For example, if the wrong menu appeared, run

```powershell
python -B -m modules.closet_ir.ir_trial record 1 wrong-effect "Setup appeared instead of Info"
```

The choices are `worked`, `wrong-effect`, `no-response` and `unsure`. Each applies to that trial alone. A result never assigns a scene action or enables automatic fallback.

The private `trials.local.sqlite3` journal lives beside the client. It stores the plan, expected node, timestamps in UTC, signal fingerprint, any catalog origin and the observation. Signal timings stay in `commands.local.json`. Keep both files private and leave credentials out of notes. Use `--journal PATH` and `--library PATH` before the action for alternate locations. Use `--expected-name NAME` during preparation to pin a different node and `--host HOST` after `test 1` to override its address. The one-attempt limit applies to one ID in one journal. Other journals, restored backups and direct sends are independent.

## Compare two discrete receiver trials

Use this offline review for **one known discrete Denon command**. Keep
Info, menus, toggles, relative volume, play and pause as manual observations.
The tool cannot determine a command's meaning from its waveform.

Use separate trial IDs with the same button, appliance, remote mode and
blaster. Independently check the front panel before and after each trial
with the closet doors closed. Check once from a different state and once
from the intended state. For power changes verify both protected outlets
off and observe the configured delay and final recheck before either test.
The flags below record what you saw. They cannot check those conditions
for you. If a result is unclear, record `unsure` without the extra flags.

For example, **after** two tests of discrete On, record and compare actual
results using their trial numbers. These three commands do not transmit.

~~~powershell
python -B -m modules.closet_ir.ir_trial record 7 worked "Panel changed to On" --avr on --before standby --after on --doors-closed --outlets-off
python -B -m modules.closet_ir.ir_trial record 8 worked "Panel stayed on" --avr on --before on --after on --doors-closed --outlets-off
python -B -m modules.closet_ir.ir_trial assess 7 8
~~~

For standby use `--avr standby` and check the reverse starting states.
For a fixed input, use `--avr input --input BD --before MPLAY --after BD
--doors-closed` with the actual IDs. The other observation starts at BD.
Use `assess 7` to inspect a single trial. The result includes the before
and after readings and one of these findings.

| Finding | Meaning |
| --- | --- |
| observed-pair | Both starting states reached the intended result in this setup. Review the observations before treating the command as repeat-safe. |
| manual-only | A successful observation lacks the second starting state or discrete comparison. |
| unverified | An outcome, signal, setup or target is missing or inconsistent. Check the journal. |

A later failed or unresolved attempt with the same signal on the same
setup invalidates earlier evidence, even under another button name.
A plan or cancellation alone has no such effect. The report never grants
automatic use, updates a binding or exports a learned frame.

## Build a private manual button pack

Use the [pack exporter](ir_pack.py) to carry a few observed buttons in a Rust project. The exporter uses Python 3.11+ and the standard library. For a named pack it needs the saved command library and journal. To include the [Home positions](#bind-home-positions-to-a-manual-pack), also supply your layout and a cached archive for any catalog keys. The resulting module contains the selected signals and has no runtime dependency on Python, a catalog, a network or a PC.

From the repository root, review the journal and choose the **trial numbers** for the buttons you want. For example, if trials 2 and 5 worked on the intended appliances, run

```powershell
python -B -m modules.closet_ir.ir_trial list
python -B -m modules.closet_ir.ir_pack 2 5
python -B -m modules.closet_ir.ir_pack 2 5 --write modules\closet_ir\buttons.local.rs
```

The preview shows the target, remote mode, command, source warnings and timing bytes in selection order. It omits the raw timings. Use `--library PATH` and `--journal PATH` to select other input files. **Keep the module and firmware private.** The module includes waveforms and local button names. It omits the node name, device descriptions, observations and credentials.

- Each selected trial needs a `worked` observation and an unchanged normalized signal, carrier and saved origin. Choose one trial per local button name. A later failed or unresolved attempt with the same name or frame on that target, mode and node blocks the previous result, including attempts under an alias. The journal records the order in which attempts start. An untried plan or cancellation has no effect.
- Older journals gain the ordering field on the next attempt. Previewing or packing leaves them unchanged. If an old success and failure share a timestamp and their order is unknown, use a fresh successful trial.
- Repeating `--write` or [`--home-assistant`](home_assistant/README.md) replaces the entire selection. Omit a number to remove a button. The exporter stages the new file beside the destination and replaces it only after the complete selection passes and the data is flushed. A rejected command or failed replacement leaves the previous file in place. Rebuild after changing the selection. Check [saved imports](#review-saved-imports) separately before adopting a new catalog revision.
- These are **manual buttons**. A successful trial says what happened once. The exporter has no transmitter, scene assignment, automatic retry or power authorization. Check warnings even for a working button. A toggle can work from just one starting state.

Put `buttons.local.rs` next to the consuming Rust source. The lookup uses the exact local name and returns a reference to immutable data. A missing name returns `None`.

```rust
#[path = "buttons.local.rs"]
mod ir_pack;

fn info() -> Option<(u32, &'static [i32])> {
    let button = ir_pack::find("denon.info")?;
    Some((button.carrier_hz, button.timings_us))
}
```

The table retains the local trial ID and the catalog source, revision, profile, key, license, warning and aliases when available. A local capture uses its signal fingerprint as the revision. Signed 32-bit microseconds preserve gaps longer than 65,535 microseconds. The normal build and tests never include your private pack.

### Bind Home positions to a manual pack

After [linking buttons on the dial](../../docs/ir-catalog.md#link-an-ir-button-to-home), use the private layout. A shareable export removes learned signals. From the repository root, replace the example trial numbers with your own and adjust the layout path if you launched the dial elsewhere.

```powershell
$layout = '.\config.local.json'
.\build\Release\puck_config.exe check $layout
python -B -m modules.closet_ir.ir_pack 2 5 --layout $layout
python -B -m modules.closet_ir.ir_pack 2 5 --layout $layout --write modules\closet_ir\buttons.local.rs
```

`puck_config.exe` checks the whole configuration. The pack preview checks only Home IR positions. Review `home` in its output for each position's label, local command and trial number. Only `--write` replaces the module.

- Every Home IR button must match exactly one selected trial. The display label can change. Several positions may point to one button. If two selected names qualify, choose one trial and run the preview again.
- Each catalog reference must resolve in the pinned ZIP. Use `--archive PATH` for another local cache. The database, revision, profile, case-sensitive key, carrier and signed timings must all match. Two keys that send identical signals remain distinct.
- An embedded frame needs a learned or custom trial with the same carrier and timings. The usual trailing idle gap is ignored. A layout containing only captures needs no catalog.
- A mismatch stops the build before replacing the module. The layout and editor keep untested choices. To make a named pack without any Home positions, omit `--layout`.

Use `home(slot)` for the four positions clockwise from the top. Ordinary actions and out-of-range indices return `None`. Apply the selected labels to the regular [dial face](../../src/README.md) after loading the page actions.

```rust
for slot in 0..ir_pack::HOME.len() {
    if let Some(entry) = ir_pack::home(slot) {
        face.set_ir(slot, entry.label);
    }
}
```

On a manual tap, the binding's `button` refers to the same `ManualButton` as a lookup by name. The regular firmware never loads the private module automatically. See the [fixture and tap checks](../../rust/probes/src/ir.rs) for a complete example.

### Check the pack without an IR node

From the checkout root, compare an existing export against the [current manual trials](../../tools/ir_verify.py). Use the original trial numbers. The check reads the journal and library again, so a later failure or changed waveform can invalidate a previously exported file.

For a pictured handset, [preview the button assignments](../image_remote/README.md#check-ir-candidates-and-prepare-assignments) before checking the export. Replace `X:/` below with the mounted volume or a private export of the puck files.

```powershell
python -B -m tools.ir_verify 2 5 --module modules/closet_ir/buttons.local.rs
python -B -m tools.ir_verify 2 5 --home-assistant modules/closet_ir/closet.local.json
python -B -m tools.ir_verify 2 5 --home-assistant modules/closet_ir/closet.local.json --room X:/room.jsonc --profiles X:/remotes --emitter infrared.closet
```

For a module use the original order and the same `--layout` and `--archive` options, if any. The verifier rebuilds the expected module in memory, including source, revision, warnings, aliases and Home positions. The entire file must match. For the [Home Assistant export](home_assistant/README.md) it checks every device, command, carrier and timing against the selected trials from one node. JSON order and spacing can differ. The file contains no trial or physical emitter identity.

The last command also uses `puck_remote_check` to check the handset revisions, artwork and button IDs for one `infrared.*` emitter. It compares the exact device and command names for IR-enabled handsets and any [Roku navigation keys](../../docs/player-navigation.md#roku-navigation-over-ir) mapped to this emitter. It skips IP-only selections and other destinations. A match establishes file consistency only. The live path still checks button availability and equipment guards. Check the actual emitter, permission and effect separately. All three commands leave the files alone and print no waveforms. Keep the output private.

From the checkout root, compile the three synthetic signals and run the lookup, selection and replacement tests.

```powershell
cargo +1.99.1 run --manifest-path rust/Cargo.toml --locked -p puck-probes --features ir-pack --bin ir_pack_tests
python -B -m unittest discover -s modules/closet_ir/tests -p test_pack.py
python -B -m unittest discover -s tests/tools -p test_ir_verify.py
```

In an ESP-IDF shell, start in `modules/closet_ir/tests/esp_idf` and run

```sh
idf.py set-target esp32p4
idf.py build
idf.py merge-bin -o ir-pack-merged.bin
```

Load the merged image in [ESP-EMU](https://espressif.github.io/esp-emulator/) with ESP32-P4 selected. Expect **IR pack checks passed**. The [P4 probe](../../rust/probes/src/ir.rs) checks placement of the button entries, labels and timing arrays in flash. Run the full project tests to include Home tap checks with LVGL. Flash placement and lookup do not exercise a transmitter.

## Preview or replay a capture from RAM

Use the boot number and capture ID from the same history response. These examples use a second node called `studio-ir`. Omit the name option for the closet installation.

```powershell
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli --expected-name studio-ir history
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli --expected-name studio-ir replay 81 32
```

Unlike the offline named preview, RAM preview reads the node over the LAN. It checks all timing pages, the boot number, ID and carrier, then reports the timing count after removing the idle gap. It sends no IR. Only after checking the preview, use the following command for a **physical replay**.

```powershell
.\modules\closet_ir\.venv\Scripts\python.exe -B -m modules.closet_ir.cli --expected-name studio-ir replay 81 32 --transmit
```

The client re-reads the frame and requires exactly one IR transmitter. It calls the device's replay action once so the node can reject a reboot or eviction at the last moment. If that fails, take a new reading. The client never retries with a cached waveform. A `submitted` result identifies the capture. Verify the effect separately.

## How to use the closet node

| Device | First commands to learn | Limits |
| --- | --- | --- |
| Denon AVR-X3900H | Info, Back, Quick Select, specific input. Test separate discrete On and Standby codes if available. | Verify the selected input or power via the AVR. A single remote power button may be a toggle. Never label one toggle as separate on and off actions. |
| Panasonic Blu-ray | Info, Top Menu, Pop-up Menu, subtitle, audio and transport where present. Test the actual remote mode. | The model determines available network controls. Menu navigation needs a known starting screen. A toggle or tray command is manual only. |
| Roku | Try Home only on a model with an IR receiver. | Prefer [Roku ECP](https://developer.roku.com/dev/docs/external-control-api). [Simple IR remotes](https://support.roku.com/article/simple-remote-setup) need optical access. Some models require wireless remotes. |
| NVIDIA Shield | Use Bluetooth HID or Android TV control. | The [SHIELD TV Pro remote](https://www.nvidia.com/en-us/shield/shield-tv-pro/) uses Bluetooth and can emit IR for other appliances. Capturing its volume key may teach a Denon or TV command. The AR01V3's RF433 radio cannot emulate Bluetooth. |
| LG | Keep webOS as the default. | Check line of sight at the TV before considering IR. A closet-mounted emitter may never reach the panel. |

### Direct ESPHome experiment on P4

The [separate encrypted test](tests/direct/README.md) connects only to a
synthetic blaster on loopback. It verifies the same message type, carrier,
destination and timing bytes as the pinned desktop client. It includes the
build commands, memory measurements and limits on what the test proves.
The [receive trial](tests/direct/README.md#receive-private-captures)
separately exercises the closet history actions. It stages four numbered
captures in P4 RAM and drops incomplete attempts. It uses a synthetic
peer and never calls replay or sends an IR frame. The installed room
still uses explicitly selected Home Assistant keys.

### Rules for future automatic fallback

1. Try direct IP when it supports the requested function. A sleeping player may be unreachable. Loss of contact alone never proves standby.
2. Consider **one** verified, idempotent IR command per action and scene generation, such as discrete power on or a named input. Check fresh equipment state before and after. On an ambiguous timeout, refresh first. Never replay relative volume, transport, menu navigation, mute toggles or power toggles automatically.
3. For shutdown, keep fresh off confirmations from both outlets and the configured lead time ahead of any AVR standby, including IR. Account for [HDMI-CEC power linkage](https://manuals.denon.com/AVRX3900H/NA/EN/GFNFSYkabkahie.php) before turning off the TV. A failed prerequisite blocks automatic power-off.
4. Cancel obsolete requests on scene changes. Do not queue stale commands across reconnects. A received remote key is a reason to refresh the media state. Directly echoing it could create a loop.
5. Direct ESPHome still needs a route from the controller to the AR01V3. It helps when a target's network interface or Home Assistant is down. For an access point outage, retain the physical remote or use an independent control path.

## Firmware and API

The original local Git project had one commit, `7327782c14061ba8ec06378053875870ba09329f`, with no remote. The two files in `esphome/iotorero_history/` are byte-identical to the original package. The client and tests were adapted here. The parent YAML is a sanitized transcription of `iotorero-ir-rf.yaml` from ESPHome Device Builder. It preserves the ESP32 8 MB ESP-IDF configuration, inverted GPIO33 RX, GPIO25 TX, 65.5 ms idle and [IR proxy](https://esphome.io/components/ir_rf_proxy/). RF433 remains commented out and GPIO18 is held low.

| Native action | Inputs | Result |
| --- | --- | --- |
| `ir_history` | `limit` from 1 to 8 | Most recent summaries, oldest first |
| `ir_latest` | None | Latest frame's first page |
| `ir_get` | `capture_id`, `offset` | Up to 96 signed durations per page. Follow `next_offset` to -1. The CLI does this automatically. |
| `ir_since` | `after_id` | Up to eight newer summaries. Continue from the last ID while `more` is true. |
| `ir_replay` | `boot_id`, `capture_id`, `carrier_hz` | Direct calls emit immediately. The Python CLI requires `replay BOOT ID --transmit`. |
| `ir_clear` | `boot_id` | Clears RAM captures immediately, preserving the sequence counter. |

The ring holds up to 128 frames or 7,168 timing values and evicts whole frames. It never writes flash. Keep boot ID and cursor together. Restart `since` at zero after a boot change. Compare `oldest` with the saved cursor to detect missed frames. NEC decoding is best-effort and other protocols can be stored raw. Similar frames are flagged rather than discarded.

The existing configuration retains ESPHome's [default API watchdog](https://esphome.io/components/api/). Without any authenticated API client for 15 minutes the node can reboot and lose unsaved history. Wi-Fi has its own timeout. Direct use with HA offline is possible while the LAN works. If unattended capture with no HA connection becomes important, test a persistent client or review that timeout before changing firmware.

### Reuse the history package

Keep `iotorero_history/history.yaml` and `history.h` together under the folder containing your main ESPHome YAML. Add the following package and merge the `on_raw` handler into your existing receiver. Give your IR transmitter the ID `ir_tx` because the device action references it. Point one `ir_rf_proxy` infrared transmitter at that same ID. Use pins appropriate to your hardware. The full parent YAML in this module is specific to the AR01V3.

```yaml
packages:
  history: !include iotorero_history/history.yaml

# Merge into the receiver block that already specifies the input pin.
remote_receiver:
  on_raw:
    - lambda: if (puck_ir::history) puck_ir::history->push(x, millis());
```

For a module check inside the checkout, install the pinned Python requirements in `.venv` as above. The CMake tests use [python.cmake](../../third_party/cmake/python.cmake). The repository CLI tests use the [OpenInfrared helper](../../third_party/python/openinfrared.py) and [version catalog](../../third_party/versions.json). See the [detached import results](../../docs/module-reuse.md#what-worked-outside-the-checkout). Run these commands from the module folder with CMake 3.24+ and a C++17 compiler.

```powershell
cmake -S . -B build
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

### Restore or validate

Keep a backup of the live configuration. Use the existing `/config/esphome/` layout with the main YAML beside the `iotorero_history` directory. Preserve the current API key, OTA password and fallback AP credentials. Merge only missing secret names from `secrets.example.yaml` into the installation's own `secrets.yaml`. Never overwrite shared secrets or replace the current credentials with examples.

With ESPHome 2026.11.3 in a separate environment, run these from `esphome/`. Neither command installs firmware.

```powershell
esphome config iotorero-ir-rf.yaml
esphome compile --only-generate iotorero-ir-rf.yaml
```

The root `.\run.ps1 -Test` includes the C++ ring test and the client tests when Python 3.11+ is available. CMake prefers the module's `.venv` when present during configuration. Run `.\modules\closet_ir\.venv\Scripts\python.exe -B -m unittest discover -s modules/closet_ir/tests -v` from the repository root to include the pinned API library's entity types. These tests use fake frames and fake network calls.
