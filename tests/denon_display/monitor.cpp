#include "monitor.h"
#include "player_samples.h"
#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <utility>

namespace trial {
using namespace puck;

Monitor::Monitor(dial_test::Surface::Frame& frame)
    : screen(frame, [this](Key key) {
          dial.press(key, now);
          screen.show(face());
      }) {
    dial.power.allowSleep = false;
    screen.onSettingsScroll([this](int pixels) {
        dial.power.accept(now, Key::none);
        dial.face.list.scrollPixels(pixels);
        screen.show(face());
    });
}

void Monitor::begin() {
    dial.begin(now);
}

void Monitor::finish(std::optional<denon::Reading> result) {
    dial.finish(std::move(result), now, false); // One combined read per test command.
    screen.show(face());
}

void Monitor::input(const char* command) {
    if (auto sample = playerSample(command, now + 1)) {
        ++now; // Sampled after the selected input was first observed.
        dial.observe(sample->input, std::move(sample->report), now);
    } else if (!std::strncmp(command, "wait ", 5)) {
        now += std::strtoul(command + 5, nullptr, 10);
        dial.tick(now);
    } else if (!std::strcmp(command, "expire")) {
        now += denonExpiry;
        dial.tick(now);
    } else if (*command == 'b') {
        dial.power.screen = Screen::dark;
        dial.tick(now);
    } else if (*command == 'k') {
        dial.turn(int(std::clamp(std::strtol(command + 1, nullptr, 10), -240L, 240L)), now);
    } else {
        screen.touchCommand(command);
        return;
    }
    screen.show(face());
}

std::string Monitor::state() const {
    const auto& f = face();
    const char* page = f.screen == Screen::dark ? "Dark" : f.scrolling() ? "Settings" : "Home";
    const auto* zone = dial.poll.currentZone(now);
    const bool on = zone && zone->power == denon::Power::on;
    const char* status = on ? "On" : zone ? "Standby" : f.warning ? "Expired" : "Offline";
    const char* mute = !on || !zone->muted ? "--" : f.muted ? "Muted" : "Unmuted";
    return std::to_string(screen.revision()) + " " + page + " " + (on ? f.source : "--") + " " + f.volume +
           " " + status + " " + mute + " " + std::to_string(f.list.first) +
           (pending() ? " Pending" : " Idle");
}
} // namespace trial
