#include "page_config.h"
#include "action_json.h"
#include "regions_json.h"
#include "content_json.h"
#include "equipment_json.h"
#include "shortcut_json.h"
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

using Choices = std::initializer_list<Key>;
const Choices tiles{Key::none, Key::scene1, Key::scene2, Key::scene3, Key::scene4};
const Choices receiverActions{Key::mute, Key::louder, Key::quieter, Key::screenOff, Key::none};
const Choices padActions{Key::none,  Key::navBack, Key::navHome, Key::previous, Key::next,
                         Key::navUp, Key::navDown, Key::navLeft, Key::navRight, Key::select};

// Loading, export and the editor share one set of positions and allowed actions.
enum class Mode { read, write, choices };

struct Slot {
    Slot(const char* field, Key& binding, Choices options, Definition* page = nullptr, size_t sector = 0)
        : name(field), key(binding), allowed(options), home(page), index(sector) {}

    Slot(const char* field, Key& binding, std::string& id) : Slot(field, binding, tiles) { tileId = &id; }

    const char* name;
    Key& key;
    Choices allowed;
    Definition* home; // Only Home ring slots accept equipment and IR bindings.
    size_t index;
    std::string* tileId = nullptr;
};

Json savedAction(const Slot& field) {
    if (field.tileId && !field.tileId->empty())
        return sceneAction(*field.tileId);
    if (field.home) {
        const auto& button = field.home->buttons.at(field.index);
        if (!std::holds_alternative<Key>(button))
            return writeBinding(button);
    }
    return writeKey(field.key);
}

void slots(Json& page, const std::string& path, std::initializer_list<Slot> fields, Mode mode,
           const SceneIds& ids = {}) {
    if (mode == Mode::choices) {
        for (const auto& field : fields) {
            auto& options = page[field.name];
            for (Key key : field.allowed)
                options.push_back(writeKey(key));
            if (field.home || field.tileId)
                for (const auto& id : ids)
                    options.push_back(sceneAction(id));
            if (field.home)
                equipment_button::appendChoices(options);
        }
        return;
    }
    if (mode == Mode::write) {
        for (const auto& field : fields)
            page[field.name] = savedAction(field);
        return;
    }
    if (!page.is_object())
        throw std::runtime_error("Expected an object at " + path);
    for (const auto& [name, value] : page.items()) {
        const auto field =
            std::find_if(fields.begin(), fields.end(), [&](const Slot& f) { return name == f.name; });
        const auto location = path + "." + name;
        if (field == fields.end())
            throw std::runtime_error("Unknown button position in " + path);
        if (field->home) {
            field->home->bind(field->index, readBinding(value, location, ids, BindingSite::ring));
            continue;
        }
        if (field->tileId && value.is_object()) {
            auto link = readScene(value, location, ids);
            *field->tileId = std::move(link.id);
            field->key = link.key;
            continue;
        }
        const auto key = readKey(value, location);
        const auto& allowed = field->allowed;
        if (std::find(allowed.begin(), allowed.end(), key) == allowed.end())
            throw std::runtime_error("Action not available at " + location);
        field->key = key;
    }
}

template <size_t N>
void settingOrder(Json& page, const char* field, std::array<Key, N>& configured,
                  const std::array<Key, N>& allowed, Mode mode) {
    if (mode != Mode::read) {
        for (Key key : mode == Mode::choices ? allowed : configured)
            if (key != Key::none)
                page[field].push_back(writeKey(key));
        return;
    }
    if (!page.contains(field))
        return;
    const auto& values = page.at(field);
    const std::string path = std::string("pages.settings.") + field;
    if (!values.is_array() || values.empty() || values.size() > N)
        throw std::runtime_error("Expected one to " + std::to_string(N) + " entries at " + path);
    configured.fill(Key::none);
    for (size_t i = 0; i < values.size(); ++i) {
        const auto location = path + "[" + std::to_string(i) + "]";
        const auto key = readKey(values[i], location);
        if (std::find(allowed.begin(), allowed.end(), key) == allowed.end() ||
            std::find(configured.begin(), configured.end(), key) != configured.end())
            throw std::runtime_error("Invalid or repeated setting at " + location);
        configured[i] = key;
    }
    page.erase(field);
}

void writeMenus(Json& doc, const puck::MenuTemplates& menus, Mode mode) {
    const auto& names = puck::menuNames;
    if (mode == Mode::choices) {
        doc["menus"] = {
            {"source", names}, {"row", {"menu.select", "none"}}, {"back", {"menu.back", "menu.close"}}};
        return;
    }
    if (mode == Mode::write) {
        for (size_t i = 0; i < menus.size(); ++i) {
            const auto& menu = menus[i];
            doc["menus"].push_back({{"source", names[i]},
                                    {"row", menu.select ? "menu.select" : "none"},
                                    {"back", menu.back == Key::back ? "menu.back" : "menu.close"}});
        }
        return;
    }
}

void readMenus(Json& entries, puck::MenuTemplates& menus, puck::PageContent& layout) {
    const auto& names = puck::menuNames;
    if (!entries.is_array())
        throw std::runtime_error("Expected a list at pages.menus");
    std::array<bool, puck::menuNames.size()> seen{};
    for (size_t i = 0; i < entries.size(); ++i) {
        const auto path = "pages.menus[" + std::to_string(i) + "]";
        auto& row = entries[i];
        if (!row.is_object() || row.size() != 3 + row.count("list") || !row.contains("source") ||
            !row.contains("row") || !row.contains("back"))
            throw std::runtime_error("Expected source, row and back at " + path);
        const auto it = std::find(names.begin(), names.end(), row.at("source"));
        if (it == names.end() || seen[it - names.begin()])
            throw std::runtime_error("Unknown or repeated menu at " + path + ".source");
        const auto index = it - names.begin();
        seen[index] = true;
        readList(row, path, layout.menus[index]);
        if (row.at("row") != "menu.select" && row.at("row") != "none")
            throw std::runtime_error("Expected menu.select or none at " + path + ".row");
        if (row.at("back") != "menu.back" && row.at("back") != "menu.close")
            throw std::runtime_error("Keep an exit at " + path + ".back");
        menus[index] = {row.at("row") == "menu.select",
                        row.at("back") == "menu.back" ? Key::back : Key::closeMenu};
    }
}

void modeButtons(Json& doc, puck::PageBindings& pages, Mode mode) {
    auto& r = pages.receiver.ring;
    slots(doc["receiver"], "pages.receiver",
          {{"top", r[0], receiverActions},
           {"right", r[1], receiverActions},
           {"bottom", r[2], receiverActions},
           {"left", r[3], receiverActions}},
          mode);

    auto& remote = pages.remote;
    slots(doc["remote"], "pages.remote",
          {{"top", remote.top, {Key::controlShield, Key::none}},
           {"left", remote.left, {Key::previous, Key::next, Key::none}},
           {"right", remote.right, {Key::previous, Key::next, Key::none}},
           {"bottom", remote.bottom, {Key::settings}},
           {"exit", remote.exit, {Key::back}},
           {"unpaired", remote.unpaired, {Key::settings}},
           {"saved", remote.saved, {Key::connectRemote}},
           {"ready", remote.ready, {Key::useRemote}},
           {"active", remote.active, {Key::play, Key::none}}},
          mode);
    auto& step = pages.step;
    slots(doc["step"], "pages.step",
          {{"arm", step.arm, {Key::armStep, Key::none}},
           {"cancel", step.cancel, {Key::cancelStep}},
           {"bottom", step.bottom, {Key::quieter}}},
          mode);
    slots(doc["observer"], "pages.observer", {{"bottom", pages.observer.bottom, {Key::settings, Key::none}}},
          mode);

    // Playback is a read-only template. Do not silently discard any requested controls.
    auto& playback = doc["playback"];
    if (mode == Mode::read && playback != Json::object() && playback != Json{{"buttons", Json::array()}})
        throw std::runtime_error("Expected no controls at pages.playback.buttons");
    if (mode != Mode::read)
        playback["buttons"] = Json::array();
}

void bindPages(Json& doc, Definition& pages, Mode mode, const SceneIds& ids = {}) {
    auto& h = pages.bindings.home;
    auto& s = pages.bindings.scenes;
    auto& pad = pages.bindings.keypad;
    auto& options = pages.bindings.settings;
    auto sector = [&](size_t i) { return Slot{homeSlots[i], h.ring[i], homeKeys, &pages, i}; };
    slots(doc["home"], "pages.home",
          {sector(0),
           sector(1),
           sector(2),
           sector(3),
           {"center", h.center, {Key::play, Key::playOnly, Key::pauseOnly, Key::none}}},
          mode, ids);
    auto tile = [&](size_t i) { return Slot{puck::ui::tileSlots[i], s.tiles[i], pages.tileIds[i]}; };
    slots(doc["scenes"], "pages.scenes",
          {tile(0),
           tile(1),
           tile(2),
           tile(3),
           {"top", s.top, {Key::home, Key::settings}},
           {"bottom", s.bottom, {Key::home, Key::settings}},
           {"center", s.center, {Key::off, Key::none}},
           {"retry", s.retry, {Key::retryOff, Key::none}},
           {"cancel", s.cancel, {Key::cancelScene, Key::none}}},
          mode, ids);
    auto circle = [&](size_t i) { return Slot{puck::ui::keypadSlots[i], pad.keys[i], padActions}; };
    slots(doc["keypad"], "pages.keypad",
          {circle(0),
           circle(1),
           circle(2),
           circle(3),
           circle(4),
           circle(5),
           circle(6),
           circle(7),
           circle(8),
           {"done", pad.done, {Key::home, Key::pageBack}},
           {"transport", pad.transport, {Key::play, Key::playOnly, Key::pauseOnly, Key::none}}},
          mode);
    if (mode == Mode::write)
        doc["keypad"]["keyboard"] = pages.bindings.followPlayer ? "follow player" : "off";
    else if (mode == Mode::choices)
        doc["keypad"]["keyboard"] = {"follow player", "off"};
    modeButtons(doc, pages.bindings, mode);
    settingOrder(doc["settings"], "rows", options.rows, puck::settingsKeys, mode);
    settingOrder(doc["settings"], "sections", options.sections, puck::sectionKeys, mode);
    if (mode != Mode::read)
        writeMenus(doc, pages.bindings.menus, mode);
    slots(doc["settings"], "pages.settings",
          {{"bottom", options.bottom, {Key::home, Key::scenes, Key::pageBack}}}, mode);
}
} // namespace

void Definition::bind(size_t slot, HomeButton button) {
    auto& home = bindings.home;
    if (const auto* equipment = std::get_if<equipment_button::Button>(&button)) {
        home.ring.at(slot) = puck::equipmentKeys.at(slot);
        home.labels[slot] = equipment->caption();
    } else if (std::holds_alternative<ir_button::Button>(button)) {
        home.ring.at(slot) = puck::irKeys.at(slot);
        home.labels[slot].clear(); // Only a host with an IR handler presents this button.
    } else {
        const auto* link = std::get_if<SceneLink>(&button);
        home.ring.at(slot) = link ? link->key : std::get<Key>(button);
        home.labels[slot].clear();
    }
    buttons[slot] = std::move(button);
}

equipment_button::Slots Definition::equipmentSlots() const {
    equipment_button::Slots result;
    for (size_t i = 0; i < buttons.size(); ++i)
        if (const auto* button = std::get_if<equipment_button::Button>(&buttons[i]))
            result[i] = *button;
    return result;
}

Definition read(const Json& pages, const SceneIds& ids) {
    if (!pages.is_object())
        throw std::runtime_error("Expected an object at pages");
    Json doc;
    for (const auto* name :
         {"home", "scenes", "keypad", "settings", "remote", "receiver", "step", "observer", "playback"})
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
        doc[name] = value;
    }
    auto layout = std::make_shared<puck::PageContent>();
    readContent(doc, *layout);
    readMenus(doc.at("menus"), result.bindings.menus, *layout);
    result.bindings.layout = std::move(layout);
    auto regions = takeRegions(doc);
    auto& keypad = doc["keypad"];
    if (keypad.contains("keyboard")) {
        const auto& mode = keypad.at("keyboard");
        if (mode != "follow player" && mode != "off")
            throw std::runtime_error("Expected follow player or off at pages.keypad.keyboard");
        result.bindings.followPlayer = mode == "follow player";
        keypad.erase("keyboard");
    }
    // Existing on-device files use compact player names in the keypad corners.
    for (const auto* slot : {"top_left", "top_right", "bottom_left", "bottom_right"}) {
        if (keypad.contains(slot) && (keypad.at(slot) == "home" || keypad.at(slot) == "back"))
            keypad[slot] = writeKey(keypad[slot] == "home" ? Key::navHome : Key::navBack);
    }
    bindPages(doc, result, Mode::read, ids);
    readRegions(std::move(regions), result.bindings);
    const auto& home = result.bindings.home.ring;
    if (std::find(home.begin(), home.end(), Key::scenes) == home.end())
        throw std::runtime_error("Keep a scenes button on the Home ring (default pages.home.bottom).");
    if (result.bindings.scenes.top == result.bindings.scenes.bottom)
        throw std::runtime_error("Keep home and settings on opposite sides of pages.scenes.");
    const auto& receiver = result.bindings.receiver.ring;
    if (std::count(receiver.begin(), receiver.end(), Key::screenOff) != 1)
        throw std::runtime_error("Keep one screen off button on pages.receiver");
    for (Key key : receiverActions)
        if (key != Key::none && std::count(receiver.begin(), receiver.end(), key) > 1)
            throw std::runtime_error("Repeated button in pages.receiver");
    const auto& remote = result.bindings.remote;
    if (remote.left != Key::none && remote.left == remote.right)
        throw std::runtime_error("Repeated button in pages.remote");
    const auto& pad = result.bindings.keypad.keys;
    for (Key key : padActions)
        if (key != Key::none && std::count(pad.begin(), pad.end(), key) > 1)
            throw std::runtime_error("Repeated button in pages.keypad.");
    // A numbered slot and a fixed ID can resolve to the same scene after a reorder.
    const auto& buttons = result.bindings.scenes.tiles;
    const auto& names = puck::ui::tileSlots;
    for (auto tile = buttons.begin(); tile != buttons.end(); ++tile) {
        if (*tile == Key::none)
            continue;
        const auto first = std::find(buttons.begin(), tile, *tile);
        if (first != tile)
            throw std::runtime_error(std::string("Repeated scene selection in pages.scenes.") +
                                     names[tile - buttons.begin()] + " and pages.scenes." +
                                     names[first - buttons.begin()]);
    }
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
    const auto key = pages.bindings.home.ring[slot];
    if (const auto* title = actionTitle(key))
        return title;
    return actionText(key);
}

Json write(const Definition& pages) {
    auto copy = pages;
    Json doc;
    bindPages(doc, copy, Mode::write);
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
