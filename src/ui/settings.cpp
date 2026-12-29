#include "puck.h"
#include <algorithm>
#include <cstdlib>

namespace puck {
void ListWindow::scrollPixels(int pixels) {
    const int top = std::clamp(position() + pixels, 0, limit());
    first = top / rowHeight;
    offset = top % rowHeight;
}

void ListWindow::scroll(int rows) {
    scrollPixels(rows * rowHeight);
}

MenuSource Face::menuSource() const {
    switch (view) {
    case View::choices:
        return MenuSource::compression;
    case View::pairing:
        return MenuSource::pairing;
    case View::shortcuts:
        return MenuSource::shortcuts;
    case View::switches:
        return MenuSource::switches;
    default:
        return menu.source;
    }
}

const MenuRow* Face::visibleRow(int slot) const {
    if (slot < 0 || slot >= ListWindow::visible + int(list.offset != 0))
        return nullptr;
    const auto index = list.first + slot;
    if (choiceList())
        return index < int(choices.rows.size()) ? &choices.rows[index] : nullptr;
    return slot < ListWindow::visible ? &menu.rows[slot] : nullptr;
}

int Face::selectedRow(Key key) const {
    const int slot = int(key) - int(Key::row1);
    const auto* row = visibleRow(slot);
    return row && row->opens && menuBindings().select ? list.first + slot : -1;
}

SettingsList Face::settingsList() const {
    SettingsList result;
    for (Key section : pages.settings.sections) {
        if (section == Key::displayRows) {
            for (Key row : pages.settings.rows) {
                if (row != Key::none)
                    result.rows[result.count++] = row;
            }
        } else if ((section == Key::switches && hasSwitches) || (section == Key::remotes && hasRemotes) ||
                   (section == Key::shortcuts && hasShortcuts) ||
                   (section == Key::pairEquipment && hasPairing) ||
                   (section == Key::networkInfo && network) ||
                   (section == Key::saveDisplay && displaySave != DisplaySave::hidden) ||
                   (section == Key::restoreDefaults && restore != Restore::hidden)) {
            result.rows[result.count++] = section;
        }
    }
    return result;
}

void Face::syncSettings() {
    list.count = settingsList().count;
    list.scrollPixels(0);
}

// Keep the entire confirmation target clear of the row that opened it, even mid-scroll.
int SettingsList::confirmRow(const ListWindow& list) const {
    const auto it = std::find(rows.begin(), rows.end(), Key::restoreDefaults);
    const int start = int(it - rows.begin()) * ListWindow::rowHeight - list.position();
    for (int row : {2, 3, 0}) {
        if (std::abs(start - row * ListWindow::rowHeight) >= ListWindow::rowHeight)
            return row;
    }
    return 0;
}

} // namespace puck
