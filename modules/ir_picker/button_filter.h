#pragma once
#include "core/matcher.hpp"
#include <map>
#include <set>
#include <vector>

namespace irpicker {
// A view of the indexed keys. Filtering never answers a matcher question.
struct ButtonList {
    size_t total = 0;                  // Decoded sets before filtering.
    std::vector<uint32_t> sets;        // One ranked remote per remaining set.
    std::map<bh::Btn, size_t> choices; // Buttons that would narrow it further.
};

std::set<bh::Btn> indexedButtons(const bh::Index& ix, uint32_t id);
ButtonList filterButtons(const bh::Index& ix, const bh::Matcher& match,
                         const std::vector<bh::Btn>& wanted = {});
} // namespace irpicker
