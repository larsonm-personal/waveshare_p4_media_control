#include "content_json.h"
#include "regions_json.h"
#include <nlohmann/json.hpp>
#include <puck_documents.hpp>
#include <string_view>
#include <stdexcept>
#include <type_traits>

namespace page_config {
namespace {
using Json = nlohmann::json;
using puck::ui::Readout;

// Only content belongs to this projection. In particular Home actions may
// carry private hardware assignments which must never enter a draft.
void checkContent(const Json& doc) {
    auto content = Json::object();
    for (const auto& [name, page] : doc.items()) {
        auto take = [&](const char* field) {
            if (page.contains(field))
                content[name][field] = page.at(field);
        };
        take("captions");
        take("readouts");
        if (name == "handsets")
            take("roles");
        if (name == "settings") {
            take("screen_seconds");
            take("sleep_minutes");
            take("list");
        }
    }
    puck::abi::Documents().check(content.dump(), PK_SECTION_CONTENT, false);
}

void readTimeouts(Json& page, const char* name, std::vector<int>& choices) {
    if (page.contains(name)) {
        page.at(name).get_to(choices);
        page.erase(name);
    }
}

void readBox(const Json& value, Readout& slot) {
    if (value == false)
        slot.width = 0;
    else
        slot = {value.at(0).get<int>(), value.at(1).get<int>(), value.at(2).get<int>()};
}

// Use the same field names for import and export. Consume known fields before checking button names.
struct Fields {
    explicit Fields(Json& source) : doc(source) {}
    Json& doc;
    Json* page{};

    void open(const char* name) { page = &doc[name]; }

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
            if constexpr (box)
                readBox(value, slot);
            else
                value.get_to(slot);
        }
    }
};

#include <puck_content.inc>
} // namespace

void readContent(Json& doc, puck::PageContent& layout) {
    checkContent(doc);
    visit(doc, layout);
    auto& picker = doc["handsets"];
    if (picker.contains("roles")) {
        const auto& roles = picker.at("roles");
        for (size_t i = 0; i < puck::handsetRoles.size(); ++i) {
            const char* name = puck::handsetRoles[i];
            if (!roles.contains(name))
                continue;
            const auto& role = roles.at(name);
            layout.handsets.roles[i] = {role.at("label").get<std::string>(),
                                        role.at("icon").get<std::string>()};
        }
        picker.erase("roles");
    }
    for (auto& page : doc) {
        if (page.is_object()) {
            page.erase("captions");
            page.erase("readouts");
        }
    }
    readViewer(doc["handset"], layout.handset);
    readList(doc["settings"], "pages.settings", layout.settings);
    readTimeouts(doc["settings"], "screen_seconds", layout.settings.screenSeconds);
    readTimeouts(doc["settings"], "sleep_minutes", layout.settings.sleepMinutes);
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
