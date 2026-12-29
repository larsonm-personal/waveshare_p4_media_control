#pragma once
#include "denon_face.h"
#include "denon_poll.h"
#include "player_report.h"
#include <puck_transport.hpp>

namespace puck {
// Only the display owner calls these methods. The dial accepts observations
// without owning a network client or a command sender.
class DenonDial {
public:
    explicit DenonDial(Millis now = 0, const Settings& settings = {}, const PageBindings& pages = {});
    void begin(Millis now);
    void finish(std::optional<denon::Reading> result, Millis now, bool pollDetails = true);
    PlayerMatch observe(std::string input, PlayerReport report, Millis now);
    bool hasPlayer() const { return player.has_value(); }
    bool pending() const { return started.has_value(); }
    void press(Key key, Millis now);
    bool turn(int steps, Millis now);
    bool tick(Millis now);

    DenonPoll poll;
    Power power;
    Face face;

private:
    std::unique_ptr<abi::Session> menu = std::make_unique<abi::Session>(PK_MODE_DOCUMENTS);
    struct AttachedPlayer {
        std::string input;
        PlayerReport report;
    };
    std::optional<AttachedPlayer> player;
    void compose(Millis now);
    std::optional<Millis> started;
    DenonPoll::Status shown = DenonPoll::Status::unavailable;
};
} // namespace puck
