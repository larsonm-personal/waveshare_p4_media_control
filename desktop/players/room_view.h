#pragma once
#include "player_view.h"
#include "denon/denon_view.h"

namespace sim {
// The caller supplies the actual main-zone input name for this player.
Dashboard roomDashboard(const DenonMonitor& receiver, const PlayerView& player, const std::string& input,
                        puck::Millis now, const puck::Settings& settings = {});

// One private pipe is shared across input changes. Each new reader gets a fresh session.
class RoomWatch {
public:
    RoomWatch(std::string castInput, std::string discInput);
    std::string update(const DenonMonitor& receiver, puck::Millis now);
    unsigned sessionId() const { return session; }
    PlayerView& reader() { return player; }
    Dashboard snapshot(const DenonMonitor& receiver, puck::Millis now,
                       const puck::Settings& settings = {}) const;

private:
    std::string cast, disc, active;
    puck::Millis since = 0;
    unsigned session = 0;
    PlayerView player;
};

// Synthetic observations for the Windows demo. Only the display options can vary.
class RoomViewDemo {
public:
    Dashboard snapshot(puck::Millis now, const puck::Settings& settings = {});

private:
    DenonMonitor receiver;
    RoomWatch watch{"MPLAY", "BD"};
    puck::Millis next = 0;
};
} // namespace sim
