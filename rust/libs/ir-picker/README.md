# Guided IR identification

The `ir-picker` Rust library turns a set of captured presses into a ranked shortlist. The menu, history and filters belong to Rust. The optional `beamhound` feature adds the [Beamhound core at 6a2fa740cb](https://github.com/bfeller/beamhound/tree/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7/src/core) for desktop matching. No network connection or transmitter is involved.

## Use the Rust library

The default library exposes `Capture` and `filter_buttons`. It uses
safe Rust and `alloc`. It needs a heap, with no OS, registry crate,
hardware driver, signal database or C++ compiler required to run the
filter. Cargo may still need registry metadata for the optional dependencies.
Supply one decoded button list per ranked candidate and the keys
known to be present. Duplicate encodings count once. The result lists
the remaining candidates in rank order and only the keys that could
narrow that list further.

Copy this directory as a unit. Keep the optional adapter files if you
might enable matching later. Run `cargo run --example filter` for a
[worked example](examples/filter.rs). To consume just the filter, use

```toml
[dependencies]
ir-picker = { path = "path/to/ir-picker" }
```

## Optional matcher

For the guided picker on a desktop, enable `beamhound`.

```toml
[dependencies]
ir-picker = { path = "path/to/ir-picker", features = ["beamhound"] }
```

Use the CMake option `PUCK_BEAMHOUND=ON` in the parent project. It fetches and verifies the pinned archive and sets `BEAMHOUND_SOURCE` for Cargo. A local checkout can be supplied with `FETCHCONTENT_SOURCE_DIR_BEAMHOUND`. For a separate Cargo build, set `BEAMHOUND_SOURCE` to the root of that checkout and provide a C++17 compiler. Copy the MIT license alongside any executable that includes the core. The parent build writes `Beamhound-LICENSE.txt`.

```rust
use ir_picker::{Picker, example};

let mut picker = Picker::new(example());
let start = picker.rows().iter().position(|row| row.title == "Start with Power").unwrap();
assert!(picker.choose(start));
assert_eq!(picker.title(), "Power press");
assert!(picker.back());
```

Display `picker.title()` followed by the title and note of each row. Only select rows where `row.enabled()` is true. `choose(index)` reports a page change. Refresh updates the current page in place. `back()` returns false at the root.

Use `Database::open` to build a database from a folder or load a trusted local `.bin` index. Call `database.recordings(loader)` to install a local loader that supplies `Vec<Capture>` on refresh. Each recording has a unique name and alternating positive mark and space durations in microseconds, starting with a mark. Each load supplies the complete list of current choices. Refresh replaces that list, including changed timings under an existing name. A failed refresh clears the choices until the next successful load. The picker retains a copy of each selected recording to replay earlier answers on Back. A recording already used in this path is hidden until the corresponding answer is undone.

[Beamhound's Matcher](https://github.com/bfeller/beamhound/blob/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7/src/core/matcher.hpp) chooses each question. Button names and device categories use its public labels. The host maps the resulting rows to its own screen. A suggested test transmission is informational. Skip leaves the candidate set unchanged. Back replays the previous choices against the same index, including skips that the matcher does not record as narrowing steps. A brand search starts with `StartBrand`. A later answer carries the Beamhound brand ID (`ChooseBrand`) or category code (`ChooseGroup`). Use the action to identify the option. Display text can repeat across groups.

The shortlist uses one representative per decoded code set and displays its aliases in the preview. Remotes with no decoded keys are shown separately because distinct raw Power timings can otherwise share an empty set. A profile is a candidate only. No step transmits or assigns a key.

## Filtering a shortlist

The picker offers **Filter by button** when at least one indexed key can narrow the list. **Add a button** requires both keys in the same code set. **Clear filters** preserves the captured signals and other answers. The filter uses only the decoded key inventory. A missing key is inconclusive.


`Database::filter(&wanted)` accepts up to two selected button IDs from the menu and returns the total decoded set count, ranked representative remote IDs and counts for keys that could narrow the selection. It leaves `Database::candidates()` intact, including raw-only profiles.

## Native boundary

[CXX declarations](src/bridge.rs) generate both sides of the interface and check enum values against the pinned library. [The adapter](src/bridge.hpp) holds the index and matcher together because the matcher borrows the index. The Rust application uses one `Database` owner. Question and candidate data cannot be borrowed across a mutable call. Only the adapter and the external core need a C++ toolchain. The P4 firmware links neither.

## Tools

- `puck_ir_index FOLDER OUTPUT.bin` builds a local index from a tree of `category/brand/model.ir` files. Load only locally generated or trusted indexes. Keep the database's own license with its data.
- `ir_picker_tests` exercises the matcher with fictional signals, including missed presses, refresh, skip and Back. An optional folder argument measures how many source profiles survive a replay of their own Power signal in memory. This measures database consistency only.
- `ir_picker_tests --buttons INDEX.bin` counts brand and type lists with at least two decoded sets, lists where one key helps, and lists with a pair more selective than either key on its own.
- The parent project's `PUCK_FLIPPER_DATA` option adds the [Flipper Devices dataset](https://github.com/flipperdevices/IRDB/tree/f7b15366521cc81ba11b341538f0097bddbb748b) and a target named `ir_flipper_data`. It defaults to off.
