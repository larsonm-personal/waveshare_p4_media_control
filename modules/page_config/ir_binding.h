#pragma once
#include <string>
#include <variant>
#include <vector>

namespace ir_button {
struct CatalogKey {
    std::string revision, profile, button;
};

struct Signal {
    int carrierHz{};
    std::vector<int> timingsUs;
};

struct Button {
    std::string label;
    std::variant<CatalogKey, Signal> source;
};

inline std::string catalogReference(const Button& button) {
    if (const auto key = std::get_if<CatalogKey>(&button.source))
        return "OpenInfrared " + key->revision.substr(0, 8) + "  /  " + key->profile + "  /  " + key->button;
    return {};
}
} // namespace ir_button
