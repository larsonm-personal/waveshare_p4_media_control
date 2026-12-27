#include "button_filter.h"
#include <algorithm>

namespace irpicker {
std::set<bh::Btn> indexedButtons(const bh::Index& ix, uint32_t id) {
    std::set<bh::Btn> keys;
    for (auto s = ix.remoteSigsBegin(id); s != ix.remoteSigsEnd(id); ++s)
        keys.insert(s->btn);
    return keys;
}

ButtonList filterButtons(const bh::Index& ix, const bh::Matcher& match, const std::vector<bh::Btn>& wanted) {
    ButtonList list;
    for (auto id : match.rankedRemotes(match.codesetCount())) {
        const auto keys = indexedButtons(ix, id);
        if (keys.empty())
            continue; // A raw Power frame gives no button inventory.
        ++list.total;
        if (!std::all_of(wanted.begin(), wanted.end(), [&](auto key) { return keys.count(key); }))
            continue;
        list.sets.push_back(id);
        for (auto key : keys)
            ++list.choices[key];
    }
    // Leave out shared keys, including any that have already been selected.
    for (auto it = list.choices.begin(); it != list.choices.end();) {
        if (it->second == list.sets.size())
            it = list.choices.erase(it);
        else
            ++it;
    }
    return list;
}
} // namespace irpicker
