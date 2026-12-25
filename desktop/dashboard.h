#pragma once
#include "puck.h"
#include <array>
#include <optional>
#include <string>

namespace sim {
struct PanelRow { std::string label, value; };

struct DialIndicators { bool powered, dropNext; unsigned requests; };

struct Dashboard {
    std::optional<DialIndicators> dialDemo;
    puck::Face face;
    std::array<PanelRow, 4> rows{};
    std::array<PanelRow, 4> audioRows{};
    std::string status, note, audioSummary;
    std::string plugTest;
    bool fault = false, retry = false;
    bool connected = false;
};
} // namespace sim
