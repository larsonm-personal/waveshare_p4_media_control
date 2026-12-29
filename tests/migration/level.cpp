// Replay through the real live dial boundary with a synthetic receiver and clock.
#include <volume_control.h>
#include <nlohmann/json.hpp>
#include <fstream>
#include <iostream>
#include <sstream>

namespace {
using Json = nlohmann::json;

std::string effect(const Json& out, std::optional<double> ceiling) {
    if (!out.contains("action"))
        return "-";
    const auto& a = out.at("action");
    const auto& key = a.at("key");
    if (a.at("device") != "denon")
        return "wrong-device";
    if (key == "level_read")
        return "read";
    if (!ceiling || a.at("ceiling_db") != *ceiling)
        return "wrong-limit";
    if (key == "mute")
        return a.at("muted").get<bool>() ? "mute:1" : "mute:0";
    if (key == "volume") {
        const double value = a.at("db").get<double>() * 2;
        if (value >= -160 && value <= 36 && value == int(value))
            return "set:" + std::to_string(int(value));
    }
    return "unexpected";
}

std::string reason(const std::string& message) {
    for (const auto& pair : std::initializer_list<std::pair<const char*, const char*>>{
             {"Denon confirmed", "confirmed"},
             {"Denon reply lost", "uncertain"},
             {"Denon changed or unavailable", "blocked"},
             {"Denon input changed", "source"},
             {"changed elsewhere", "external"},
             {"Denon readback retry 1", "retry1"},
             {"Denon readback retry 2", "retry2"},
             {"Denon level unchanged", "unchanged"},
             {"confirmation timed out", "expired"},
             {"Denon volume limit", "limit"},
             {"Check Denon input", "unavailable"},
             {"Set volume_ceiling_db", "limit_missing"}}) {
        if (message.find(pair.first) != std::string::npos)
            return pair.second;
    }
    return message.empty() ? "-" : message;
}

bool run(const char* path, puck::Millis origin) {
    std::ifstream cases(path);
    std::string line, previous;
    std::optional<puck::abi::Session> session;
    std::optional<live_room::VolumeControl> policy;
    unsigned rows = 0;
    while (std::getline(cases, line)) {
        if (line.empty() || line.front() == '#')
            continue;
        std::istringstream input(line);
        std::string name, event, source, limit, expected, why, extra;
        int steps, level;
        bool muted;
        puck::Millis at;
        if (!(input >> name >> at >> event >> steps >> level >> muted >> source >> limit >> expected >>
              why) ||
            input >> extra) {
            std::cerr << "Invalid row: " << line << '\n';
            return false;
        }
        if (previous != name)
            policy.emplace(session.emplace());
        previous = name;
        std::optional<double> ceiling;
        if (limit != "-")
            ceiling = std::stoi(limit) / 2.0;
        denon::Reading seen{{denon::Power::on, source, level / 2.0, muted, "Stereo"}, {}};
        auto data = Json::object(), out = Json::object();
        if (event == "turn" || event == "mute")
            out["action"] = {{"device", "denon"}, {"key", event}, {"steps", steps}};
        else if (event != "poll")
            data["level_result"] = event;
        std::string message;
        puck::OutputLog log([&](const auto& text) { message = text; });
        policy->handle(data, out, source == "-" ? nullptr : &seen, ceiling, origin + at, log);
        const bool stop = why != "-" && why != "confirmed" && why != "retry1" && why != "retry2";
        if (effect(out, ceiling) != expected || reason(message) != why ||
            out.value("stop_turns", false) != stop) {
            std::cerr << line << " got " << out << " " << message << '\n';
            return false;
        }
        ++rows;
    }
    std::cout << rows << " level events at " << origin << " ms\n";
    return cases.eof() && rows != 0;
}
} // namespace

int main(int argc, char** argv) {
    return argc == 2 && run(argv[1], 0) && run(argv[1], 5000000000ULL) ? 0 : 1;
}
