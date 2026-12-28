#pragma once
#include "signal_json.h"
#include <cstdint>
#include <map>
namespace sim {
// The native recorder and Webmin export use the same aliases for a whole session.
class DenonTraceEncoder {
public:
    std::string line(const std::optional<denon::Reading>& reading, uint64_t started, uint64_t at,
                     bool combined = false);

private:
    std::map<std::string, std::string> aliases;
};

inline std::string DenonTraceEncoder::line(const std::optional<denon::Reading>& reading, uint64_t started,
                                           uint64_t at, bool combined) {
    nlohmann::json event{{"at_ms", at}, {"read_ms", at - started}};
    if (combined)
        event["combined"] = true;
    if (!reading) {
        event["unavailable"] = true;
    } else {
        const auto& z = reading->zone;
        std::string input = z.input;
        if (!input.empty() && !denon::inputFromName(input)) {
            auto& alias = aliases[input];
            if (alias.empty())
                alias = "Input " + std::to_string(aliases.size());
            input = alias;
        }
        event["zone"] = {{"on", z.power == denon::Power::on},
                         {"input", input},
                         {"db", z.volumeDb},
                         {"muted", z.muted},
                         {"mode", z.listeningMode}};
        if (reading->signal && denon::canReadSignal(z))
            event["signal"] = signalFields(*reading->signal);
    }
    return event.dump(-1, ' ', false, nlohmann::json::error_handler_t::replace);
}

} // namespace sim
