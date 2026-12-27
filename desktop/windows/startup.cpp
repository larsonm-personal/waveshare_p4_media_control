#include "startup.h"
#include <windows.h>
#include <shellapi.h>
#include <memory>
#include <stdexcept>

namespace sim {
Launch launchOptions() {
    int count = 0;
    std::unique_ptr<LPWSTR, decltype(&LocalFree)> args(CommandLineToArgvW(GetCommandLineW(), &count),
                                                       LocalFree);
    if (!args)
        throw std::runtime_error("Could not read arguments.");
    return parseLaunch(std::vector<std::wstring>(args.get() + 1, args.get() + count));
}

std::filesystem::path configPath() {
    wchar_t path[MAX_PATH];
    const auto count = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!count || count >= MAX_PATH)
        throw std::runtime_error("Cannot locate executable.");
    // A standalone copy uses its own folder. A checkout uses the project
    // root above build/Release. Neither needs a loose copy of the defaults.
    auto root = std::filesystem::path(path).parent_path();
    const auto project = root.parent_path().parent_path();
    if (root.parent_path().filename() == "build" && std::filesystem::exists(project / "CMakeLists.txt"))
        root = project;
    return root / "config.local.json";
}

Json readConfig(const Launch& launch) {
    switch (launch.config) {
    case ConfigSource::none:
        return {};
    case ConfigSource::factory:
        return factorySettings();
    case ConfigSource::localWheel:
        return readWheel(configPath());
    case ConfigSource::connection: {
        const auto local = configPath();
        if (!std::filesystem::exists(local))
            throw std::runtime_error(
                "Copy config.example.json to config.local.json and configure the selected connection first.");
        return readSettings(local);
    }
    case ConfigSource::file:
        return readSettings(launch.settingsFile);
    }
    throw std::logic_error("Unknown launch configuration.");
}
} // namespace sim
