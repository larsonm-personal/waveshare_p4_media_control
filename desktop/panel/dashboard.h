#pragma once
#include "puck.h"
#include <array>
#include <optional>
#include <string>

namespace sim {
struct PanelRow {
    std::string label, value;
};

struct DialIndicators {
    bool powered, dropNext;
    unsigned requests;
};
struct SwitchPicker {
    bool multiple{};
    std::string mode;
};

struct HidIndicators {
    bool lan{}, requesting{}, testing{};
    bool clickerSaved{}, clickerOn{}, held{};
    bool playerSaved{}, playerOn{};
    std::string peer, comparison;
};

struct DemoTv {
    bool online = true, awake = true, opened = false, playing = false;
    bool otherInput = false, receiverOnline = true;
    int focus = 0, clip = 1;
};

struct Dashboard {
    std::optional<DemoTv> tvScreen;
    std::optional<unsigned> shieldRevision;
    std::optional<HidIndicators> hidDemo;
    std::optional<DialIndicators> dialDemo;
    std::optional<SwitchPicker> switchPicker;
    puck::Face face;
    std::array<PanelRow, 4> rows{};
    std::array<PanelRow, 4> extraRows{};
    std::string status, note, audioSummary, hint;
    std::string plugTest;
    bool fault = false, retry = false;
    bool connected = false, canArm = false, stepDemo = false;
};
} // namespace sim
