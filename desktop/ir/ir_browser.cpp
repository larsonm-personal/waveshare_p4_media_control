#include "ir_browser.h"
#include <algorithm>
#include <fstream>
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <utility>

namespace sim {
IrBrowser::Item IrBrowser::read(const nlohmann::json& data) {
    Item item{data.at("title").get<std::string>(), data.value("note", ""), data.value("profile", ""), {}};
    item.offset = data.value("offset", std::streamoff{-1});
    // The first menu format used the exact button spelling as the title.
    if (!item.profile.empty())
        item.button = data.value("button", item.title == "(unnamed)" ? "" : item.title);
    if (data.contains("items")) {
        for (const auto& child : data.at("items").get_ref<const nlohmann::json::array_t&>())
            item.children.push_back(read(child));
    }
    return item;
}

void IrBrowser::readLearned(const nlohmann::json& commands) {
    root.title = "Learned buttons";
    for (const auto& [name, entry] : commands.items()) {
        // An import's saved waveform must never become a hand-learned shortcut.
        if (entry.contains("origin"))
            continue;
        const auto label = name.substr(name.find('.') + 1);
        auto button = ir_button::read({{"label", label}, {"ir", entry}}, "commands");
        const auto& frame = std::get<ir_button::Signal>(button.source);
        const auto summary =
            std::to_string(frame.carrierHz) + " Hz / " + std::to_string(frame.timingsUs.size()) + " timings";
        Item row{name, summary, "", {{name, "Local recording", "", {}}, {summary, "Preview only", "", {}}}};
        row.button = name;
        root.children.push_back(std::move(row));
        learned.emplace(name, std::move(button));
    }
    if (learned.empty())
        root.children.push_back({"No learned buttons", "Open imports in the catalog", "", {}});
}

IrBrowser::IrBrowser(const nlohmann::json& menu) {
    if (menu.at("version") != 1)
        throw std::runtime_error("Expected a version 1 IR menu or library.");
    if (menu.contains("commands") && menu.at("commands").is_object()) {
        readLearned(menu.at("commands"));
    } else {
        const auto& source = menu.at("source");
        if ((source != "OpenInfrared" && source != "IR trials") || menu.at("items").empty())
            throw std::runtime_error("Expected an offline IR catalog, match or trial menu.");
        if (source == "OpenInfrared")
            revision = menu.value("revision", "");
        root = read(menu);
    }
    list.count = static_cast<int>(root.children.size());
}

IrBrowser IrBrowser::load(const std::filesystem::path& path) {
    std::ifstream file(path);
    if (!file)
        throw std::runtime_error("Could not open the offline IR menu.");
    IrBrowser browser(nlohmann::json::parse(file));
    browser.directory = path.parent_path() / "brands.jsonl";
    return browser;
}

void IrBrowser::enableLinking(const page_config::Definition& pages, Link save) {
    const auto& home = pages.bindings.home.ring;
    for (size_t i = 0; i < replacements.size(); ++i) {
        if (home[i] == puck::Key::scenes)
            continue; // Keep a way back to the picker.
        replacements[i] =
            home[i] == puck::Key::none ? "Empty position" : "Replace " + page_config::homeLabel(pages, i);
    }
    link = std::move(save);
}

bool IrBrowser::canLink() const {
    return link && !current().button.empty() && (!revision.empty() || !learned.empty());
}

void IrBrowser::saveSlot(size_t slot) {
    if (replacements.at(slot).empty())
        return;
    const auto& item = current();
    const auto button =
        learned.empty()
            ? ir_button::Button{item.title, ir_button::CatalogKey{revision, item.profile, item.button}}
            : learned.at(item.button);
    try {
        link(slot, button);
        replacements[slot] = "Replace IR " + button.label;
        back();
    } catch (const std::exception&) {
        saveFailed = true;
    }
}

void IrBrowser::loadBrand(const Item& row) {
    // Byte offsets point to whole JSON lines. Only the chosen brand is resident.
    std::ifstream file(directory, std::ios::binary);
    std::string line;
    if (std::getline(file.seekg(row.offset), line)) {
        try {
            auto page = read(nlohmann::json::parse(line));
            if (page.title == row.title && page.note == row.note) {
                brand = std::move(page);
                return;
            }
        } catch (const nlohmann::json::exception&) {
            // A missing or stale directory must leave the room menu usable.
        }
    }
    brand = {row.title, "", "", {{"Index unavailable", "Rebuild the IR catalog", "", {}}}};
}

const IrBrowser::Item& IrBrowser::current() const {
    const auto* item = &root;
    for (auto step : path) {
        item = &item->children[step.index];
        if (item->offset >= 0)
            item = &brand;
    }
    return *item;
}

void IrBrowser::remember(Item button) {
    if (recent.empty())
        root.children.push_back({"Recent buttons", "This session", "", {}});
    auto same = [&](const Item& old) { return old.profile == button.profile && old.button == button.button; };
    recent.erase(std::remove_if(recent.begin(), recent.end(), same), recent.end());
    button.note = button.profile.substr(button.profile.find('/') + 1);
    recent.insert(recent.begin(), std::move(button));
    if (recent.size() > puck::ListWindow::visible)
        recent.pop_back();
}

void IrBrowser::open(puck::Key row) {
    const auto& children = current().children;
    const int index = list.first + static_cast<int>(row) - static_cast<int>(puck::Key::row1);
    if (index < 0 || index >= list.count)
        return;
    if (returnRow >= 0) {
        saveSlot(index);
        return;
    }
    if (index == static_cast<int>(children.size()) && canLink()) {
        returnRow = list.first;
        list = {0, static_cast<int>(replacements.size())};
        saveFailed = false;
        return;
    }
    if (!children[index].opens())
        return;
    const auto& item = children[index];
    if (item.offset >= 0)
        loadBrand(item);
    if (!item.profile.empty())
        remember(item);
    path.push_back({index, list.first});
    list = {0, static_cast<int>(current().children.size()) + (canLink() ? 1 : 0)};
}

bool IrBrowser::back() {
    if (returnRow >= 0) {
        list = {returnRow, static_cast<int>(current().children.size()) + 1};
        returnRow = -1;
        return true;
    }
    if (path.empty())
        return false;
    if (&current() == &brand)
        brand = {};
    list.first = path.back().first;
    path.pop_back();
    // Update only at the root so Back always returns to the exact same row.
    if (path.empty() && !recent.empty())
        root.children.back().children = recent;
    list.count = static_cast<int>(current().children.size()) + (canLink() ? 1 : 0);
    return true;
}

void IrBrowser::show(puck::Face& face) const {
    const auto& parent = current();
    face.list = list;
    if (returnRow >= 0) {
        face.menu.title = saveFailed ? "Save failed" : "Save to Home";
        for (size_t i = 0; i < replacements.size(); ++i) {
            const auto& note = replacements[i];
            face.menu.rows[i] = {"Save to " + std::string(page_config::homeSlots[i]),
                                 note.empty() ? "Reserved for Scenes" : note, !note.empty()};
        }
        return;
    }
    face.menu.title = parent.button.empty() ? parent.title : "Key preview";
    for (int i = 0; i < puck::ListWindow::visible && list.first + i < list.count; ++i) {
        if (list.first + i == static_cast<int>(parent.children.size())) {
            face.menu.rows[i] = {"Link to Home", "Choose a simulator button", true};
            continue;
        }
        const auto& item = parent.children[list.first + i];
        face.menu.rows[i] = {item.title, item.note, item.opens()};
    }
}
} // namespace sim
