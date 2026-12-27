#include "hid_demo.h"

namespace sim {
void HidDemo::press(puck::Key key, Tool tool, puck::Millis now) {
    switch (tool) {
    case Tool::bluetooth:
        return dial.simulate(HidEvent::bluetooth, now);
    case Tool::lan:
        return dial.simulate(HidEvent::lan, now);
    case Tool::phone:
        return dial.simulate(HidEvent::phone, now);
    case Tool::shield:
        return dial.simulate(HidEvent::shield, now);
    case Tool::pairRequest:
        return dial.simulate(HidEvent::pairRequest, now);
    case Tool::badCode:
        return dial.simulate(HidEvent::badCode, now);
    case Tool::clickerTap:
        return dial.simulate(HidEvent::clickerTap, now);
    case Tool::holdKey:
        return dial.simulate(HidEvent::holdKey, now);
    case Tool::clickerLink:
        return dial.simulate(HidEvent::clickerLink, now);
    case Tool::playerLink:
        return dial.simulate(HidEvent::playerLink, now);
    case Tool::testPlay:
        return dial.simulate(HidEvent::testPlay, now);
    case Tool::testNext:
        return dial.simulate(HidEvent::testNext, now);
    case Tool::testPrevious:
        return dial.simulate(HidEvent::testPrevious, now);
    case Tool::testVolume:
        return dial.simulate(HidEvent::testVolume, now);
    default:
        dial.press(key, now);
    }
}

Dashboard HidDemo::snapshot(puck::Millis now) const {
    Dashboard d{};
    auto h = dial.show(d.face, now);
    d.hidDemo = HidIndicators{h.lan,  h.requesting,  h.testing,  h.clickerSaved, h.clickerOn,
                              h.held, h.playerSaved, h.playerOn, h.peer,         h.comparison};
    d.rows = {PanelRow{"Denon", std::move(h.input)},
              {"Clicker", std::move(h.clicker)},
              {"Key target", std::move(h.target)},
              {"Last key", std::move(h.lastKey)}};
    d.status = std::move(h.status);
    d.note = std::move(h.note);
    d.retry = h.retry;
    if (d.face.view == puck::View::browser)
        d.hint = h.testing ? "Simulated clicker. Volume keys are ignored."
                           : "Offline pairing. All devices and codes are simulated.";
    else if (!h.lan && h.shieldKeys)
        d.hint = "Direct Shield navigation. Tap Done to stop.";
    else if (!h.lan)
        d.hint = d.face.remote == puck::RemoteState::active
                     ? "Bluetooth media keys only. Exit remote to stop sending."
                     : "Choose a remote on the dial. Volume and scenes are unavailable.";
    else
        d.hint = h.held ? "Release the clicker before sending another key."
                 : d.face.controls.playback
                     ? "Tap the center or try Clicker tap. The dial controls the Denon."
                     : "Pair a phone or Shield, then choose its scene.";
    return d;
}
} // namespace sim
