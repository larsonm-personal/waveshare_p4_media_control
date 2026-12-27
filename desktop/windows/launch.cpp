#include "launch.h"
#include "simulator/room.h"
#include <stdexcept>

namespace sim {
namespace {
double startLevel(const std::wstring& value) {
    // DenonTrial validates the receiver's range and half-step resolution.
    if (value.find_first_not_of(L"-0123456789.") == std::wstring::npos) {
        size_t end = 0;
        const auto level = std::stod(value, &end);
        if (end == value.size() && level < 0)
            return level;
    }
    throw std::invalid_argument("Use --denon-step with the current negative dB level.");
}
} // namespace

Launch parseLaunch(const std::vector<std::wstring>& args) {
    using Source = ConfigSource;
    if (args.empty())
        return {Mode::demo, Source::localWheel, L"Media puck"};
    const auto& option = args.front();
    const auto count = args.size();
    if (count == 1) {
        if (option == L"--observe")
            return {Mode::ha, Source::connection, L"Home Assistant", 500};
        if (option == L"--denon")
            return {Mode::denonDirect, Source::connection, L"Denon"};
        if (option == L"--tv-feed")
            return {Mode::tvFeed, Source::connection, L"LG and Denon"};
        if (option == L"--shield-feed")
            return {Mode::shieldFeed, Source::none, L"Paired Android TV remote"};
        if (option == L"--hid-demo")
            return {Mode::hidDemo, Source::factory, L"Offline Bluetooth media keys"};
    }

    if (option == L"--ir-picker" || option == L"--ir-picker-demo") {
#ifdef PUCK_BEAMHOUND
        Launch picker{Mode::irPicker, Source::localWheel, L"Guided IR picker"};
        if (option == L"--ir-picker-demo" && count == 1)
            return picker;
        if (option == L"--ir-picker" && (count == 2 || count == 3) && !args[1].empty()) {
            picker.irDatabase = args[1];
            if (count == 3)
                picker.irLibrary = args[2];
            return picker;
        }
        throw std::invalid_argument("Use --ir-picker-demo or --ir-picker FOLDER_OR_INDEX [LIBRARY].");
#else
        throw std::runtime_error("Reconfigure the simulator with PUCK_BEAMHOUND=ON for guided IR matching.");
#endif
    }

    if (count == 2 && !args[1].empty()) {
        const auto& value = args[1];
        if (option == L"--config") {
            Launch preview{Mode::demo, Source::file, L"Offline settings preview"};
            preview.settingsFile = value;
            return preview;
        }
        if (option == L"--tv-link") {
            Launch rehearsal{Mode::demo, Source::factory, L"Offline HDMI-CEC rehearsal"};
            rehearsal.tvLink = parseTvLink(std::filesystem::path(value).u8string());
            return rehearsal;
        }
        if (option == L"--ir-catalog") {
            Launch catalog{Mode::irPreview, Source::localWheel, L"Offline IR catalog"};
            catalog.irCatalog = value;
            return catalog;
        }
        if (option == L"--denon-record") {
            Launch record{Mode::denonDirect, Source::connection, L"Record Denon"};
            record.denonTrace = value;
            return record;
        }
        if (option == L"--denon-step") {
            Launch trial{Mode::denonStep, Source::connection, L"Live Denon step trial"};
            trial.startDb = startLevel(value);
            return trial;
        }
    }

    // An input label opts into receiver monitoring. Standalone players below
    // use only their pipe and an optional display file.
    if (count == 2 && !args[1].empty() && args[1] != L"--display") {
        auto paired = [&](Mode mode, const wchar_t* title, PlayerKind player = PlayerKind::cast) {
            Launch feed{mode, Source::connection, title};
            feed.player = player;
            feed.playerInput = std::filesystem::path(args[1]).u8string();
            return feed;
        };
        if (option == L"--room-feed")
            return paired(Mode::roomFeed, L"Denon and Cast");
        if (option == L"--disc-feed")
            return paired(Mode::roomFeed, L"Denon and disc", PlayerKind::disc);
        if (option == L"--heos-feed")
            return paired(Mode::roomFeed, L"Denon and HEOS", PlayerKind::heos);
        if (option == L"--shield-feed") {
            auto shield = paired(Mode::shieldFeed, L"Paired Android TV remote");
            shield.intervalMs = 40;
            return shield;
        }
    }
    if (option == L"--room-watch" && count == 3 && !args[1].empty() && !args[2].empty()) {
        Launch watch{Mode::roomFeed, Source::connection, L"Follow Denon input"};
        watch.playerInput = std::filesystem::path(args[1]).u8string();
        watch.discInput = std::filesystem::path(args[2]).u8string();
        return watch;
    }

    auto viewer = [&](Launch launch, size_t required = 1) {
        if (count == required)
            return launch;
        if (count != required + 2 || args[required] != L"--display" || args.back().empty())
            throw std::invalid_argument("Expected an optional --display FILE.");
        launch.config = Source::file;
        launch.settingsFile = args.back();
        return launch;
    };
    if (option == L"--denon-replay" && count >= 2 && !args[1].empty()) {
        Launch replay{Mode::denonReplay, Source::none, L"Offline Denon replay"};
        replay.denonTrace = args[1];
        return viewer(replay, 2);
    }
    if (option == L"--denon-step-demo") {
        Launch trial{Mode::stepDemo, Source::none, L"Offline Denon step trial"};
        trial.startDb = -45.0;
        return viewer(trial);
    }
    if (option == L"--shield-demo")
        return viewer({Mode::shieldDemo, Source::none, L"Offline Shield remote"});
    if (option == L"--denon-demo")
        return viewer({Mode::denonDemo, Source::none, L"Offline Denon demo", 25});
    if (option == L"--room-demo")
        return viewer({Mode::roomDemo, Source::none, L"Offline room monitor"});
    if (option == L"--tv-demo")
        return viewer({Mode::tvDemo, Source::none, L"Offline TV and receiver"});
    if (option == L"--cast-feed")
        return viewer({Mode::playerFeed, Source::none, L"Cast playback"});
    if (option == L"--disc-feed" || option == L"--heos-feed") {
        const bool disc = option == L"--disc-feed";
        Launch feed{Mode::playerFeed, Source::none, disc ? L"Disc playback" : L"HEOS playback"};
        feed.player = disc ? PlayerKind::disc : PlayerKind::heos;
        return viewer(feed);
    }
    throw std::invalid_argument("Invalid launch arguments. See README.md for simulator and viewer options.");
}
} // namespace sim
