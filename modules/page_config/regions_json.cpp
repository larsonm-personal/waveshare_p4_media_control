#include "regions_json.h"
#include "ui/actions.h"
#include <algorithm>
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

namespace page_config {
namespace {
using Json = nlohmann::json;
using puck::ui::Circle;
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

void checkRing(const std::string& path, RingRegions& result, const Names& slots,
               const puck::ButtonSet& buttons, bool tiles) {
    if (result.center < (tiles ? puck::ui::menuHub : puck::ui::hub))
        throw std::runtime_error("Center too small for the readout at " + path + ".center");
    for (size_t i = 0; i < result.sectors.size(); ++i) {
        if (!*slots[i]) {
            result.sectors[i] = {};
            continue;
        }
        const auto& sector = result.sectors[i];
        const auto field = path + "." + slots[i];
        const bool small = tiles ? sector.tileEdge() - sector.inner < 90 || sector.sweep() < 50
                                 : sector.thickness() < 44 || sector.sweep() < 30;
        if (small)
            throw std::runtime_error("Sector too small at " + field);
        // Only an explicit hidden binding releases space. Availability can change at runtime.
        if (buttons[i] == puck::Key::none)
            continue;
        if (sector.inner < result.center)
            throw std::runtime_error("Sector overlaps the center at " + field);
        for (size_t j = 0; j < i; ++j)
            if (buttons[j] != puck::Key::none && sector.overlaps(result.sectors[j]))
                throw std::runtime_error("Sector overlaps " + std::string(slots[j]) + " at " + field);
    }
}

void readRing(const Json& value, const std::string& path, RingRegions& result, const Names& slots,
              const puck::ButtonSet& buttons, bool tiles = false) {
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
    // Keep the central readout clear and leave room for two-line labels in each wedge.
    checkRing(path, result, slots, buttons, tiles);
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

int square(int n) {
    return n * n;
}

bool overlaps(const Rectangle& a, const Rectangle& b) {
    return std::abs(a.x - b.x) * 2 < a.width + b.width && std::abs(a.y - b.y) * 2 < a.height + b.height;
}

bool overlaps(const Rectangle& rect, const Circle& circle) {
    const int dx = std::max(0, std::abs(rect.x - circle.x) - rect.width / 2);
    const int dy = std::max(0, std::abs(rect.y - circle.y) - rect.height / 2);
    return square(dx) + square(dy) <= square(circle.radius);
}

bool onDial(const Rectangle& r) {
    return square(std::abs(r.x) + (r.width + 1) / 2) + square(std::abs(r.y) + r.height / 2) <= square(radius);
}

void readBar(const Json& shape, const std::string& field, Rectangle& bar, int minWidth = 144) {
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
    if (bar.width < minWidth || bar.height < 44 || bar.width % 2 || bar.height % 2 || !onDial(bar))
        throw std::runtime_error("Use even sizes and keep the entire bar on screen at " + field);
}

Json writeBar(const Rectangle& r) {
    return {{"center", {r.x, r.y}}, {"size", {r.width, r.height}}};
}

void checkRegions(const puck::PageBindings::Keypad& keypad, const std::string& path) {
    const auto& pad = keypad.regions;
    // The transport strip also carries the Bluetooth status when controlling a player directly.
    if (overlaps(pad.done, pad.transport))
        throw std::runtime_error("Overlapping bars at " + path);
    for (size_t i = 0; i < pad.circles.size(); ++i) {
        const auto& c = pad.circles[i];
        const auto field = path + "." + keypadSlots[i];
        if (square(c.x) + square(c.y) > square(radius - c.radius))
            throw std::runtime_error("Circle outside the display at " + field);
        if (keypad.keys[i] == puck::Key::none)
            continue;
        if (overlaps(pad.done, c) || overlaps(pad.transport, c))
            throw std::runtime_error("Circle overlaps a bar at " + field);
        for (size_t j = 0; j < i; ++j) {
            if (keypad.keys[j] == puck::Key::none)
                continue;
            const auto& other = pad.circles[j];
            if (square(c.x - other.x) + square(c.y - other.y) <= square(c.radius + other.radius))
                throw std::runtime_error("Circle overlaps " + std::string(keypadSlots[j]) + " at " + field);
        }
    }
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
    checkRegions(keypad, path);
}

Json writeKeypadRegions(const KeypadRegions& regions) {
    Json result{{"done", writeBar(regions.done)}, {"transport", writeBar(regions.transport)}};
    for (size_t i = 0; i < regions.circles.size(); ++i) {
        const auto& c = regions.circles[i];
        result[keypadSlots[i]] = {{"center", {c.x, c.y}}, {"radius", c.radius}};
    }
    return result;
}

// Navigation is allowed over a wedge, but must leave the hub and each icon accessible.
void navigation(Json& regions, const std::string& path, const char* key, Rectangle& bar, int center) {
    if (regions.contains(key)) {
        readBar(regions.at(key), path + key, bar);
        regions.erase(key);
    }
    const bool upper = bar.y < 0;
    if (upper != (std::string_view(key) == "top") || std::abs(bar.y) - bar.height / 2 < center)
        throw std::runtime_error("Keep navigation clear of the center at " + path + key);
}

void readTiles(Json regions, puck::PageBindings::Scenes& scenes) {
    const std::string path = "pages.scenes.regions";
    // Parse navigation separately from the radial controls.
    auto bars = Json::object();
    for (auto* name : {"top", "bottom"}) {
        if (regions.contains(name)) {
            bars[name] = std::move(regions.at(name));
            regions.erase(name);
        }
    }
    readRing(regions, path, scenes.regions, puck::ui::tileSlots, scenes.tiles, true);
    navigation(bars, path + ".", "top", scenes.topBar, scenes.regions.center);
    navigation(bars, path + ".", "bottom", scenes.bottomBar, scenes.regions.center);
    for (size_t i = 0; i < scenes.regions.sectors.size(); ++i) {
        if (scenes.tiles[i] == puck::Key::none)
            continue;
        const auto p = scenes.regions.sectors[i].tileLabel();
        const Circle icon{p.x, p.y, 32};
        if (overlaps(scenes.topBar, icon) || overlaps(scenes.bottomBar, icon))
            throw std::runtime_error("Tile under navigation at " + path + "." + puck::ui::tileSlots[i]);
    }
}
} // namespace

std::string caption(const Json& value, const std::string& path) {
    if (!value.is_string())
        throw std::runtime_error("Expected text at " + path);
    const auto& label = value.get_ref<const std::string&>();
    if (label.find_first_not_of(' ') == std::string::npos || label.size() > 28 ||
        !std::all_of(label.begin(), label.end(), [](unsigned char c) { return c >= 32 && c <= 126; }))
        throw std::runtime_error("Use 1-28 printable characters at " + path);
    return label;
}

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
                readBar(value, field, name == "left" ? layout.left : layout.right, 88);
            else if (name == "feedback")
                readBar(value, field, layout.feedback);
            else if (name == "track")
                readBar(value, field, layout.track, 4);
            else
                throw std::runtime_error("Unknown viewer region at " + field);
        }
        page.erase("regions");
    }

    const auto& left = layout.left;
    const auto& right = layout.right;
    const int edge = layout.headerHeight - radius;
    if (left.y + left.height / 2 > edge || right.y + right.height / 2 > edge || overlaps(left, right))
        throw std::runtime_error("Keep both buttons separate and inside the header at " + path);
    const auto& [x, y, width] = layout.title;
    const Rectangle title{x, y, width, 22};
    if (width &&
        (!onDial(title) || y + title.height / 2 > edge || overlaps(title, left) || overlaps(title, right)))
        throw std::runtime_error(
            "Keep the title clear of buttons in the header at pages.handset.readouts.title");
    const auto& track = layout.track;
    const auto& feedback = layout.feedback;
    if (track.width > 16 || layout.trackEdge() < 150 || track.y - track.height / 2 < edge)
        throw std::runtime_error("Use a narrow track along either edge below the header at " + path);
    if (feedback.y - feedback.height / 2 < edge || overlaps(feedback, track))
        throw std::runtime_error("Keep feedback clear of the header and scroll track at " + path);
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
            text = value == "" ? "" : caption(value, field);
        } else
            throw std::runtime_error("Unknown setting at " + field);
    }
    if (g.width % 2 || g.height % 2 || g.top() < -146 || g.bottom() + 6 > g.exit.y - g.exit.height / 2)
        throw std::runtime_error("Use even sizes and keep the list clear of the title and exit at " + path);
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

static void requireScenes(const puck::PageBindings::Home& home, const std::string& path) {
    if (std::find(home.ring.begin(), home.ring.end(), puck::Key::scenes) == home.ring.end())
        throw std::runtime_error("Keep a scenes button on the Home ring at " + path);
}

void checkHome(puck::PageBindings::Home& home, const std::string& path) {
    requireScenes(home, path);
    checkRing(path + ".regions", home.regions, puck::homeSlots, home.ring, false);
}

void readRegions(Json regions, puck::PageBindings& b) {
    using puck::Key;
    auto& home = regions.at("home");
    if (home.contains("full_remote")) {
        readBar(home.at("full_remote"), "pages.home.regions.full_remote", b.home.remoteButton, 88);
        home.erase("full_remote");
    }
    readRing(home, "pages.home.regions", b.home.regions, puck::homeSlots, b.home.ring);
    requireScenes(b.home, "pages.home");
    readRing(regions.at("favorites"), "pages.favorites.regions", b.favorites.regions, puck::homeSlots,
             b.favorites.ring);
    readTiles(std::move(regions.at("scenes")), b.scenes);
    readRing(regions.at("handsets"), "pages.handsets.regions", b.handsets.regions, puck::ui::tileSlots,
             b.handsets.tiles, true);
    readKeypadRegions(regions.at("keypad"), b.keypad);
    readRing(regions.at("receiver"), "pages.receiver.regions", b.receiver.regions, puck::homeSlots,
             b.receiver.ring);
    // Remote always needs the top status line. The trial always needs Cancel when armed.
    readRing(regions.at("remote"), "pages.remote.regions", b.remote.regions, puck::homeSlots,
             {Key::controlShield, b.remote.right, b.remote.bottom, b.remote.left});
    readRing(regions.at("step"), "pages.step.regions", b.step.regions, stepSlots,
             {b.step.cancel, Key::none, b.step.bottom, Key::none});
    for (const auto& [name, shape] : regions.at("network").items()) {
        if (name != "back")
            throw std::runtime_error("Unknown region at pages.network.regions." + name);
        readBar(shape, "pages.network.regions.back", b.network.bar, 88);
    }
    auto& observer = regions.at("observer");
    navigation(observer, "pages.observer.regions.", "bottom", b.observer.bar, puck::ui::hub);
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
