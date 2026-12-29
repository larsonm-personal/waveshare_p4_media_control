#include "routing.h"
#include <home/home_source.h>
#include <nlohmann/json.hpp>
#include <stdexcept>

namespace live_room {
using namespace puck;
using Json = nlohmann::json;
static_assert(uint32_t(Scene::off) == PK_PLAYER_OFF && uint32_t(Scene::disc) == PK_PLAYER_DISC &&
              uint32_t(Scene::shield) == PK_PLAYER_SHIELD && uint32_t(Scene::roku) == PK_PLAYER_ROKU &&
              uint32_t(Scene::phone) == PK_PLAYER_PHONE);
static_assert(std::size(playerButtons) == 7 && std::size(playbackButtons) == 5);
namespace {
uint32_t findName(const std::vector<std::string>& names, const std::string& name) {
    if (name.empty())
        return 0;
    const auto it = std::find(names.begin(), names.end(), name);
    // An unrecognized input is distinct from an unspecified one.
    return it == names.end() ? UINT32_MAX : 1 + static_cast<uint32_t>(it - names.begin());
}
uint32_t intern(std::vector<std::string>& names, const std::string& name) {
    const auto known = findName(names, name);
    if (known != UINT32_MAX)
        return known;
    names.push_back(name);
    return static_cast<uint32_t>(names.size());
}
} // namespace

void Routing::configure(const sim::SceneSet& config) {
    inputs.clear();
    ports.clear();
    entries.clear();
    entries.reserve(config.targets.size());
    for (const auto& scene : config.targets) {
        const auto& equipment = scene.equipment;
        entries.push_back({intern(inputs, sim::PlayerRoutes::key(equipment.input)),
                           intern(ports, equipment.tvInput), uint32_t(scene.playback)});
    }
}

PkNavigation Routing::resolve(const std::string& input, const std::string& port, uint32_t selected,
                              uint32_t flags, uint32_t disc, uint32_t roku) const {
    const PkRoutes request{abi::bytes(entries.data(), entries.size() * sizeof(PkRouteEntry)),
                           findName(inputs, input),
                           findName(ports, port),
                           selected,
                           flags,
                           disc,
                           roku};
    PkNavigation out{};
    if (session.exchange(PK_EVENT_ROUTES, 0, request, out) != PK_STATUS_OK)
        throw std::invalid_argument("Invalid route table");
    return out;
}

uint32_t Routing::command(Key key) {
    uint32_t bit = 1;
    for (const auto& button : playerButtons) {
        if (button.key == key)
            return bit;
        bit <<= 1;
    }
    for (const auto& button : playbackButtons) {
        if (button.key == key)
            return bit;
        bit <<= 1;
    }
    return 0;
}

uint32_t Routing::lookup(const PkLookup& request) const {
    uint32_t answer = 0;
    if (session.exchange(PK_EVENT_LOOKUP, 0, request, answer) != PK_STATUS_OK)
        throw std::invalid_argument("Invalid key binding");
    return answer;
}
bool Routing::playerKey(Key key, uint32_t allowed, bool ring) const {
    const auto bit = command(key);
    return bit && lookup({PK_LOOKUP_PLAYER, 0, uint32_t(ring), bit, allowed, 0}) != 0;
}

const page_config::HomeButton* Routing::binding(const Face& face, const page_config::HomeBindings& layout,
                                                size_t index) const {
    if (index >= layout.buttons.size())
        return nullptr;
    const auto* changes = layout.findHome(face.homeScene.value_or(""));
    uint32_t shown = 0, overrides = 0;
    for (uint32_t i = 0; i < layout.buttons.size(); ++i) {
        if (face.onRing() && face.activeRing().ring[i] == equipmentKeys[i])
            shown |= 1u << i;
        if (changes && changes->ring.count(i))
            overrides |= 1u << i;
    }
    const auto scope = lookup({PK_LOOKUP_BINDING, 0, uint32_t(face.view == View::favorites),
                               static_cast<uint32_t>(index), shown, overrides});
    if (scope == PK_TARGET_FAVORITE) {
        const auto found = layout.favorites.find(index);
        return found == layout.favorites.end() ? nullptr : &found->second;
    }
    if (scope == PK_TARGET_SCENE && changes)
        return &changes->ring.at(index);
    if (scope == PK_TARGET_HOME)
        return &layout.buttons.at(index);
    return nullptr;
}

image_remote::Route Routing::handset(const Json& choice, const image_remote::Button& button, bool api,
                                     bool waitingForApp, bool busy) const {
    using namespace image_remote;
    const auto mode = choice.value("mode", "ip_only");
    const auto link = mode == "ip_only"    ? PK_LINK_IP_ONLY
                      : mode == "ir_only"  ? PK_LINK_IR_ONLY
                      : mode == "ip_first" ? PK_LINK_IP_FIRST
                                           : UINT32_MAX;
    const auto* assignments = choice.contains("ir") ? &choice.at("ir").at("commands") : nullptr;
    const uint32_t flags = (busy ? PK_OFFER_BUSY : 0u) | (api ? PK_OFFER_API : 0u) |
                           (button.action == Action::Unavailable ? PK_OFFER_DISABLED : 0u) |
                           (button.action == Action::Infrared ? PK_OFFER_EXPLICIT_IR : 0u) |
                           (permitsIr(button) ? PK_OFFER_PERMITS_IR : 0u) |
                           (assignments && assignments->contains(button.id) ? PK_OFFER_ASSIGNED : 0u) |
                           (waitingForApp ? PK_OFFER_WAITING_FOR_APP : 0u);
    const auto via = lookup({PK_LOOKUP_HANDSET, link, flags, 0, 0, 0});
    switch (via) {
    case PK_VIA_API:
        return {Transport::Api, {}};
    case PK_VIA_INFRARED:
        return {Transport::Infrared, assignments->at(button.id).get<std::string>()};
    case PK_VIA_DISABLED:
        return {Transport::None, "Key disabled"};
    case PK_VIA_REQUIRES_API:
        return {Transport::None, "Requires API"};
    case PK_VIA_MISSING:
        return {Transport::None, "No IR command"};
    case PK_VIA_NO_APP:
        return {Transport::None, "No app reported"};
    case PK_VIA_BUSY:
        return {Transport::None, "Room busy"};
    default:
        return {Transport::None, "API unavailable"};
    }
}
PkPermit Routing::permit(const PkPress& request, Millis now) {
    PkPermit answer{};
    if (session.exchange(PK_EVENT_PRESS, now, request, answer) != PK_STATUS_OK)
        throw std::invalid_argument("Invalid routing permit");
    return answer;
}
} // namespace live_room
