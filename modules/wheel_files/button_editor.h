#pragma once
#include <denon/avr.h>
#include <sequence.h>
#include <switch_plan.h>
#include <set>
#include <nlohmann/json_fwd.hpp>

namespace wheel_files {
// The host resolves pairing slots. Only public capabilities cross into the editor.
struct ButtonDevices {
    bool denon = false, shield = false;
    const denon::Reading* receiver = nullptr;
    bool playback = false, navigation = false;
    const av::State* outlets = nullptr;
    av::Millis now = 0;
    const std::set<std::string>* lighting = nullptr;
};

nlohmann::json buttonEditor(const nlohmann::json& wheel, const switch_plan::Roles& roles,
                            const ButtonDevices& devices);
} // namespace wheel_files
