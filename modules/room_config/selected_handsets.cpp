#include "scene_config.h"
#include <image_remote.h>
#include <puck_documents.hpp>
#include <ui/navigation.h>
#include <algorithm>
#include <stdexcept>

namespace sim {
namespace {
// Learned emitter destinations, device names and commands are never included
// in the public selection projection. Only the native owner can check them.
Json choices(const Json& selections) {
    if (!selections.is_object())
        throw std::invalid_argument("Expected an object");
    auto result = Json::object();
    for (const auto& [name, choice] : selections.items()) {
        if (!choice.is_object())
            throw std::invalid_argument("Expected an object");
        auto& copy = result[name] = Json::object();
        for (const auto& [key, field] : choice.items()) {
            if (key == "ir") {
                image_remote::validateIr(field);
                copy[key] = true;
            } else
                copy[key] = field;
        }
    }
    return result;
}
} // namespace

void validateRemoteSettings(const Json& doc) {
    if (doc.contains("remotes"))
        puck::abi::Documents().profile(choices(doc.at("remotes")));
    if (doc.contains("roku_ir")) {
        const auto& ir = doc.at("roku_ir");
        image_remote::validateIr(ir);
        for (const auto& entry : ir.at("commands").items()) {
            const auto matches = [&](const auto& button) { return entry.key() == button.command; };
            if (std::none_of(std::begin(puck::playerButtons), std::end(puck::playerButtons), matches))
                throw std::runtime_error("Unknown Roku navigation key: " + entry.key());
        }
    }
}

std::vector<bool> bindHandset(Json& document, const std::string& role, const Json& choice, bool preview) {
    using namespace image_remote;
    const auto approved = choices({{role, choice}});
    // The portable authoring library checks the source and converts protocol
    // commands. It also validates all hidden buttons before any override.
    // The caller owns a disposable candidate. Avoid a second full copy on the dial.
    auto& resolved = document;
    resolveProfile(resolved, preview ? BindingView::Preview : BindingView::Install);
    const auto decisions = puck::abi::Documents().profileMap(approved, role, resolved, buttonTags);
    auto& buttons = resolved.at("buttons");
    if (choice.contains("ir")) {
        for (const auto& [id, unused] : choice.at("ir").at("commands").items()) {
            if (std::none_of(buttons.begin(), buttons.end(),
                             [&](const auto& item) { return item.at("id") == id; }))
                throw std::invalid_argument("Unknown button " + id + " on " +
                                            resolved.at("id").get<std::string>());
        }
    }
    std::vector<bool> hidden;
    hidden.reserve(decisions.size());
    for (size_t i = 0; i < decisions.size(); ++i) {
        auto& button = buttons.at(i);
        if (decisions[i] & PK_KEY_CHANGE_OVERRIDDEN)
            replaceBinding(button, choice.at("overrides").at(button.at("id").get_ref<const std::string&>()));
        hidden.push_back((decisions[i] & PK_KEY_CHANGE_HIDDEN) != 0);
    }
    return hidden;
}
} // namespace sim
