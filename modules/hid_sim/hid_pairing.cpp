#include "hid_pairing.h"
#include <utility>

namespace sim {
using puck::Key;
using Usage = media_keys::Key;

const char* peerName(Peer peer) {
    switch (peer) {
    case Peer::phone:
        return "Phone";
    case Peer::shield:
        return "Shield";
    case Peer::clicker:
        return "Clicker";
    default:
        return "None";
    }
}

const char* keyName(Usage button) {
    switch (button) {
    case Usage::playPause:
        return "Play / Pause";
    case Usage::next:
        return "Next";
    case Usage::previous:
        return "Previous";
    default:
        return "Released";
    }
}

void HidPairing::devices(std::string text) {
    current = Page::devices;
    selected = Peer::none;
    message = std::move(text);
    expires = 0;
}

void HidPairing::close() {
    devices();
    current = Page::closed;
}

void HidPairing::toggle(Peer device) {
    auto& state = bonds[static_cast<unsigned>(device)];
    if (state == Bond::missing)
        return;
    state = state == Bond::saved ? Bond::offline : Bond::saved;
}

bool HidPairing::expire(puck::Millis now) {
    if (!expires || now < expires)
        return false;
    devices("Pairing timed out");
    return true;
}

void HidPairing::request(bool sameCode) {
    if (current != Page::discover)
        return;
    current = Page::compare;
    matches = sameCode;
    message = "Compare both codes";
}

const char* HidPairing::comparison() const {
    if (current != Page::compare)
        return "";
    return matches ? "481 260" : "482 160";
}

void HidPairing::testClicker(std::optional<Usage> key) {
    if (current != Page::test)
        return;
    if (!key || *key == Usage::up) {
        message = "Try a media key";
        return;
    }
    physical = *key;
    if (bond(Peer::clicker) == Bond::saved) {
        current = Page::details;
        expires = 0;
        message = "Button changed";
    } else {
        bonds[static_cast<unsigned>(Peer::clicker)] = Bond::saved;
        devices("Clicker linked");
    }
}

void HidPairing::choose(Key key, puck::Millis now) {
    if (expire(now))
        return;
    if (current == Page::details && selected == Peer::clicker && bond(selected) == Bond::saved &&
        key == Key::row4) {
        current = Page::test;
        expires = now + 60000;
        message = "Test one button";
        return;
    }
    if (key == Key::back || key == Key::row4) {
        if (current == Page::devices)
            close();
        else if (current == Page::test && bond(selected) == Bond::saved) {
            current = Page::details;
            expires = 0;
            message = "Button unchanged";
        } else if (current == Page::forget)
            current = Page::details;
        else
            devices(pending() ? "Pairing canceled" : "Choose a device");
        return;
    }
    if (current == Page::devices) {
        if (key == Key::row1)
            selected = Peer::phone;
        else if (key == Key::row2)
            selected = Peer::shield;
        else if (key == Key::row3)
            selected = Peer::clicker;
        else
            return;
        if (bond(selected) != Bond::missing) {
            current = Page::details;
            message = "Manage link";
        } else {
            expires = now + 60000;
            const bool input = selected == Peer::clicker;
            current = input ? Page::scan : Page::discover;
            message = input ? "Scanning nearby" : "Visible as Media Puck";
        }
        return;
    }
    const auto slot = static_cast<unsigned>(selected);
    if (current == Page::scan && key == Key::row2) {
        current = Page::test;
        message = "Test one button";
    } else if (current == Page::compare && key == Key::row3) {
        if (matches)
            bonds[slot] = Bond::saved;
        devices(matches ? std::string(peerName(selected)) + " paired" : "Code mismatch");
    } else if (current == Page::details) {
        if (key == Key::row1)
            toggle(selected);
        if (key == Key::row2 && selected == Peer::clicker)
            action = action == Usage::playPause ? Usage::next
                     : action == Usage::next    ? Usage::previous
                                                : Usage::playPause;
        if (key == Key::row3)
            current = Page::forget;
    } else if (current == Page::forget && key == Key::row3) {
        bonds[slot] = Bond::missing;
        if (selected == Peer::clicker) {
            physical = Usage::up;
            action = Usage::playPause;
        }
        devices("Device forgotten");
    }
}

puck::Menu HidPairing::menu(Peer active, puck::Millis now) const {
    puck::Menu m;
    auto& r = m.rows;
    const std::string name = peerName(selected);
    if (pending())
        r[3] = {"Cancel", std::to_string(secondsLeft(now)) + " s left", true};
    auto device = [&](Peer peer, const char* detail) {
        const auto saved = bond(peer);
        const char* state = saved == Bond::missing                    ? "Pair"
                            : saved == Bond::offline                  ? "Offline"
                            : peer == active || peer == Peer::clicker ? "Linked"
                                                                      : "Saved";
        return puck::MenuRow{peerName(peer), std::string(state) + "   /   " + detail, true};
    };
    switch (current) {
    case Page::devices:
        m.title = "Bluetooth";
        r[0] = device(Peer::phone, "Control music");
        r[1] = device(Peer::shield, "Control video");
        r[2] = device(Peer::clicker, "Use as input");
        r[3] = {"Player", "Try the center button", true};
        break;
    case Page::discover:
        m.title = "Pair " + name;
        r[0] = {"Open Bluetooth", name + "   /   Add a device"};
        r[1] = {"Select Media Puck", "Choose puck on your device"};
        r[2] = {"Compare numbers", "Check both screens before pairing"};
        break;
    case Page::compare:
        m.title = "Pair " + name;
        r[0] = {"Check both screens", "Does the number match?"};
        r[1] = {"481 260", "Code on this puck"};
        r[2] = {"Codes match", "Allow media keys", true};
        r[3].title = "Reject";
        break;
    case Page::scan:
        m.title = "Add clicker";
        r[0] = {"Start pairing", "Use the button on the clicker"};
        r[1] = {"Media clicker", "Nearby   /   Bluetooth LE", true};
        r[2] = {"Input only", "Choose the device you recognize"};
        break;
    case Page::test:
        m.title = "Test clicker";
        r[0] = {"Pick a button", "Try a clicker media key"};
        r[1] = {"Test only", "This press stays on the puck"};
        r[2] = {bond(selected) == Bond::saved ? "Keep action" : "Default action", keyName(action)};
        break;
    case Page::details: {
        m.title = name;
        const bool input = selected == Peer::clicker;
        const bool offline = bond(selected) == Bond::offline;
        if (!input && selected != active)
            r[0] = {offline ? "Enable link" : "Disable link", "Keep saved pairing", true};
        else
            r[0] = {offline ? "Reconnect" : "Disconnect", offline ? "Resume this link" : "Keep saved pairing",
                    true};
        if (input)
            r[1] = {"Button action", std::string(keyName(physical)) + "  >  " + keyName(action), true};
        else
            r[1] = {"Media keys only", "Volume stays on the receiver"};
        r[2] = {"Forget device", "Remove this pairing", true};
        if (input && !offline)
            r[3] = {"Change button", "Keep this action", true};
        else
            r[3] = {"All devices", "Manage other links", true};
        break;
    }
    case Page::forget:
        m.title = "Forget " + name + "?";
        r[0] = {"Remove pairing", "You will need to pair again"};
        r[1] = {"Other devices", "Their links stay saved"};
        r[2] = {"Forget", name, true};
        r[3] = {"Keep device", "Go back", true};
        break;
    case Page::closed:
        break;
    }
    return m;
}
} // namespace sim
