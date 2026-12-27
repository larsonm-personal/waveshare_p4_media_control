#include "board_receiver.h"
#include "player_samples.h"
#include <dial_defaults.h>
#include <utility>

namespace trial {
namespace {
puck::DenonDial makeDial(puck::Millis now) {
    const auto defaults = sim::factoryDial();
    return puck::DenonDial(now, defaults.settings, defaults.pages);
}

std::string describe(const denon::Zone* zone) {
    if (!zone)
        return "Denon unavailable";
    if (zone->power == denon::Power::standby)
        return "Denon standby";
    std::string text = "Denon on, " + zone->input;
    if (zone->volumeDb)
        text += ", " + puck::dbText(*zone->volumeDb) + " dB";
    if (zone->muted)
        text += *zone->muted ? ", muted" : ", unmuted";
    return text;
}

std::string describeSignal(const denon::Reading& reading) {
    if (!denon::canReadSignal(reading.zone))
        return {};
    if (!reading.signal)
        return "Denon signal unavailable";
    const auto& signal = *reading.signal;
    std::string text = "Denon signal " + signal.codec;
    if (!signal.sampleRate.empty())
        text += " " + signal.sampleRate;
    if (!signal.hdmiIn.empty())
        text += ", HDMI in " + signal.hdmiIn;
    if (!signal.hdmiOut.empty())
        text += ", out " + signal.hdmiOut;
    return text;
}
} // namespace

BoardReceiver::BoardReceiver(puck::Millis now) : dial(makeDial(now)) {
    startReceiver();
}

bool BoardReceiver::tick(puck::Millis now) {
    const bool hadPlayer = dial.hasPlayer();
    bool redraw = dial.tick(now);
    if (hadPlayer && !dial.hasPlayer())
        log.line(now, dial.poll.currentZone(now) ? "Player report expired" : "Receiver reading expired");
    if (const auto* line = console.poll()) {
        if (auto reply = request(line))
            queued = reply;
        else if (auto sample = playerSample(line, now)) {
            const auto match = dial.observe(sample->input, std::move(sample->report), now);
            std::string text = std::string(sample->label) + " on " + sample->input;
            if (match == puck::PlayerMatch::otherInput)
                text += " ignored. Check receiver input";
            else if (match == puck::PlayerMatch::waiting)
                text += " ignored. Waiting for a fresh report";
            log.line(now, text);
            redraw = true;
        }
    }
    auto response = pollReceiver();
    if (response.held)
        log.line(now, readingSignal ? "Signal reply held" : "Main zone reply held");
    if (response.complete) {
        const auto signal = readingSignal && response.reading ? describeSignal(*response.reading) : "";
        dial.finish(std::move(response.reading), now);
        const auto* zone = dial.poll.currentZone(now);
        const auto status = describe(zone);
        if (status != previous)
            log.line(now, status);
        previous = status;
        if (zone && !signal.empty()) {
            if (signal != previousSignal)
                log.line(now, signal);
            previousSignal = signal;
        }
        redraw = true;
    }
    if (dial.pending())
        return redraw;
    if (queued) {
        log.line(now, "Reading Denon main zone over HTTP");
        previous.clear();
        previousSignal.clear();
        dial.poll.refresh();
    }
    if (dial.poll.due(now)) {
        auto details = dial.poll.detailRequest();
        readingSignal = details.has_value();
        dial.begin(now);
        requestPoll(queued, std::move(details));
        queued.reset();
    }
    return redraw;
}
} // namespace trial
