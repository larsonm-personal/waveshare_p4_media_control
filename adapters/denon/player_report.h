#pragma once
#include "puck.h"
#include <string_view>

namespace puck {
class DenonPoll;
enum class PlayerMatch { otherInput, expired, waiting, inactive, idle, attached };

// One observation from a player reader. The host supplies its exact AVR input.
// sampledAt is receipt time. readMs is the time the reader already spent.
struct PlayerReport {
    Playback clock;
    Millis readMs = 0;
    double rate = 0; // Unknown speed holds the last position.
    bool hdmiInactive = false;
    std::string status; // Empty when there is no current track.
    std::string notice; // Live or elapsed time without a duration.
    std::string format; // Labeled codec or media type, when available.
    bool audioOnly = false;

    bool fresh(Millis now) const;
    PlayerMatch match(const DenonPoll& receiver, std::string_view input, Millis now) const;
    void showClock(Face& face, Millis now) const;
    // Apply only an attached report to a freshly composed receiver face.
    void showOnReceiver(Face& face, Millis now) const;
};
} // namespace puck
