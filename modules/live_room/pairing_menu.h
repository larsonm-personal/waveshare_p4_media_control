#pragma once
#include <puck.h>
#include <nlohmann/json_fwd.hpp>

namespace live_room {
// The dial chooses a device and confirms a specific discovery result. Only the
// transport adapter knows the network address, pairing keys or token.
class PairingMenu {
public:
    void open(puck::Face& face);
    void close(puck::Face& face, nlohmann::json& output) const;
    void press(puck::Face& face, puck::Key key, nlohmann::json& output);
    void update(puck::Face& face, const nlohmann::json& reply);

private:
    enum class Step { devices, searching, results, review, connecting, finished };
    Step step = Step::devices;
    int device = 0;
    std::string selection;
};
} // namespace live_room
