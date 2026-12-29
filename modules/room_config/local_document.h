#pragma once
#include <nlohmann/json.hpp>
#include <istream>
#include <set>
#include <stdexcept>
#include <vector>

// These inputs can contain protected accounts, credentials, captured IR
// and simulator-only fields. Parse them in the native owner. The public
// compiler sees only explicit projections from the resulting object.
namespace local_document {
inline nlohmann::json read(std::istream& input, bool comments = false) {
    using Json = nlohmann::json;
    using Event = Json::parse_event_t;
    std::vector<std::set<std::string>> keys;
    return Json::parse(
        input,
        [&](int depth, Event event, Json& value) {
            if (depth > 16)
                throw std::runtime_error("Settings nested too deeply.");
            if (event == Event::object_start)
                keys.emplace_back();
            if (event == Event::key && !keys.back().insert(value.get<std::string>()).second)
                throw std::runtime_error("Duplicate JSON key in settings.");
            if (event == Event::object_end)
                keys.pop_back();
            return true;
        },
        true, comments);
}
} // namespace local_document
