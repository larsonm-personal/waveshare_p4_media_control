#pragma once
#include "puck.h"
#include <media_keys.h>
#include <optional>

namespace sim {
// The simulator uses three fixed identities. These names and example codes
// never go to a radio or into a settings file.
enum class Peer { none, phone, shield, clicker };
enum class Bond { missing, saved, offline };
const char* peerName(Peer peer);
const char* keyName(media_keys::Key button);

class HidPairing {
public:
    enum class Page { closed, devices, discover, compare, scan, test, details, forget };
    Page page() const { return current; }
    Peer peer() const { return selected; }
    bool open() const { return current != Page::closed; }
    bool pending() const { return expires != 0; }
    puck::Millis secondsLeft(puck::Millis now) const {
        return now < expires ? (expires - now + 999) / 1000 : 0;
    }
    Bond bond(Peer device) const { return bonds[static_cast<unsigned>(device)]; }
    media_keys::Key trigger() const { return physical; }
    media_keys::Key button() const { return action; }
    const std::string& status() const { return message; }
    void devices(std::string text = "Choose a device");
    void close();
    void toggle(Peer device);
    void choose(puck::Key key, puck::Millis now);
    void request(bool sameCode);
    const char* comparison() const;
    void testClicker(std::optional<media_keys::Key> key);
    bool expire(puck::Millis now);
    puck::Menu menu(Peer active, puck::Millis now) const;

private:
    Page current = Page::devices;
    Peer selected = Peer::none;
    std::array<Bond, 4> bonds{};
    media_keys::Key physical = media_keys::Key::up;
    media_keys::Key action = media_keys::Key::playPause;
    std::string message = "Choose a device";
    bool matches = false;
    puck::Millis expires = 0;
};
} // namespace sim
