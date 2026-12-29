#include "regions_json.h"
#include "ui/actions.h"
#include <algorithm>
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <string>
#include <utility>

namespace page_config {
namespace {
using Json = nlohmann::json;
using puck::ui::KeypadRegions;
using puck::ui::keypadSlots;
using puck::ui::radius;
using puck::ui::Rectangle;
using puck::ui::RingRegions;

int number(const Json& value, int maximum, const std::string& path, int minimum = 0) {
    if (!value.is_number_integer() || value < minimum || value > maximum)
        throw std::runtime_error("Expected an integer from " + std::to_string(minimum) + " to " +
                                 std::to_string(maximum) + " at " + path);
    return value.get<int>();
}

void readPair(const Json& value, int maximum, const std::string& path, int& from, int& to, int minimum = 0) {
    if (!value.is_array() || value.size() != 2)
        throw std::runtime_error("Expected a pair at " + path);
    from = number(value[0], maximum, path, minimum);
    to = number(value[1], maximum, path, minimum);
}
using Names = std::array<const char*, 4>;
constexpr Names stepSlots{"top", "", "bottom", ""};

void readRing(const Json& value, const std::string& path, RingRegions& result, const Names& slots) {
    for (const auto& [name, shape] : value.items()) {
        const auto field = path + "." + name;
        if (name == "center" && shape.size() == 1 && shape.contains("radius")) {
            result.center = number(shape.at("radius"), puck::ui::radius, field + ".radius");
            continue;
        }
        const auto slot = std::find(slots.begin(), slots.end(), name);
        if (name.empty() || slot == slots.end() || !shape.is_object())
            throw std::runtime_error("Unknown region or invalid object at " + field);
        auto& sector = result.sectors[slot - slots.begin()];
        for (const auto& [key, pair] : shape.items()) {
            if (key == "radius")
                readPair(pair, puck::ui::radius, field + ".radius", sector.inner, sector.outer);
            else if (key == "angle")
                readPair(pair, 359, field + ".angle", sector.start, sector.end);
            else
                throw std::runtime_error("Unknown region property at " + field);
        }
    }
}

Json writeRing(const RingRegions& regions, const Names& slots) {
    Json result;
    result["center"] = {{"radius", regions.center}};
    for (size_t i = 0; i < regions.sectors.size(); ++i) {
        if (!*slots[i])
            continue;
        const auto& s = regions.sectors[i];
        result[slots[i]] = {{"radius", {s.inner, s.outer}}, {"angle", {s.start, s.end}}};
    }
    return result;
}

void readBar(const Json& shape, const std::string& field, Rectangle& bar) {
    if (!shape.is_object())
        throw std::runtime_error("Expected a rectangle at " + field);
    for (const auto& [key, data] : shape.items()) {
        if (key == "center")
            readPair(data, radius, field + ".center", bar.x, bar.y, -radius);
        else if (key == "size")
            readPair(data, puck::ui::diameter, field + ".size", bar.width, bar.height);
        else
            throw std::runtime_error("Unknown rectangle property at " + field);
    }
}

Json writeBar(const Rectangle& r) {
    return {{"center", {r.x, r.y}}, {"size", {r.width, r.height}}};
}

void readKeypadRegions(const Json& value, puck::PageBindings::Keypad& keypad) {
    const std::string path = "pages.keypad.regions";
    auto& result = keypad.regions;
    for (const auto& [name, shape] : value.items()) {
        const auto field = path + "." + name;
        if (!shape.is_object())
            throw std::runtime_error("Expected a shape at " + field);
        if (name == "done" || name == "transport") {
            readBar(shape, field, name == "done" ? result.done : result.transport);
        } else {
            const auto slot = std::find(keypadSlots.begin(), keypadSlots.end(), name);
            if (slot == keypadSlots.end())
                throw std::runtime_error("Unknown circle at " + field);
            auto& circle = result.circles[slot - keypadSlots.begin()];
            for (const auto& [key, data] : shape.items()) {
                if (key == "center")
                    readPair(data, radius, field + ".center", circle.x, circle.y, -radius);
                else if (key == "radius")
                    circle.radius = number(data, radius, field + ".radius", 30);
                else
                    throw std::runtime_error("Unknown circle property at " + field);
            }
        }
    }
}

Json writeKeypadRegions(const KeypadRegions& regions) {
    Json result{{"done", writeBar(regions.done)}, {"transport", writeBar(regions.transport)}};
    for (size_t i = 0; i < regions.circles.size(); ++i) {
        const auto& c = regions.circles[i];
        result[keypadSlots[i]] = {{"center", {c.x, c.y}}, {"radius", c.radius}};
    }
    return result;
}

void navigation(Json& regions, const std::string& path, const char* key, Rectangle& bar) {
    if (regions.contains(key)) {
        readBar(regions.at(key), path + key, bar);
        regions.erase(key);
    }
}

void readTiles(Json regions, puck::PageBindings::Scenes& scenes) {
    const std::string path = "pages.scenes.regions";
    navigation(regions, path + ".", "top", scenes.topBar);
    navigation(regions, path + ".", "bottom", scenes.bottomBar);
    readRing(regions, path, scenes.regions, puck::ui::tileSlots);
}
} // namespace

void readViewer(Json& page, puck::ui::ViewerLayout& layout) {
    const std::string path = "pages.handset.regions";
    if (page.contains("regions")) {
        const auto& regions = page.at("regions");
        if (!regions.is_object())
            throw std::runtime_error("Expected an object at " + path);
        for (const auto& [name, value] : regions.items()) {
            const auto field = path + "." + name;
            if (name == "header_height")
                layout.headerHeight = number(value, radius, field, 44);
            else if (name == "left" || name == "right")
                readBar(value, field, name == "left" ? layout.left : layout.right);
            else if (name == "feedback")
                readBar(value, field, layout.feedback);
            else if (name == "track")
                readBar(value, field, layout.track);
            else
                throw std::runtime_error("Unknown viewer region at " + field);
        }
        page.erase("regions");
    }
}

Json writeViewer(const puck::ui::ViewerLayout& layout) {
    return {{"header_height", layout.headerHeight},
            {"left", writeBar(layout.left)},
            {"right", writeBar(layout.right)},
            {"feedback", writeBar(layout.feedback)},
            {"track", writeBar(layout.track)}};
}

void readList(Json& page, const std::string& path, puck::ui::ListLayout& layout) {
    if (!page.contains("list"))
        return;
    auto& g = layout.geometry;
    const auto& data = page.at("list");
    if (!data.is_object())
        throw std::runtime_error("Expected an object at " + path + ".list");
    for (const auto& [name, value] : data.items()) {
        const auto field = path + ".list." + name;
        if (name == "y")
            g.y = number(value, 16, field, -16);
        else if (name == "height")
            g.height = number(value, 66, field, 54);
        else if (name == "width")
            g.width = number(value, 344, field, 316);
        else if (name == "exit")
            readBar(value, field, g.exit);
        else if (name == "title" || name == "exit_label") {
            auto& text = name == "title" ? layout.title : layout.exitLabel;
            value.get_to(text);
        } else
            throw std::runtime_error("Unknown setting at " + field);
    }

    page.erase("list");
}

Json writeList(const puck::ui::ListLayout& layout) {
    const auto& g = layout.geometry;
    return {{"y", g.y},
            {"width", g.width},
            {"height", g.height},
            {"exit", writeBar(g.exit)},
            {"title", layout.title},
            {"exit_label", layout.exitLabel}};
}

Json takeRegions(Json& pages) {
    Json regions;
    for (const auto* name : {"home", "favorites", "handsets", "scenes", "keypad", "network", "receiver",
                             "remote", "step", "observer"}) {
        auto& page = pages.at(name);
        if (!page.contains("regions")) {
            regions[name] = Json::object();
            continue;
        }
        if (!page.at("regions").is_object())
            throw std::runtime_error(std::string("Expected an object at pages.") + name + ".regions");
        regions[name] = std::move(page.at("regions"));
        page.erase("regions");
    }
    return regions;
}

void readRegions(Json regions, puck::PageBindings& b) {
    auto& home = regions.at("home");
    if (home.contains("full_remote")) {
        readBar(home.at("full_remote"), "pages.home.regions.full_remote", b.home.remoteButton);
        home.erase("full_remote");
    }
    readRing(home, "pages.home.regions", b.home.regions, puck::homeSlots);
    readRing(regions.at("favorites"), "pages.favorites.regions", b.favorites.regions, puck::homeSlots);
    readTiles(std::move(regions.at("scenes")), b.scenes);
    readRing(regions.at("handsets"), "pages.handsets.regions", b.handsets.regions, puck::ui::tileSlots);
    readKeypadRegions(regions.at("keypad"), b.keypad);
    readRing(regions.at("receiver"), "pages.receiver.regions", b.receiver.regions, puck::homeSlots);
    readRing(regions.at("remote"), "pages.remote.regions", b.remote.regions, puck::homeSlots);
    readRing(regions.at("step"), "pages.step.regions", b.step.regions, stepSlots);
    b.step.regions.sectors[1] = {};
    b.step.regions.sectors[3] = {};
    for (const auto& [name, shape] : regions.at("network").items()) {
        if (name != "back")
            throw std::runtime_error("Unknown region at pages.network.regions." + name);
        readBar(shape, "pages.network.regions.back", b.network.bar);
    }
    auto& observer = regions.at("observer");
    navigation(observer, "pages.observer.regions.", "bottom", b.observer.bar);
    if (!observer.empty())
        throw std::runtime_error("Unknown region at pages.observer.regions");
}

void writeRegions(Json& pages, const puck::PageBindings& b) {
    pages["home"]["regions"] = writeRing(b.home.regions, puck::homeSlots);
    pages["favorites"]["regions"] = writeRing(b.favorites.regions, puck::homeSlots);
    pages["home"]["regions"]["full_remote"] = writeBar(b.home.remoteButton);
    pages["handsets"]["regions"] = writeRing(b.handsets.regions, puck::ui::tileSlots);
    auto& tiles = pages["scenes"]["regions"];
    tiles = writeRing(b.scenes.regions, puck::ui::tileSlots);
    tiles["top"] = writeBar(b.scenes.topBar);
    tiles["bottom"] = writeBar(b.scenes.bottomBar);
    pages["keypad"]["regions"] = writeKeypadRegions(b.keypad.regions);
    pages["receiver"]["regions"] = writeRing(b.receiver.regions, puck::homeSlots);
    pages["remote"]["regions"] = writeRing(b.remote.regions, puck::homeSlots);
    pages["step"]["regions"] = writeRing(b.step.regions, stepSlots);
    pages["network"]["regions"]["back"] = writeBar(b.network.bar);
    pages["observer"]["regions"]["bottom"] = writeBar(b.observer.bar);
}
} // namespace page_config
