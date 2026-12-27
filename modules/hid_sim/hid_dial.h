#pragma once
#include "hid_pairing.h"
#include "shield_navigation.h"
#include <demo_dial.h>
#include <clicker.h>

namespace sim {
// Inputs from the simulated peers and network. Dial gestures use press/turn.
enum class HidEvent {
    bluetooth,
    lan,
    receiver,
    handheld,
    followPlayer,
    keyboardOff,
    keypad,
    phone,
    shield,
    pairRequest,
    badCode,
    clickerTap,
    holdKey,
    clickerLink,
    playerLink,
    testPlay,
    testNext,
    testPrevious,
    testVolume
};

struct HidState {
    bool lan{}, receiver{}, requesting{}, testing{}, retry{};
    bool shieldKeys{}, shieldLink{};
    bool clickerSaved{}, clickerOn{}, held{};
    bool playerSaved{}, playerOn{};
    std::string peer, comparison;
    std::string status, note, input, clicker, target, lastKey;
};

class HidDial {
public:
    explicit HidDial(puck::OutputLog log = {}, puck::Millis now = 0);
    bool update(puck::Millis now);
    void press(puck::Key key, puck::Millis now);
    void simulate(HidEvent event, puck::Millis now);
    void keyboard(unsigned usage, puck::Millis now);
    bool turn(int steps, puck::Millis now);
    HidState show(puck::Face& face, puck::Millis now) const;

private:
    bool sync(puck::Millis now);
    bool canFollow(puck::Millis now) const;
    Peer active(puck::Millis now) const;
    Peer linkControl(puck::Millis now) const;
    void navigate(puck::Key key, puck::Millis now, bool keyboard);
    void connectPhone();
    void receive(std::uint8_t value, puck::Millis now);
    void showRemote(puck::Face& face, puck::Millis now) const;
    void deliver(media_keys::Report report, puck::Millis now);
    DemoDial room;
    HidPairing pairing;
    media_keys::Router keys;
    media_keys::Clicker clicker;
    ShieldNavigation shield;
    Peer direct = Peer::none;
    Peer linked = Peer::none;
    media_keys::Report last;
    puck::Millis lastPress = 0, disconnectedAt = 0, lastTick = 0;
    unsigned presses = 0, releases = 0;
};
} // namespace sim
