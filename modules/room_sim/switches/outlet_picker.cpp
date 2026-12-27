#include "outlet_picker.h"
#include "scenes/scene_target.h"
#include <algorithm>
#include <utility>

namespace sim {
using namespace puck;

void OutletPicker::configure(OutletCatalog options, std::size_t roleCount, bool allowDemo) {
    if (allowDemo && options.labels.empty() && roleCount) {
        // Matching labels exercise the same selection problem as a dual outlet.
        options.labels = {"Media rack", "Media rack", "Reading lamp", "Side table", "Cabinet"};
        options.assigned.resize(roleCount);
    }
    catalog = std::move(options);
}

std::string OutletPicker::name(Outlet index) const {
    if (!index)
        return "Unlinked";
    return "#" + std::to_string(*index + 1) + "  " + catalog.labels[*index];
}

std::string OutletPicker::status(const SceneSet& room, std::size_t slot) const {
    if (!enabled()) {
        if (slot >= room.switchLinks.size())
            return "Unlinked";
        switch (room.switchLinks[slot]) {
        case SwitchLink::linked:
            return "Link saved";
        case SwitchLink::invalid:
            return "Check links";
        default:
            return "Unlinked";
        }
    }
    const auto current = catalog.assigned[slot];
    if (!current)
        return "Unlinked";
    return (catalog.save ? "Saved #" : "Demo #") + std::to_string(*current + 1);
}

MenuRow OutletPicker::shortcut(std::size_t slot) const {
    const auto current = catalog.assigned[slot];
    const char* source =
        catalog.save ? (current ? "Link saved" : "Local file") : (current ? "Demo link" : "Demo only");
    return {current ? name(current) : "Link outlet", std::string("Switch state  /  ") + source, true};
}

void OutletPicker::open(Face& face, std::size_t slot) {
    role = slot;
    selected.reset();
    choices.clear();
    if (catalog.assigned[role])
        choices.push_back(std::nullopt);
    for (std::size_t i = 0; i < catalog.labels.size(); ++i) {
        if (std::find(catalog.assigned.begin(), catalog.assigned.end(), Outlet{i}) == catalog.assigned.end())
            choices.push_back(i);
    }
    face.list = {0, std::max(1, int(choices.size()))};
}

void OutletPicker::show(Face& face, const std::string& roleLabel) const {
    const auto current = catalog.assigned[role];
    auto& menu = face.menu;
    menu = {};
    if (selected) {
        const auto next = choices[*selected];
        menu.title = !next ? "Unlink outlet?" : current ? "Replace outlet?" : "Link outlet?";
        menu.rows[0] = {roleLabel, "Current  /  " + name(current)};
        menu.rows[1] = {next ? name(next) : "Remove link",
                        catalog.save ? "Local settings" : "This session only"};
        if (confirmRow == 3)
            menu.rows[2] = {"Feedback", "Switch state"};
        if (failed)
            menu.rows[confirmRow] = {"Save failed. Retry", "Check local settings", true, true};
        else
            menu.rows[confirmRow] = {next ? "Confirm link" : "Confirm unlink", "No power command", true,
                                     true};
        return;
    }

    menu.title = current ? "Change outlet" : "Link outlet";
    if (choices.empty())
        menu.rows[0] = {"No free outlets", "Unlink another switch first"};
    for (int i = 0; i < ListWindow::visible && face.list.first + i < int(choices.size()); ++i) {
        const auto choice = choices[face.list.first + i];
        if (!choice)
            menu.rows[i] = {"Unlink outlet", name(current), true};
        else
            menu.rows[i] = {name(choice), catalog.save ? "Home Assistant  /  Local list" : "Simulated outlet",
                            true};
    }
}

bool OutletPicker::press(Face& face, Key key) {
    if (key == Key::back) {
        if (!selected)
            return true;
        selected.reset();
        face.list = {first, int(choices.size())};
        return false;
    }
    if (key < Key::row1 || key > Key::row4)
        return false;
    const int row = int(key) - int(Key::row1);
    if (!face.menu.rows[row].opens)
        return false;
    if (!selected) {
        first = face.list.first;
        selected = first + row;
        // A repeated tap on the same spot must not confirm the change.
        confirmRow = row == 2 ? 3 : 2;
        failed = false;
        face.list = {0, confirmRow + 1};
        return false;
    }
    const auto next = choices[*selected];
    auto& current = catalog.assigned[role];
    if (catalog.save && !catalog.save(role, current, next)) {
        failed = true;
        return false;
    }
    current = next;
    return true;
}
} // namespace sim
