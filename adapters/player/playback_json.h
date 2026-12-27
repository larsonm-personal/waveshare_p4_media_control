#pragma once
#include <media.h>
#include <nlohmann/json.hpp>
#include <optional>

namespace puck {
inline bool castInactive(const nlohmann::json& receiver) {
    using Json = nlohmann::json;
    return receiver.value("active_input", Json{}) == false || receiver.value("hdmi_standby", Json{}) == true;
}

// A player can change tracks between samples. Never combine a new position
// with an old duration, or use the seek window of a live stream as its length.
inline std::optional<Playback> playbackClock(const nlohmann::json& media, Millis now) {
    using Json = nlohmann::json;
    if (!media.is_object())
        return std::nullopt;
    const auto state = media.value("state", Json{});
    if (state != "PLAYING" && state != "PAUSED" && state != "BUFFERING")
        return std::nullopt;
    Playback clock{0, 0, now, state == "PLAYING"};
    const auto position = media.value("position_ms", Json{});
    const auto duration = media.value("duration_ms", Json{});
    if (media.value("stream_type", Json{}) != "LIVE" && position.is_number_unsigned() &&
        duration.is_number_unsigned() && duration > 0 && position <= duration) {
        clock.position = position.get<Millis>();
        clock.duration = duration.get<Millis>();
    }
    return clock;
}
} // namespace puck
