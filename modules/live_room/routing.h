#pragma once
#include <puck_session.hpp>
#include <home/buttons.h>
#include <scenes/scene_target.h>
#include <image_remote.h>
#include <nlohmann/json_fwd.hpp>
#include <ui/navigation.h>

namespace live_room {
// Identifiers in a route table are local to one installed wheel. Only the
// adapter resolves them to a native name, preset or physical client.
class Routing {
    puck::abi::Session& session;
    std::vector<std::string> inputs, ports;
    std::vector<PkRouteEntry> entries;
    uint32_t lookup(const PkLookup& request) const;

public:
    explicit Routing(puck::abi::Session& owner) : session(owner) {}
    void configure(const sim::SceneSet& config);
    PkNavigation resolve(const std::string& input, const std::string& port, uint32_t selected, uint32_t flags,
                         uint32_t disc, uint32_t roku) const;
    static uint32_t command(puck::Key key);
    static constexpr uint32_t arrows = (1u << std::size(puck::playerButtons)) - 1;
    bool playerKey(puck::Key key, uint32_t allowed, bool ring) const;
    const page_config::HomeButton* binding(const puck::Face& face, const page_config::HomeBindings& layout,
                                           size_t index) const;
    image_remote::Route handset(const nlohmann::json& choice, const image_remote::Button& button, bool api,
                                bool waitingForApp = false, bool busy = false) const;
    PkPermit permit(const PkPress& request, puck::Millis now);
};
} // namespace live_room
