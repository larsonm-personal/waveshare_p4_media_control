#pragma once
#include <denon/player_report.h>
#include <optional>

namespace trial {
// Synthetic observations, independent of the HTTP receiver. A button supplies
// one report and never changes the main zone or starts media.
struct PlayerSample {
    const char* input{};
    const char* label{};
    puck::PlayerReport report;
};

inline std::optional<PlayerSample> playerSample(std::string_view line, puck::Millis now) {
    puck::PlayerReport report;
    if (line == "movie") {
        report.clock = {2640000, 6600000, now, true};
        report.status = "Playing"; // A disc position without a reported rate.
        return PlayerSample{"BD", "Disc position", report};
    }
    if (line == "inactive") {
        report.clock.sampledAt = now;
        report.hdmiInactive = true;
        return PlayerSample{"MPLAY", "Cast HDMI inactive", report};
    }
    if (line == "live") {
        report.clock = {0, 0, now, true};
        report.status = "Playing";
        report.notice = "Live";
        report.format = "Cast  video/webm";
        return PlayerSample{"MPLAY", "Cast live", report};
    }
    if (line != "cast" && line != "paused")
        return {};
    const bool playing = line == "cast";
    report.clock = {72000, 160000, now, playing};
    report.rate = 1;
    report.status = playing ? "Playing" : "Paused";
    report.format = "Cast  avc1, mp4a";
    return PlayerSample{"MPLAY", playing ? "Cast playing" : "Cast paused", report};
}
} // namespace trial
