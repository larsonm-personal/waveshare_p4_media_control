#include "content_json.h"
#include "regions_json.h"
#include <nlohmann/json.hpp>
#include <algorithm>
#include <stdexcept>
#include <type_traits>

namespace page_config {
namespace {
using Json = nlohmann::json;
using puck::ui::Readout;

void readTimeouts(Json& page, const char* name, std::vector<int>& choices, int maximum) {
    if (!page.contains(name))
        return;
    const auto& values = page.at(name);
    const std::string path = std::string("pages.settings.") + name;
    if (!values.is_array() || values.empty())
        throw std::runtime_error("Expected a nonempty list at " + path);
    choices.clear();
    for (const auto& value : values) {
        const int previous = choices.empty() ? 0 : choices.back();
        if (!value.is_number_integer() || value <= previous || value > maximum)
            throw std::runtime_error("Use increasing whole numbers from 1 to " + std::to_string(maximum) +
                                     " at " + path + "[" + std::to_string(choices.size()) + "]");
        choices.push_back(value.get<int>());
    }
    page.erase(name);
}

void readBox(const Json& value, Readout& slot, const std::string& path) {
    if (value == false) {
        slot.width = 0;
        return;
    }
    using puck::ui::radius;
    if (!value.is_array() || value.size() != 3 || !std::all_of(value.begin(), value.end(), [](const Json& v) {
            return v.is_number_integer() && v >= -radius && v <= 2 * radius;
        }))
        throw std::runtime_error("Use [x, y, width] or false at " + path);
    slot = {value[0].get<int>(), value[1].get<int>(), value[2].get<int>()};
    const auto [x, y, width] = slot;
    if (width < 16 || 2 * std::abs(x) + width > 2 * radius || x * x + y * y >= radius * radius)
        throw std::runtime_error("Readout outside dial at " + path);
}

// Use the same field names for import and export. Consume known fields before checking button names.
struct Fields {
    explicit Fields(Json& source) : doc(source) {}
    Json& doc;
    Json* page{};
    std::string path;

    void open(const char* name) {
        page = &doc[name];
        path = std::string("pages.") + name;
    }

    template <class Slot> void field(const char* name, Slot& slot) {
        constexpr bool box = std::is_same_v<std::remove_const_t<Slot>, Readout>;
        const char* group = box ? "readouts" : "captions";
        if constexpr (std::is_const_v<Slot>) {
            auto& value = (*page)[group][name];
            if constexpr (box)
                value = slot.width ? Json{slot.x, slot.y, slot.width} : Json(false);
            else
                value = slot;
        } else {
            if (!page->contains(group))
                return;
            auto& fields = page->at(group);
            if (!fields.contains(name))
                return;
            const auto& value = fields.at(name);
            const auto key = path + "." + group + "." + name;
            if constexpr (box)
                readBox(value, slot, key);
            else
                slot = caption(value, key);
            fields.erase(name);
        }
    }
};

template <class Content> void visit(Json& doc, Content& layout) {
    Fields f(doc);
    auto level = [&](auto& page) {
        f.field("source", page.source);
        f.field("volume", page.volume);
        f.field("muted", page.muted);
    };
    auto progress = [&](auto& page) {
        f.field("progress", page.progress);
        f.field("percent", page.percent);
        f.field("time", page.time);
    };
    auto receiver = [&](auto& page) {
        level(page);
        progress(page);
        f.field("audio", page.audio);
        f.field("detail", page.detail);
        f.field("notice", page.notice);
        f.field("video", page.video);
        f.field("badge", page.badge);
        f.field("status", page.status);
    };

    f.open("home");
    auto& h = layout.home;
    level(h);
    progress(h);
    f.field("audio", h.audio);
    f.field("video", h.video);
    f.field("notice", h.notice);
    f.field("play", h.play);
    f.field("pause", h.pause);

    f.open("favorites");
    auto& favorites = layout.favorites;
    f.field("heading", favorites.heading);
    f.field("notice", favorites.notice);
    f.field("title", favorites.title);
    f.field("back", favorites.back);

    f.open("playback");
    auto& p = layout.playback;
    f.field("observer", p.observer);
    f.field("source", p.source);
    f.field("percent", p.percent);
    f.field("time", p.time);
    f.field("detail", p.detail);
    f.field("audio", p.audio);
    f.field("video", p.video);
    f.field("badge", p.badge);
    f.field("status", p.status);
    f.field("unavailable", p.unavailable);

    f.open("receiver");
    receiver(layout.receiver);
    f.open("observer");
    receiver(layout.observer);
    f.field("observer", layout.observer.observer);
    f.field("format", layout.observer.format);
    f.field("header", layout.observer.header);
    f.field("mode", layout.observer.mode);
    f.open("remote");
    f.field("heading", layout.remote.heading);
    f.field("source", layout.remote.source);
    f.field("notice", layout.remote.notice);
    f.field("title", layout.remote.title);
    f.open("step");
    level(layout.step);
    f.field("audio", layout.step.audio);
    f.field("detail", layout.step.detail);
    f.field("zone", layout.step.zone);
    f.field("status", layout.step.status);

    f.open("handset");
    f.field("back", layout.handset.back);
    f.field("title", layout.handset.title);
    f.open("handsets");
    f.field("back", layout.handsets.back);
    f.field("missing", layout.handsets.missing);

    f.open("network");
    auto& n = layout.network;
    f.field("heading", n.heading);
    f.field("wifi", n.wifi);
    f.field("signal", n.signal);
    f.field("checking", n.checking);
    f.field("ssid", n.ssid);
    f.field("ip", n.ip);
    f.field("top_rule", n.top_rule);
    f.field("off", n.off);
    f.field("hint", n.hint);
    f.field("instructions", n.instructions);
    f.field("webmin", n.webmin);
    f.field("login", n.login);
    f.field("bottom_rule", n.bottom_rule);
    f.field("build", n.build);
    f.field("title", n.title);
    f.field("wireless", n.wireless);
    f.field("waiting", n.waiting);
    f.field("disconnected", n.disconnected);
    f.field("address", n.address);
    f.field("no_address", n.no_address);
    f.field("disabled", n.disabled);
    f.field("open", n.open);
    f.field("sign_in", n.sign_in);
    f.field("back", n.back);

    f.open("settings");
    auto& s = layout.settings;
    f.field("screen", s.screen);
    f.field("sleep", s.sleep);
    f.field("playback", s.playback);
    f.field("volume", s.volume);
    f.field("audio", s.audio);
    f.field("video", s.video);
    f.field("pairing", s.pairing);
    f.field("network", s.network);
    f.field("shortcuts", s.shortcuts);
    f.field("switches", s.switches);
    f.field("ir", s.ir);
    f.field("browse", s.browse);
    f.field("save", s.save);
    f.field("restore", s.restore);
}
} // namespace

void readContent(Json& doc, puck::PageContent& layout) {
    visit(doc, layout);
    auto& picker = doc["handsets"];
    if (picker.contains("roles")) {
        const auto& roles = picker.at("roles");
        if (!roles.is_object())
            throw std::runtime_error("Expected an object at pages.handsets.roles");
        for (const auto& [name, role] : roles.items()) {
            const auto& names = puck::handsetRoles;
            const auto it = std::find(names.begin(), names.end(), name);
            const auto path = "pages.handsets.roles." + name;
            if (it == names.end() || role.size() != 2 || !role.contains("label") || !role.contains("icon"))
                throw std::runtime_error("Expected a handset label and icon at " + path);
            const auto& icon = role.at("icon");
            if (icon != "volume" && icon != "image" && icon != "video" && icon != "play")
                throw std::runtime_error("Unknown icon at " + path + ".icon");
            layout.handsets.roles[it - names.begin()] = {caption(role.at("label"), path + ".label"),
                                                         icon.get<std::string>()};
        }
        picker.erase("roles");
    }
    for (auto& [name, page] : doc.items()) {
        for (const char* group : {"captions", "readouts"}) {
            if (!page.contains(group))
                continue;
            if (page.at(group) != Json::object())
                throw std::runtime_error("Unexpected field at pages." + name + "." + group);
            page.erase(group);
        }
    }
    readViewer(doc["handset"], layout.handset);
    readList(doc["settings"], "pages.settings", layout.settings);
    readTimeouts(doc["settings"], "screen_seconds", layout.settings.screenSeconds, 3600);
    readTimeouts(doc["settings"], "sleep_minutes", layout.settings.sleepMinutes, 1440);
}

void writeContent(Json& doc, const puck::PageContent& content) {
    visit(doc, content);
    for (size_t i = 0; i < puck::handsetRoles.size(); ++i) {
        const auto& role = content.handsets.roles[i];
        doc["handsets"]["roles"][puck::handsetRoles[i]] = {{"label", role.label}, {"icon", role.icon}};
    }
    doc["handset"]["regions"] = writeViewer(content.handset);
    doc["settings"]["list"] = writeList(content.settings);
    doc["settings"]["screen_seconds"] = content.settings.screenSeconds;
    doc["settings"]["sleep_minutes"] = content.settings.sleepMinutes;
    for (size_t i = 0; i < content.menus.size(); ++i)
        doc.at("menus").at(i)["list"] = writeList(content.menus[i]);
}
} // namespace page_config
