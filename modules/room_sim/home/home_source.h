#pragma once
#include "scenes/scene_target.h"
#include <algorithm>

namespace sim {
// A player poll can complete after the receiver has switched away and back.
// Stamp it when the poll started, independently of the playback clock.
struct PlayerReport {
    puck::Scene source = puck::Scene::off;
    av::Millis stamp = 0;
    puck::Playback clock{};
    // Keep metadata with the poll that supplied its clock. A delayed report
    // must never put the previous input's title or formats on Home.
    std::string audio{}, video{}, title{};

    bool current(puck::Scene expected, const av::State& room, av::Millis now) const {
        return source != puck::Scene::off && source == expected && stamp >= room.input.since() &&
               stamp >= room.receiver.since() && stamp <= now && now - stamp < av::maxAge;
    }
};

// Keep app names, labels and app IDs out of status messages.
inline const char* tvIssue(const av::TvSource& source) {
    if (source.app)
        return "TV app active";
    return source.input.empty() ? "TV input unknown" : "TV input differs";
}

// Keep only the input-to-player mapping. A match never implies a preset.
class PlayerRoutes {
public:
    explicit PlayerRoutes(const SceneSet& room) {
        for (const auto& choice : room.targets) {
            const auto& input = choice.equipment.input;
            if (input.empty())
                continue;
            const auto name = key(input);
            const auto i = index(name);
            if (i == routes.size())
                routes.push_back({name, choice.playback});
            else if (routes[i].player != choice.playback)
                routes[i].player = puck::Scene::off;
            if (!choice.equipment.tvInput.empty())
                routes[i].ports.push_back(choice.equipment.tvInput);
        }
    }

    puck::Scene lookup(const std::string& input) const {
        const auto i = index(key(input));
        return i == routes.size() ? puck::Scene::off : routes[i].player;
    }

    // Explicit selections own their check. While following a shared
    // receiver input, require a match for one of its configured TV ports.
    bool acceptsTv(const std::string& input, const av::TvSource& source, const av::Target* selected) const {
        const auto observed = key(input);
        if (selected) {
            const bool sameInput = key(selected->input) == observed;
            if (!selected->tvInput.empty())
                return (selected->input.empty() || sameInput) && selected->tvInput == source.input;
            if (sameInput)
                return true;
        }
        const auto i = index(observed);
        if (i == routes.size())
            return true;
        const auto& ports = routes[i].ports;
        return ports.empty() || std::find(ports.begin(), ports.end(), source.input) != ports.end();
    }

    // A unique observed input can identify a scene. Shared inputs need
    // explicit confirmation, even if all presets use the same player.
    static std::string_view uniqueScene(const SceneSet& room, const std::string& input) {
        const auto observed = key(input);
        if (observed.empty())
            return {};
        std::string_view selected;
        for (const auto& target : room.targets) {
            if (observed != key(target.equipment.input))
                continue;
            if (!selected.empty())
                return {};
            selected = target.id;
        }
        return selected;
    }

    std::string next(const std::string& input) const {
        if (routes.empty())
            return {};
        const auto i = index(key(input));
        return routes[i + 1 < routes.size() ? i + 1 : 0].input;
    }

    static std::string key(const std::string& input) {
        if (auto id = denon::inputFromName(input))
            return denon::name(*id);
        return input;
    }

private:
    struct Route {
        std::string input;
        puck::Scene player{};
        std::vector<std::string> ports{};
    };
    std::size_t index(const std::string& input) const {
        const auto found = std::find_if(routes.begin(), routes.end(),
                                        [&input](const Route& route) { return route.input == input; });
        return static_cast<std::size_t>(found - routes.begin());
    }
    std::vector<Route> routes;
};
} // namespace sim
