#include "puck.h"
#include <algorithm>

namespace puck {
Key Face::homeAction(Key key) const {
    if (const auto role = handsetSlot(key); role < handsets.size())
        return handsets[role] ? key : Key::none;
    switch (key) {
    case Key::mute:
    case Key::quieter:
    case Key::louder:
        return controls.volume ? key : Key::none;
    case Key::fullRemote:
        return hasHandsets() ? key : Key::none;
    case Key::screenOff:
    case Key::home:
    case Key::favorites:
    case Key::pageBack:
    case Key::scenes:
    case Key::settings:
        return key;
    case Key::navHome:
    case Key::navBack:
    case Key::playerKeypad:
        return controls.navigation && playerFilter.allows(key) ? key : Key::none;
    case Key::irTop:
    case Key::irRight:
    case Key::irBottom:
    case Key::irLeft:
        return activeRing().labels[irSlot(key)].empty() ? Key::none : key;
    case Key::equipmentTop:
    case Key::equipmentRight:
    case Key::equipmentBottom:
    case Key::equipmentLeft:
        return equipmentBlock[equipmentSlot(key)] ? Key::none : key;
    case Key::scene1:
    case Key::scene2:
    case Key::scene3:
    case Key::scene4:
        return sceneAction(key);
    case Key::playOnly:
    case Key::pauseOnly:
    case Key::play:
    case Key::previous:
    case Key::next:
        return controls.playback && playerFilter.allows(key) ? key : Key::none;
    default:
        return Key::none;
    }
}

void Face::showDb(double db, double maximum, double minimum) {
    volume = dbText(db);
    units = "dB";
    const double percent = maximum > minimum ? (db - minimum) * 100 / (maximum - minimum) : 0;
    level = static_cast<int>(std::clamp(percent, 0.0, 100.0));
}

void Face::showPlayback(const Playback& sample, Millis now) {
    playbackKnown = true;
    const auto position = sample.positionAt(now);
    playing = sample.playing && (!sample.duration || position < sample.duration);
    if (!sample.duration) {
        elapsedSeconds = remainingSeconds = 0;
        time.clear();
        progress = -1;
        return;
    }
    elapsedSeconds = position / 1000;
    remainingSeconds = (sample.duration - position + 999) / 1000;
    progress = static_cast<int>(100.0 * position / sample.duration);
    refreshPlaybackTime();
}

void Face::refreshPlaybackTime() {
    if (progress < 0)
        return;
    const auto seconds = settings.elapsed ? elapsedSeconds : remainingSeconds;
    time = (settings.elapsed ? "" : "-") + std::to_string(seconds / 60) + (seconds % 60 < 10 ? ":0" : ":") +
           std::to_string(seconds % 60);
}

void Power::update(Millis now, bool roomActive, const Settings& cfg) {
    if (screen == Screen::asleep)
        return;
    if (roomActive)
        lastActivity = now;
    if (allowSleep && now - lastActivity >= cfg.sleepAfter)
        screen = Screen::asleep;
    else if (now - lastInput >= cfg.darkAfter)
        screen = Screen::dark;
}

bool Power::accept(Millis now, Key key, bool detent) {
    if (screen == Screen::asleep && key != Key::power)
        return false;
    const bool lit = screen == Screen::awake;
    screen = Screen::awake;
    lastInput = lastActivity = now;
    return detent || (lit && key != Key::power && key != Key::motion && key != Key::wake);
}
} // namespace puck
