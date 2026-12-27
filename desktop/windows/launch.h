#pragma once
#include "players/player_view.h"
#include <mock_equipment.h>
#include <filesystem>
#include <string>
#include <vector>

namespace sim {
enum class Mode {
    demo,
    hidDemo,
    ha,
    playerFeed,
    roomFeed,
    roomDemo,
    tvFeed,
    tvDemo,
    shieldDemo,
    shieldFeed,
    denonDirect,
    denonReplay,
    denonDemo,
    stepDemo,
    denonStep,
    irPreview,
    irPicker
};

enum class ConfigSource { none, factory, localWheel, connection, file };

struct Launch {
    Mode mode{};
    ConfigSource config{};
    const wchar_t* title{};
    unsigned intervalMs = 125;

    std::filesystem::path settingsFile;
    std::filesystem::path denonTrace;
    std::filesystem::path irCatalog, irDatabase, irLibrary;
    TvLink tvLink = TvLink::independent;
    PlayerKind player = PlayerKind::cast;
    std::string playerInput, discInput;
    double startDb = 0;
};

// Arguments exclude the executable name. Parsing never opens a file or device.
Launch parseLaunch(const std::vector<std::wstring>& args);
} // namespace sim
