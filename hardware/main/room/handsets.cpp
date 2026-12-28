#include "settings.h"
#include "usb/handsets.h"
#include <remote_store.h>
#include <scene_config.h>
#include <image_remote.h>
#include <mbedtls/base64.h>
#include <algorithm>
#include <string_view>

namespace live_room {
namespace {
using namespace maintenance::drive;
const std::string prefix = "remotes/";
const std::string suffix = "/profile.jsonc";
Json selection(const Json& wheel) {
    return {{"remotes", wheel.value("remotes", Json::object())},
            {"roku_ir", wheel.value("roku_ir", Json{})},
            {"remote_min_button_px", wheel.at("display").at("remote_min_button_px")}};
}
std::string picture(std::string_view svg) {
    constexpr auto uri = "data:image/svg+xml;base64,";
    std::string data(4 * ((svg.size() + 2) / 3) + 1, 0);
    size_t n{};
    if (mbedtls_base64_encode(reinterpret_cast<unsigned char*>(data.data()), data.size(), &n,
                              reinterpret_cast<const unsigned char*>(svg.data()), svg.size()))
        throw std::runtime_error("Remote image unavailable");
    data.resize(n);
    return uri + data;
}

// The editor previews any tag combination from the one validated drawing.
Json preview(const std::string& id, std::string profile, std::string svg) {
    Json doc;
    if (const auto* error = checkHandset(std::move(profile), svg, doc))
        throw std::runtime_error(error);
    if (doc.at("id") != id)
        throw std::runtime_error("Handset folder does not match");
    image_remote::describeBindings(doc);
    prepareHandsetArtwork(doc, svg, Json::array());
    doc["picture"] = picture(svg);
    return doc;
}
} // namespace
Json Settings::drawings() const {
    Json profiles = Json::object();
    for (const auto& item : wheel.at("remotes").items()) {
        const auto data =
            remote_store::inflateRecord(remote_store::record(item.key(), storage.handsetBank()));
        const auto size = remote_store::word(data, 0);
        auto doc = Json::parse(data.substr(4, size));
        auto buttons = Json::array();
        for (const auto& key : doc.at("buttons"))
            buttons.push_back({{"label", key.at("label")}, {"polygon", key.at("polygon")}});
        profiles[item.key()] = {{"name", doc.at("name")},
                                {"image", doc.at("image")},
                                {"buttons", std::move(buttons)},
                                {"picture", picture(std::string_view(data).substr(4 + size))}};
    }
    return {{"revision", revision}, {"profiles", std::move(profiles)}};
}

Json Settings::remoteMenu() const {
    auto profiles = Json::array();
    for (const auto& [name, bytes] : media.files) {
        if (!name.starts_with(prefix) || !name.ends_with(suffix))
            continue;
        const auto id = name.substr(prefix.size(), name.size() - prefix.size() - suffix.size());
        try {
            profiles.push_back(preview(id, bytes, media.files.at(prefix + id + "/face.svg")));
        } catch (const std::exception&) {
            // An incomplete edit can still be repaired from the factory pair.
        }
    }
    auto originals = Json::object();
    factoryHandsets([&](const std::string& id, std::string profile, std::string svg) {
        const auto map = media.files.find(prefix + id + suffix);
        const auto face = media.files.find(prefix + id + "/face.svg");
        if (map == media.files.end() || face == media.files.end() || map->second != profile ||
            face->second != svg)
            originals[id] = {{"version", revision},
                             {"profile", preview(id, std::move(profile), std::move(svg))}};
    });
    return {{"selected", selection(wheel)},
            {"defaults", selection(sim::factorySettings())},
            {"originals", std::move(originals)},
            {"profiles", std::move(profiles)}};
}

bool Settings::editRemotes(const Json& form) {
    if (form.at("previous") != selection(wheel))
        return false;
    const auto& selected = form.at("selected");
    const auto& remotes = selected.at("remotes");
    if (!remotes.is_object() || selected.size() != 3)
        throw std::invalid_argument("Bad selection");
    auto next = wheel;
    next["remotes"] = remotes;
    next["display"]["remote_min_button_px"] = selected.at("remote_min_button_px");
    if (selected.at("roku_ir").is_null())
        next.erase("roku_ir");
    else
        next["roku_ir"] = selected.at("roku_ir");
    Files replacements;
    const auto repairs = form.value("restore", Json::object());
    if (!repairs.is_object())
        return false;
    if (!repairs.empty()) {
        // A USB remount or an edited pair changes the revision. A stale
        // preview cannot overwrite files that the user has not reviewed.
        factoryHandsets([&](const std::string& id, std::string profile, std::string svg) {
            if (!repairs.contains(id) || repairs.at(id) != revision)
                return;
            if (std::none_of(remotes.begin(), remotes.end(),
                             [&](const Json& r) { return r.at("profile") == id; }))
                return;
            replacements[prefix + id + suffix] = std::move(profile);
            replacements[prefix + id + "/face.svg"] = std::move(svg);
        });
        if (replacements.size() != 2 * repairs.size())
            return false;
    }
    apply(std::move(next), replacements);
    return true;
}
} // namespace live_room
