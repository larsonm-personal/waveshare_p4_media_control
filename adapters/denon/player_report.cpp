#include "player_report.h"
#include "denon_poll.h"

namespace puck {
bool PlayerReport::fresh(Millis now) const {
    constexpr Millis expiry = 6000;
    const auto age = now - clock.sampledAt;
    return age < expiry && readMs < expiry - age;
}

PlayerMatch PlayerReport::match(const DenonPoll& receiver, std::string_view input, Millis now) const {
    const auto* zone = receiver.currentZone(now);
    if (!zone || !denon::canReadSignal(*zone) || zone->input != input)
        return PlayerMatch::otherInput;
    if (!fresh(now))
        return PlayerMatch::expired;
    // A read started before a change cannot follow the input away and back.
    const auto since = receiver.inputSince();
    if (clock.sampledAt <= since || clock.sampledAt - since <= readMs)
        return PlayerMatch::waiting;
    if (hdmiInactive)
        return PlayerMatch::inactive;
    return status.empty() ? PlayerMatch::idle : PlayerMatch::attached;
}

void PlayerReport::showClock(Face& face, Millis now) const {
    // Hold unknown rates and stop at the end, even at high playback speeds.
    auto sample = clock;
    if (clock.playing && rate > 0 && clock.duration > clock.position) {
        const double advance = (now - clock.sampledAt) * rate;
        const auto remaining = clock.duration - clock.position;
        sample.position += advance >= remaining ? remaining : static_cast<Millis>(advance);
    }
    face.showPlayback(sample, sample.sampledAt);
}

void PlayerReport::showOnReceiver(Face& face, Millis now) const {
    showClock(face, now);
    face.audio = notice.empty() ? status : status + "  /  " + notice;
    if (audioOnly ? face.settings.showAudio : face.settings.showVideo)
        face.mediaFormat = format;
}
} // namespace puck
