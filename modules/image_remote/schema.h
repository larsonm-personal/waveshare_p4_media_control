#pragma once
#include "image_remote.h"
#include "remote_id.h"
#include <nlohmann/json.hpp>
#include <algorithm>
#include <stdexcept>
#include <string_view>

namespace image_remote::schema {
using Json = nlohmann::json;
using std::string;
using Names = std::initializer_list<std::string_view>;

inline void require(bool condition, const string& why) {
    if (!condition)
        throw std::runtime_error(why);
}

inline bool oneOf(const string& value, Names choices) {
    return std::find(choices.begin(), choices.end(), value) != choices.end();
}

inline void fields(const Json& obj, Names names) {
    require(obj.is_object(), "Expected an object");
    for (auto it = obj.begin(); it != obj.end(); ++it)
        require(oneOf(it.key(), names), "Unknown remote field: " + it.key());
}

inline int integer(const Json& value, int low, int high) {
    require(value.is_number_integer() && value >= low && value <= high,
            "Invalid remote dimension, coordinate or version");
    return value.get<int>();
}

inline string text(const Json& obj, const char* key) {
    const auto& s = obj.at(key).get_ref<const string&>();
    require(s.size() <= 160 && s.find_first_not_of(' ') != string::npos &&
                std::none_of(s.begin(), s.end(), [](unsigned char c) { return c < 32 || c == 127; }),
            string("Invalid remote text: ") + key);
    return s;
}

inline string identifier(const string& s) {
    require(validId(s), "Invalid remote ID: " + s);
    return s;
}

inline Device device(const string& name) {
    if (name == "receiver")
        return Device::Receiver;
    if (name == "tv")
        return Device::Tv;
    if (name == "disc")
        return Device::Disc;
    if (name == "shield")
        return Device::Shield;
    throw std::runtime_error("Unknown device: " + name);
}

// Protocol IDs are data. Only a known command can become a typed action.
void checkProtocols(const Json& doc, Device target);
Json ipAction(Device target, const Json& ip);
void checkCatalogKey(const Json& ir);
void checkTags(const Json& tags);
void readBinding(const Json& obj, Device target, Button& b);
} // namespace image_remote::schema
