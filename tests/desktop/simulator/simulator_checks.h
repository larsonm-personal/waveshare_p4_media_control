#pragma once
#include <scene_config.h>
#include "panel/display.h"
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <string_view>

namespace desktop_tests {
inline int checks = 0;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        ++desktop_tests::checks;                                                                             \
        if (!(expr))                                                                                         \
            throw std::runtime_error(std::string(__FILE__) + ":" + std::to_string(__LINE__) + " " #expr);    \
    } while (false)

// Always render and check the frame, even when no image files are requested.
void capture(sim::Display& display, const sim::Dashboard& frame, const char* name);

void checkScenes(sim::Display& display, const sim::Config& cfg, const sim::Json& example);
void checkPages(sim::Display& display, const sim::Config& cfg, const sim::Json& example);
void checkHid(sim::Display& display);
void checkIr(sim::Display& display, const sim::Config& cfg, std::string_view option, const char* path);
void checkDenon(sim::Display& display, const sim::Config& cfg);
void checkPlayers(sim::Display& display);
bool runPlayerSamples(std::string_view option);
void checkObserver(sim::Display& display);
#ifdef _WIN32
void checkHaServer(const char* port);
#endif
} // namespace desktop_tests
