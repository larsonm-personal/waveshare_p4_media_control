#pragma once
#include "panel/dashboard.h"
#include <denon/player_report.h>
#include "feed.h"
#include <string_view>

namespace sim {
enum class PlayerKind { cast, disc, heos };

// One reader, one complete playback report per line. The host selects the player.
class PlayerView {
public:
    explicit PlayerView(PlayerKind kind = PlayerKind::cast, unsigned session = 0)
        : kind_(kind), session_(session) {}
    bool isDisc() const { return kind_ == PlayerKind::disc; }
    bool isHeos() const { return kind_ == PlayerKind::heos; }
    std::string name() const { return isDisc() ? "Disc" : isHeos() ? "HEOS" : "Cast"; }
    void feed(std::string_view bytes, puck::Millis now);
    void finish() { stopped = true; }
    const puck::PlayerReport& report() const { return playback; }
    std::string appId() const;
    Dashboard snapshot(puck::Millis now, const puck::Settings& settings = {}) const;

private:
    PlayerKind kind_;
    unsigned session_; // Zero for a dedicated, single-player pipe.
    ReportReader reports;
    nlohmann::json latest;
    puck::PlayerReport playback;
    bool stopped = false;
};
} // namespace sim
