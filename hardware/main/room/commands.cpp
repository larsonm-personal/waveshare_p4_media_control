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
    unsigned delay{};
    void observe(Observation& sample, const std::optional<Reading>& reading, Time start) {
        sample = {};
        sample.sampled = start;
        if (!reading) {
            sample.value = {{"error", "Receiver unavailable. Power unknown."}};
            delay = 4000;
            return;
        }
        sample.value = zoneStatus(*reading, model);
        if (reading->zone.power == Power::on)
            sample.keys = {"input", "volume_up", "volume_down", "mute", "compression", "menu"};
        delay = 2000;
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
        const auto result = avr->sendIfUnchanged(*goal, shown->zone, due);
        if (result == SendResult::acknowledged)
            reply.delivery = "sent";
        if (result == SendResult::uncertain)
            reply.delivery = "uncertain";
        return reply;
    }

public:
    void reset(const Json& config) override {
        avr.reset();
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
            const auto zone = avr->readZone();
            const auto last = sim::readDenon(job.shown);
            std::optional<Reading> reading;
            if (zone) {
                if (job.op == Op::route && zone->power == Power::on && !zone->input.empty())
                    reply.delivery = "checked";
                reading = Reading{*zone, {}};
                if (last && sameSignalSource(last->zone, *zone))
                    reading->signal = last->signal;
            }
            observe(sample, reading, start);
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
