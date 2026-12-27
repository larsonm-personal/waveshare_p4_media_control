#include "picker.h"
#include <algorithm>

namespace irpicker {
Database example() {
    // Fictional handsets. Power is shared, Vol + separates three families,
    // and device type and brand distinguish the remaining code sets.
    Database db;
    db.demo = true;
    auto& ix = db.index;
    ix.strings = {"", "Aster", "Birch"};
    auto code = [](uint32_t cmd) { return bh::IrCode{bh::Proto::NEC, 0x53, cmd}; };
    auto add = [&](uint32_t set, std::string model) {
        const auto id = static_cast<uint32_t>(ix.remotes.size());
        const auto group = set % 2 ? bh::Group::Receiver : bh::Group::TV;
        const auto name = static_cast<uint32_t>(ix.strings.size());
        ix.strings.push_back(std::move(model));
        ix.remotes.push_back({group, 1 + set / 2 % 2, name, 0, set});
        ix.sigs.push_back({bh::canonicalKey(code(1)), id, bh::Btn::Power});
        ix.sigs.push_back({bh::canonicalKey(code(10 + set / 4)), id, bh::Btn::VolUp});
        ix.sigs.push_back({bh::canonicalKey(code(30 + set)), id, bh::Btn::Right});
        // Only one Aster TV family lists both Play and Menu.
        if (set == 0 || set == 4)
            ix.sigs.push_back({bh::canonicalKey(code(50)), id, bh::Btn::Play});
        if (set == 0 || set == 8)
            ix.sigs.push_back({bh::canonicalKey(code(51)), id, bh::Btn::Menu});
    };
    ix.codesetCount = 12;
    for (uint32_t set = 0; set < ix.codesetCount; ++set)
        add(set, std::string(set % 2 ? "Amp " : "Panel ") + std::to_string(100 + set));
    add(0, "Panel 100S");
    std::sort(ix.sigs.begin(), ix.sigs.end(), [](auto a, auto b) { return a.key < b.key; });
    ix.buildDerived();
    db.captures = {{"Sample Power", bh::encode(code(1)).timings, bh::Btn::Power},
                   {"Sample Vol +", bh::encode(code(10)).timings, bh::Btn::VolUp}};
    return db;
}
} // namespace irpicker
