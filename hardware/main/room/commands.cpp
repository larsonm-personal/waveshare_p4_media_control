#include "equipment.h"
#include <denon/esp_idf.h>
#include <denon/signal_json.h>
#include <chrono>

namespace live_room {
namespace {
using namespace denon;

Json zoneStatus(const Reading& status, const std::string& model) {
    const auto& zone = status.zone;
    Json value{{"on", zone.power == Power::on}, {"model", model}};
    if (zone.power == Power::standby)
        return value;
    value["input"] = zone.input;
    value["sound"] = zone.listeningMode;
    if (zone.volumeDb)
        value["db"] = *zone.volumeDb;
    if (zone.muted)
        value["muted"] = *zone.muted;
    if (status.signal)
        value["signal"] = sim::signalFields(*status.signal);
    if (const auto* issue = compressionBlock(status, Compression::automatic))
        value["compression_limit"] = issue;
    return value;
}

std::optional<Command> command(const Json& data) {
    const auto key = data.at("key").get<std::string>();
    if (key == "volume") {
        const auto db = data.at("db").get<double>();
        if (db > data.at("ceiling_db").get<double>())
            return {};
        return SetVolume{db};
    }
    if (key == "mute")
        return SetMute{data.at("muted").get<bool>()};
    if (key == "input")
        return parseSetting(key, data.at("input").get<std::string>());
    const auto value = data.value("value", "");
    if (key == "power") {
        if (value == "on")
            return Power::on;
        if (value == "off")
            return Power::standby;
        return {};
    }
    if (key == "menu")
        return parseMenuKey(value);
    return parseSetting(key, value);
}
class Receiver final : public Driver {
    std::unique_ptr<EspReceiver> avr;
    std::string model;
    unsigned delay{}, revision{};
    std::optional<Reading> previous;
    Time diagnostics{};
    void observe(Observation& sample, std::optional<Reading> reading, Time start, bool zoneOnly = false) {
        const bool same = previous && reading && sameSignalSource(previous->zone, reading->zone);
        if (!same && (previous || reading))
            ++revision;
        if (zoneOnly && same) {
            reading->signal = std::move(previous->signal);
        } else {
            diagnostics = reading && reading->signal ? start : 0;
        }
        if (!reading || !reading->signal)
            diagnostics = 0;
        previous = std::move(reading);
        sample = {};
        sample.sampled = start;
        sample.received = nowMs();
        sample.source = revision;
        sample.signalAt = diagnostics;
        if (!previous) {
            sample.value = {{"error", "Receiver unavailable. Power unknown."}};
            delay = 4000;
            return;
        }
        sample.value = zoneStatus(*previous, model);
        if (previous->zone.power == Power::on)
            sample.keys = {"input", "volume_up", "volume_down", "mute", "compression", "menu"};
        // A stream of level-only reads must not starve diagnostics forever.
        delay = zoneOnly && (!diagnostics || sample.received - diagnostics >= 3000) ? 250 : 2000;
    }
    Response send(const Job& job) {
        Response reply;
        if (job.data.at("key") == "level_read") {
            reply.delivery = "read";
            return reply;
        }
        const auto goal = command(job.data);
        const auto shown = sim::readDenon(job.shown);
        const auto now = nowMs();
        if (!goal || !shown || job.expires <= now || cancelled())
            return reply;
        const auto due = std::chrono::steady_clock::now() + std::chrono::milliseconds(job.expires - now);
        if (std::holds_alternative<Compression>(*goal) && !shown->signal)
            return reply;
        const auto result = avr->sendIfUnchanged(*goal, shown->zone, due, cancelled,
                                                 shown->signal ? &*shown->signal : nullptr);
        if (result == SendResult::acknowledged)
            reply.delivery = "sent";
        if (result == SendResult::uncertain)
            reply.delivery = "uncertain";
        return reply;
    }

public:
    void reset(const Json& config) override {
        avr.reset();
        previous.reset();
        diagnostics = 0;
        ++revision;
        delay = 0;
        if (config.empty())
            return;
        model = config.at("model").get<std::string>();
        avr = std::make_unique<EspReceiver>(config.at("host").get<std::string>(), model);
    }
    unsigned period() const override { return delay; }
    Response run(const Job& job, Observation& sample) override {
        Response reply;
        if (job.op == Op::pair) {
            EspReader probe(job.data.at("host").get<std::string>(), job.data.at("model").get<std::string>());
            if (!probe.readZone())
                reply.error = "Cannot verify this receiver. Check the address and model.";
            else
                reply.save = job.data;
            return reply;
        }
        if (!avr)
            return reply;
        if (job.op == Op::inputs) {
            for (const auto& entry : avr->readInputs())
                reply.value[entry.source] = {
                    {"label", entry.label}, {"visible", entry.visible}, {"hdmi_port", entry.hdmiPort}};
            return reply;
        }
        if (job.op == Op::send)
            reply = send(job);
        const auto start = nowMs();
        const auto key = job.data.value("key", "");
        const bool level = key == "volume" || key == "mute" || key == "level_read";
        if (level || job.op == Op::route) {
            auto zone = avr->readZone();
            const auto exact = puck::abi::readLevel(zone ? &*zone : nullptr);
            std::optional<Reading> reading;
            if (zone) {
                if (job.op == Op::route && zone->power == Power::on && !zone->input.empty())
                    reply.delivery = "checked";
                reading = Reading{std::move(*zone), {}};
            }
            observe(sample, std::move(reading), start, true);
            // Pin the solicited result at its origin, independently of the background poll slot.
            if (job.level.operation)
                reply.evidence = {job.level.operation, start, start, sample.received, exact};
        } else
            observe(sample, avr->read(), start);
        return reply;
    }
};
} // namespace
std::unique_ptr<Driver> receiverDriver() {
    return std::make_unique<Receiver>();
}
} // namespace live_room
