#include "puck.h"
#include <algorithm>
#include <cstdlib>
#include <initializer_list>

namespace puck {
namespace {
Millis nextTimer(Millis current, std::initializer_list<Millis> choices, Millis min, Millis max) {
    const auto valid = [=](Millis value) { return value >= min && value <= max; };
    auto next = std::find_if(choices.begin(), choices.end(),
                             [&](Millis value) { return valid(value) && value > current; });
    if (next == choices.end())
        next = std::find_if(choices.begin(), choices.end(), valid);
    return next == choices.end() ? current : *next;
}
} // namespace

void Settings::cycle(Key option) {
    constexpr Millis second = 1000, minute = 60 * second, hour = 60 * minute;
    switch (option) {
    case Key::screenTimeout:
        darkAfter =
            nextTimer(darkAfter, {15 * second, 30 * second, minute, 2 * minute, 5 * minute}, 0, sleepAfter);
        break;
    case Key::sleepTimeout:
        sleepAfter = nextTimer(sleepAfter, {15 * minute, 30 * minute, hour, 2 * hour, 4 * hour, 8 * hour},
                               darkAfter, 24 * hour);
        break;
    case Key::timeDisplay:
        elapsed = !elapsed;
        break;
    case Key::volumeTicks:
        volumeRing = !volumeRing;
        break;
    case Key::audioInfo:
        showAudio = !showAudio;
        break;
    case Key::videoInfo:
        showVideo = !showVideo;
        break;
    default:
        break;
    }
}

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

void Face::openPage(View next) {
    if (view == View::home || next == View::home)
        history.clear();
    if (next == view)
        return;
    // Revisiting a page closes the loop instead of stacking duplicate entries.
    const auto previous = std::find(history.begin(), history.end(), next);
    if (previous != history.end())
        history.erase(previous, history.end());
    else if (next != View::home && (view == View::scenes || view == View::settings || view == View::keypad))
        history.push_back(view);
    view = next;
}

bool Face::displayKey(Key key) {
    switch (key) {
    case Key::home:
        openPage(View::home);
        break;
    case Key::scenes:
        openPage(View::scenes);
        break;
    case Key::settings:
        openPage(View::settings);
        break;
    case Key::networkInfo:
        if (view != View::settings || !network)
            return false;
        openPage(View::network);
        break;
    case Key::playerKeypad:
        if (controls.navigation)
            openPage(View::keypad);
        break;
    case Key::pageBack:
        openPage(history.empty() || (history.back() == View::keypad && !controls.navigation)
                     ? View::home
                     : history.back());
        break;
    case Key::scrollUp:
    case Key::scrollDown:
        if (view != View::settings)
            return false;
        list.scroll(key == Key::scrollUp ? -1 : 1);
        break;
    case Key::screenTimeout:
    case Key::sleepTimeout:
    case Key::timeDisplay:
    case Key::volumeTicks:
    case Key::audioInfo:
    case Key::videoInfo:
        if (view != View::settings)
            return false;
        settings.cycle(key);
        if (displaySave != DisplaySave::hidden)
            displaySave = DisplaySave::ready;
        break;
    default:
        return false;
    }
    return true;
}
} // namespace puck
