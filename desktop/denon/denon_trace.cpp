#include "denon_trace.h"
#include <denon/signal_json.h>
#include <algorithm>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace sim {
using puck::Millis;
namespace {
using Json = nlohmann::json;

template <class T> std::optional<T> field(const Json& fields, const char* name) {
    const auto it = fields.find(name);
    if (it == fields.end() || it->is_null())
        return {};
    return it->get<T>();
}

denon::Reading decode(const Json& row) {
    const auto& z = row.at("zone");
    denon::Reading r{{z.at("on").get<bool>() ? denon::Power::on : denon::Power::standby, z.value("input", ""),
                      field<double>(z, "db"), field<bool>(z, "muted"), z.value("mode", "")},
                     {}};
    if (row.contains("signal") && denon::canReadSignal(r.zone))
        r.signal = readSignalFields(row.at("signal"));
    return r;
}
} // namespace

DenonRecorder::DenonRecorder(const std::filesystem::path& file) {
    if (std::filesystem::exists(file))
        throw std::runtime_error("Choose a new file for this recording.");
    out.open(file, std::ios::app);
    if (!out)
        throw std::runtime_error("Cannot open the Denon recording for writing.");
}

std::string DenonTraceEncoder::line(const std::optional<denon::Reading>& reading, Millis started, Millis at,
                                    bool combined) {
    Json event{{"at_ms", at}, {"read_ms", at - started}};
    if (combined)
        event["combined"] = true;
    if (!reading) {
        event["unavailable"] = true;
    } else {
        const auto& z = reading->zone;
        std::string input = z.input;
        if (!input.empty() && !denon::inputFromName(input)) {
            auto& alias = aliases[input];
            if (alias.empty())
                alias = "Input " + std::to_string(aliases.size());
            input = alias;
        }
        event["zone"] = {{"on", z.power == denon::Power::on},
                         {"input", input},
                         {"db", z.volumeDb},
                         {"muted", z.muted},
                         {"mode", z.listeningMode}};
        if (reading->signal && denon::canReadSignal(z))
            event["signal"] = signalFields(*reading->signal);
    }
    return event.dump(-1, ' ', false, Json::error_handler_t::replace);
}

void DenonRecorder::append(const std::optional<denon::Reading>& reading, Millis started, Millis at) {
    if (!out)
        return;
    out << encoder.line(reading, started, at) << std::endl;
    if (out)
        ++count;
}

void DenonRecorder::label(Dashboard& dashboard) const {
    dashboard.face.observer = out ? "DENON RECORD" : "LOG STOPPED";
    dashboard.hint = out ? "Recording  /  Readings  " + std::to_string(count) + "  /  Close to finish"
                         : "Recording stopped. Receiver monitoring continues.";
}

DenonReplay::DenonReplay(std::istream& source) {
    if (!source)
        throw std::runtime_error("Cannot open the Denon recording.");
    DenonMonitor monitor;
    std::string line;
    while (std::getline(source, line)) {
        try {
            const auto event = Json::parse(line);
            const auto& time = event.at("at_ms");
            const auto& duration = event.at("read_ms");
            if (!time.is_number_unsigned() || !duration.is_number_unsigned() || duration > time)
                throw std::runtime_error("Invalid time.");
            const auto at = time.get<Millis>(), started = at - duration.get<Millis>();
            if (!frames.empty() && started < frames.back().at)
                throw std::runtime_error("Overlapping reads.");
            if (event.value("unavailable", false))
                monitor.failed("Receiver unavailable", at);
            else {
                // The native viewer polls diagnostics separately. Each Webmin poll
                // replaces both zone and diagnostics, even when the signal is absent.
                monitor.record(decode(event), started, at, !event.value("combined", false));
            }
            // Replay backwards without a second implementation of the monitor's expiry rules.
            frames.push_back({at, at - started, monitor});
        } catch (const std::exception&) {
            throw std::runtime_error("Invalid Denon recording at line " + std::to_string(frames.size() + 1));
        }
    }
    if (frames.empty() || source.bad())
        throw std::runtime_error("Empty or unreadable Denon recording.");
}

void DenonReplay::advance(Millis now) {
    if (!paused)
        position += std::min(now - last, frames.back().at - position);
    last = now;
    while (next < frames.size() && frames[next].at <= position)
        ++next;
}

void DenonReplay::restart(Millis now) {
    position = 0;
    next = 0;
    last = now;
    paused = false;
}

void DenonReplay::toggle(Millis now) {
    advance(now);
    if (next == frames.size())
        restart(now);
    else
        paused = !paused;
}

void DenonReplay::step(int delta, Millis now) {
    advance(now);
    const auto index = std::clamp(static_cast<int>(next) - 1 + delta, 0, static_cast<int>(frames.size()) - 1);
    next = index + 1;
    position = frames[index].at;
    paused = true;
}

Dashboard DenonReplay::snapshot(Millis now, const puck::Settings& settings) {
    advance(now);
    auto d = next ? frames[next - 1].monitor.snapshot(position, settings)
                  : denonUnavailable("Connecting", settings);
    d.face.observer = "DENON REPLAY";
    const bool done = next == frames.size();
    if (d.connected) {
        d.status = done ? "Replay complete" : paused ? "Paused" : "Replaying";
        const auto* zone = frames[next - 1].monitor.currentZone(position);
        if (zone->power == denon::Power::on && d.face.video.empty())
            d.note = "Recorded main zone";
    } else {
        d.note = next ? "Offline  /  No valid reading" : "Waiting for first reading";
        if (!next)
            d.status = "Replay ready";
    }
    const auto action = done ? "restart" : paused ? "play" : "pause";
    if (d.extraRows[0].label.empty())
        d.extraRows = {PanelRow{"Network", "Offline"},
                       {"Wheel", "Step one read"},
                       {"Left / Right", "Previous / Next"},
                       {"Home", "Restart replay"}};
    const auto ms = std::to_string(1000 + position % 1000).substr(1);
    d.hint = std::to_string(position / 1000) + "." + ms + " s   /   " + std::to_string(next) + " of " +
             std::to_string(frames.size()) + "   /   Space " + action + "   /   Wheel to step";
    return d;
}
} // namespace sim
