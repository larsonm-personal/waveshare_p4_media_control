#pragma once
#include "scene_target.h"
#include <puck.h>
#include <string_view>

namespace sim {
// Slot zero is All off. The remaining entries supply tiles and Home shortcuts.
inline void showSceneTiles(puck::Face& face, const std::vector<SceneTarget>& choices,
                           std::string_view selectedId) {
    for (std::size_t slot = 0; slot < face.sceneTiles.size(); ++slot) {
        auto& tile = face.sceneTiles[slot];
        if (slot + 1 < choices.size()) {
            const auto& item = choices[slot + 1];
            tile = {item.label, item.playback, item.id == selectedId};
        } else
            tile = {};
    }
}
} // namespace sim
