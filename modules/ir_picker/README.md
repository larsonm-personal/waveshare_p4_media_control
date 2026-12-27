# Guided IR identification

This C++17 adapter uses the [Beamhound core at 6a2fa740cb](https://github.com/bfeller/beamhound/tree/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7/src/core) as a library. The MIT-licensed sources are fetched by CMake, checked against a SHA-256 pin and compiled in the build directory. The generated `Beamhound-LICENSE.txt` accompanies the Windows executable. A local checkout can be supplied with `FETCHCONTENT_SOURCE_DIR_BEAMHOUND`. No Cardputer drivers, Python, Home Assistant, LVGL or IR transmitter are needed by this module.

## Use in a CMake project

```cmake
include(CTest)
set(IR_PICKER_TESTS ON)
add_subdirectory(modules/ir_picker)
target_link_libraries(my_app PRIVATE ir_picker)
```

```cpp
#include "picker.h"

irpicker::Picker picker(irpicker::example());
// Display picker.title() and picker.rows(). Each row has a title and a note.
// Forward a zero-based selection to picker.choose(index) or call picker.back().
```

A row with `Action::none` is informational. Render again after each selection. `choose` returns whether the page changed. Refresh updates the current page in place. Back returns false at the root. The index remains in the picker for the session because Beamhound's matcher borrows it.

For real data, initialize `irpicker::Database::index` with `bh::buildIndex` or load an index made by this build with `bh::Index::load`. Supply named recordings as positive, alternating mark and space durations in microseconds, starting with a mark. Set `readCaptures` to a local loader if new recordings can arrive. Keep names unique. A refresh appends new names without replacing evidence behind earlier answers.

[Beamhound's Matcher](https://github.com/bfeller/beamhound/blob/6a2fa740cb998aaaec4eb7a0ed90ceaf05dce6e7/src/core/matcher.hpp) chooses each question. Button names and device categories use its public labels. The host maps the resulting rows to its own screen. A suggested test transmission is informational. Skip leaves the candidate set unchanged. Back replays the previous choices against the same index, including skips that the matcher does not record as narrowing steps.

The shortlist uses one representative per decoded code set and displays its aliases in the preview. Remotes with no decoded keys are shown separately because distinct raw Power timings can otherwise share an empty set. A profile is a candidate only. No step transmits or assigns a key.

## Filtering a shortlist

The picker offers **Filter by button** when at least one indexed key can narrow the list. **Add a button** requires both keys in the same code set. **Clear filters** preserves the captured signals and other answers. The filter uses only the decoded key inventory. A missing key is inconclusive.

To use this independently of the menu, include `button_filter.h` and call `irpicker::filterButtons(index, matcher, {bh::Btn::Menu, bh::Btn::Next})` with the same index used to construct the matcher. The result contains the total decoded set count, ranked representative remote IDs and counts for keys that could narrow the selection further. It never changes the matcher. Raw-only profiles stay in `matcher.candidates()`.

## Tools

- `puck_ir_index FOLDER OUTPUT.bin` builds a local index from a tree of `category/brand/model.ir` files. Load only locally generated or trusted indexes. Keep the database's own license with its data.
- `ir_picker_tests` exercises the matcher with fictional signals, including missed presses, refresh, skip and Back. An optional folder argument measures how many source profiles survive a replay of their own Power signal in memory. This measures database consistency only.
- `ir_picker_tests --buttons INDEX.bin` counts brand and type lists with at least two decoded sets, lists where one key helps, and lists with a pair more selective than either key on its own.
- The parent project's `PUCK_FLIPPER_DATA` option adds the [Flipper Devices dataset](https://github.com/flipperdevices/IRDB/tree/f7b15366521cc81ba11b341538f0097bddbb748b) and a target named `ir_flipper_data`. It defaults to off.
