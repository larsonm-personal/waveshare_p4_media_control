#pragma once
#include "puck.h"
#include <nlohmann/json.hpp>
#include <string>
#include <string_view>

namespace sim {
// A pipe read can split one report or deliver several at once. Timestamp
// each line at its first byte so a delayed newline cannot renew it.
class ReportReader {
public:
    template <class Consume> void feed(std::string_view bytes, puck::Millis now, Consume consume) {
        if (partial.empty())
            started = now;
        partial.append(bytes);
        for (auto end = partial.find('\n'); end != std::string::npos; end = partial.find('\n')) {
            consume(nlohmann::json::parse(partial.begin(), partial.begin() + end, nullptr, false), started);
            partial.erase(0, end + 1);
            started = now;
        }
    }

private:
    std::string partial;
    puck::Millis started = 0;
};

inline std::string reportText(const nlohmann::json& item, const char* key) {
    auto value = item.find(key);
    return value != item.end() && value->is_string() ? value->get<std::string>() : "";
}
} // namespace sim
