#include "page_config.h"
#include "action_json.h"
#include "regions_json.h"
#include "content_json.h"
#include "equipment_json.h"
#include "shortcut_json.h"
#include <puck_documents.hpp>
#include <utility>
#include "home_actions.h"
#include <iterator>
#include <algorithm>
#include <stdexcept>
#include <string>
#include <nlohmann/json.hpp>

namespace page_config {
namespace {
using Json = nlohmann::json;
using puck::Key;

enum class Mode { read, write, choices };
enum class Site { simple, home, scene };
struct Slot {
    const char* page;
    const char* name;
    Key& key;
    Site site;
    size_t index;
};

#include <puck_controls.inc>

void emitSlot(Json& doc, const Definition& pages, const Slot& field) {
    auto& value = doc[field.page][field.name];
    if (field.site == Site::scene && !pages.tileIds.at(field.index).empty())
        value = sceneAction(pages.tileIds.at(field.index));
    else if (field.site == Site::home && !std::holds_alternative<Key>(pages.buttons.at(field.index)))
        value = writeBinding(pages.buttons.at(field.index));
    else
        value = writeKey(field.key);
}

void readSlot(Json& doc, Definition& pages, const Slot& field, Actions& actions) {
    auto& page = doc.at(field.page);
    const auto path = std::string("pages.") + field.page;
    if (!page.is_object())
        throw std::runtime_error("Expected an object at " + path);
    if (!page.contains(field.name))
        return;
    const auto location = path + "." + field.name;
    const auto& value = page.at(field.name);
    const auto site = field.site == Site::home    ? PK_SITE_RING
                      : field.site == Site::scene ? PK_SITE_SCENE
                                                  : PK_SITE_SIMPLE;
    actions.add(value, location, site, [&pages, field](HomeButton binding) {
        if (field.site == Site::home)
            pages.bind(field.index, std::move(binding));
        else if (auto* link = std::get_if<SceneLink>(&binding)) {
            pages.tileIds.at(field.index) = std::move(link->id);
            field.key = link->key;
        } else
            field.key = std::get<Key>(binding);
    });
    page.erase(field.name);
}

void options(Json& doc, const Slots& fields, const SceneIds& ids) {
    auto options = puck::abi::Documents().controls(nullptr, true);
    size_t i = 0;
    for (const auto& field : fields) {
        auto& out = doc[field.page][field.name];
        for (const auto& key : options.at("keys").at(i++))
            out.push_back(writeKey(key.get<Key>()));
        if (field.site == Site::home || field.site == Site::scene)
            for (const auto& id : ids)
                out.push_back(sceneAction(id));
        if (field.site == Site::home)
            equipment_button::appendChoices(out);
    }
    for (const auto* name : {"rows", "sections"})
        for (const auto& key : options.at(name))
            doc["settings"][name].push_back(writeKey(key.get<Key>()));
    doc["keypad"]["keyboard"] = std::move(options.at("keyboard"));
    doc["menus"] = std::move(options.at("menus"));
    doc["playback"]["buttons"] = Json::array();
}

template <class Array>
void order(Json& settings, const char* name, Array& dest, Json& input, Mode mode, Actions& actions) {
    if (mode == Mode::write) {
        for (auto key : dest)
            if (key != Key::none)
                settings[name].push_back(writeKey(key));
        return;
    }
    if (!settings.contains(name))
        return;
    const auto& entries = settings.at(name);
    auto& keys = input[name] = Json::array();
    if (entries.is_array() && entries.size() <= dest.size()) {
        dest.fill(Key::none);
        for (size_t i = 0; i < entries.size(); ++i) {
            const auto path = std::string("pages.settings.") + name + "[" + std::to_string(i) + "]";
            actions.add(entries.at(i), path, PK_SITE_SIMPLE, [&dest, &keys, i](HomeButton binding) {
                dest[i] = std::get<Key>(binding);
                keys.push_back(dest[i]);
            });
        }
    }
    settings.erase(name);
}

void writeMenus(Json& doc, const puck::MenuTemplates& menus) {
    for (size_t i = 0; i < menus.size(); ++i) {
        const auto& menu = menus[i];
        doc["menus"].push_back({{"source", puck::menuNames[i]},
                                {"row", menu.select ? "menu.select" : "none"},
                                {"back", menu.back == Key::back ? "menu.back" : "menu.close"}});
    }
}

void readSceneHomes(const Json& entries, Definition& pages, const SceneIds& ids, Actions& actions) {
    if (!entries.is_object())
        throw std::runtime_error("Expected an object at pages.home.by_scene");
    for (const auto& [id, fields] : entries.items()) {
        const auto path = "pages.home.by_scene." + id;
        if (std::find(ids.begin(), ids.end(), id) == ids.end())
            throw std::runtime_error("Unknown scene at " + path);
        if (!fields.is_object())
            throw std::runtime_error("Expected Home actions at " + path);
        auto& changes = pages.byScene[id];
        for (const auto& [name, value] : fields.items()) {
            const auto location = path + "." + name;
            if (name == "center" || name == "full_remote")
                actions.add(value, location, PK_SITE_SIMPLE,
                            [&changes, center = name == "center"](HomeButton binding) {
                                (center ? changes.center : changes.fullRemote) = std::get<Key>(binding);
                            });
            else {
                const auto it = std::find(homeSlots.begin(), homeSlots.end(), name);
                if (it == homeSlots.end())
                    throw std::runtime_error("Unknown Home position at " + location);
                actions.add(value, location, PK_SITE_RING,
                            [&changes, slot = it - homeSlots.begin()](HomeButton binding) {
                                changes.ring.emplace(slot, std::move(binding));
                            });
            }
        }
    }
}

void writeSceneHomes(Json& home, const Definition& pages) {
    for (const auto& [id, changes] : pages.byScene) {
        auto& fields = home["by_scene"][id] = Json::object();
        for (const auto& [slot, binding] : changes.ring)
            fields[homeSlots[slot]] = writeBinding(binding);
        if (changes.center)
            fields["center"] = writeKey(*changes.center);
        if (changes.fullRemote)
            fields["full_remote"] = writeKey(*changes.fullRemote);
    }
}

void bindFavorites(Json& page, Definition& pages, Mode mode, Actions& actions) {
    auto& ring = pages.bindings.favorites;
    // The editor reuses Home's ring choices, excluding the link back to this page.
    if (mode == Mode::read && !page.is_object())
        throw std::runtime_error("Expected an object at pages.favorites");
    for (size_t i = 0; i < homeSlots.size(); ++i) {
        const auto* name = homeSlots[i];
        if (mode == Mode::write) {
            const auto item = pages.favorites.find(i);
            page[name] = item == pages.favorites.end() ? writeKey(ring.ring[i]) : writeBinding(item->second);
        } else if (mode == Mode::read && page.contains(name)) {
            const auto path = std::string("pages.favorites.") + name;
            const auto& value = page.at(name);
            actions.add(value, path, PK_SITE_FAVORITE, [&ring, &pages, i](HomeButton binding) {
                setHomeAction(ring, i, binding);
                if (!std::holds_alternative<Key>(binding))
                    pages.favorites.emplace(i, std::move(binding));
            });
            page.erase(name);
        }
    }
}

void bindPages(Json& doc, Definition& pages, Mode mode, const SceneIds& ids = {},
               puck::PageContent* layout = nullptr) {
    const auto fields = slots(pages);
    if (mode == Mode::choices) {
        options(doc, fields, ids);
        return;
    }
    Actions actions(ids);
    if (mode == Mode::read) {
        auto& home = doc.at("home");
        if (home.contains("by_scene")) {
            readSceneHomes(home.at("by_scene"), pages, ids, actions);
            home.erase("by_scene");
        }
    }
    bindFavorites(doc["favorites"], pages, mode, actions);
    Json request = Json::object();
    for (const auto& field : fields) {
        if (mode == Mode::write)
            emitSlot(doc, pages, field);
        else
            readSlot(doc, pages, field, actions);
    }
    auto& settings = pages.bindings.settings;
    order(doc.at("settings"), "rows", settings.rows, request, mode, actions);
    order(doc.at("settings"), "sections", settings.sections, request, mode, actions);
    if (mode == Mode::write) {
        doc["keypad"]["keyboard"] = pages.bindings.followPlayer ? "follow player" : "off";
        writeMenus(doc, pages.bindings.menus);
        doc["playback"]["buttons"] = Json::array();
        return;
    }
    actions.finish();
    for (const auto& field : fields)
        request["keys"].push_back(field.key);
    if (!layout)
        throw std::logic_error("Missing page content");
    auto& pad = doc.at("keypad");
    if (pad.contains("keyboard")) {
        request["keyboard"] = std::move(pad.at("keyboard"));
        pad.erase("keyboard");
    }
    const auto& playback = doc.at("playback");
    if (playback != Json::object() && playback != Json{{"buttons", Json::array()}})
        throw std::runtime_error("Expected no controls at pages.playback.buttons");
    for (const auto& [name, page] : doc.items()) {
        if (name != "menus" && name != "playback" && !page.empty())
            throw std::runtime_error("Unknown button position in pages." + name);
    }
    for (const auto& [id, changes] : pages.byScene) {
        if (changes.center)
            request["overrides"][id]["center"] = *changes.center;
        if (changes.fullRemote)
            request["overrides"][id]["full_remote"] = *changes.fullRemote;
    }
    auto& menus = request["menus"] = std::move(doc.at("menus"));
    const auto checked = puck::abi::Documents().controls(request);
    pages.bindings.followPlayer = checked.at("follow").get<bool>();
    size_t row = 0;
    Json changes{{"menus", Json::array()}};
    for (const auto& menu : checked.at("menus")) {
        const auto index = menu.at(0).get<size_t>();
        const auto path = "pages.menus[" + std::to_string(row) + "]";
        readList(menus.at(row++), path, layout->menus.at(index));
        changes["menus"].push_back(index);
        pages.bindings.menus.at(index) = {menu.at(1).get<bool>(), menu.at(2).get<Key>()};
    }
    for (const auto& [id, overrides] : pages.byScene) {
        auto home = pages.bindings.home;
        for (const auto& [slot, binding] : overrides.ring)
            setHomeAction(home, slot, binding);
        changes["overrides"][id] = home.ring;
    }
    puck::abi::Documents().geometry(changes, shapeWords(pages.bindings, *layout));
}
} // namespace

void Definition::bind(size_t slot, HomeButton button) {
    setHomeAction(bindings.home, slot, button);
    buttons[slot] = std::move(button);
}

Definition read(const Json& pages, const SceneIds& ids) {
    if (!pages.is_object())
        throw std::runtime_error("Expected an object at pages");
    Json doc;
    for (const auto* name : {"home", "favorites", "handsets", "handset", "scenes", "keypad", "settings",
                             "network", "remote", "receiver", "step", "observer", "playback"})
        doc[name] = Json::object();
    doc["menus"] = Json::array();
    Definition result;
    for (const auto& [name, value] : pages.items()) {
        if (name == "shortcuts") {
            result.shortcuts = readShortcuts(value, ids);
            continue;
        }
        if (!doc.contains(name))
            throw std::runtime_error("Unknown page in pages");
        if (name == "favorites" && !value.contains("center"))
            throw std::runtime_error("Keep page.back at pages.favorites.center");
        if (name == "handset" && (!value.contains("left") || !value.contains("right")))
            throw std::runtime_error("Keep both controls at pages.handset");
        doc[name] = value;
    }
    auto layout = std::make_shared<puck::PageContent>();
    readContent(doc, *layout);
    auto regions = takeRegions(doc);
    auto& keypad = doc.at("keypad");
    // Existing on-device files use compact player names in the keypad corners.
    for (const auto* slot : {"top_left", "top_right", "bottom_left", "bottom_right"}) {
        if (keypad.contains(slot) && (keypad.at(slot) == "home" || keypad.at(slot) == "back"))
            keypad[slot] = writeKey(keypad[slot] == "home" ? Key::navHome : Key::navBack);
    }
    readRegions(std::move(regions), result.bindings);
    bindPages(doc, result, Mode::read, ids, layout.get());
    result.bindings.layout = std::move(layout);
    return result;
}

std::string homeLabel(const Definition& pages, size_t slot) {
    const auto& button = pages.buttons.at(slot);
    if (const auto* ir = std::get_if<ir_button::Button>(&button))
        return "IR " + ir->label;
    if (const auto* equipment = std::get_if<equipment_button::Button>(&button))
        return equipment->caption();
    if (const auto* link = std::get_if<SceneLink>(&button))
        return "Scene " + link->id;
    if (const auto* press = std::get_if<HandsetPress>(&button))
        return press->role + " / " + press->button;
    const auto key = pages.bindings.home.ring[slot];
    if (const auto* title = actionTitle(key))
        return title;
    return actionText(key);
}

Json write(const Definition& pages) {
    auto copy = pages;
    Json doc;
    bindPages(doc, copy, Mode::write);
    writeSceneHomes(doc["home"], pages);
    writeRegions(doc, pages.bindings);
    writeContent(doc, pages.bindings.content());
    doc["shortcuts"] = writeShortcuts(pages.shortcuts);
    return doc;
}

Json choices(const SceneIds& ids) {
    Definition defaults;
    Json result;
    bindPages(result, defaults, Mode::choices, ids);
    return result;
}
} // namespace page_config
