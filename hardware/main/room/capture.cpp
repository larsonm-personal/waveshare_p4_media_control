#include "room.h"
#include <heos/observer.h>

namespace live_room {
namespace {
class HeosReader final : public Driver {
    std::optional<heos::Observer> client;
    Time until{};

public:
    void reset(const Json& data) override {
        client.reset();
        until = 0;
        if (data.empty())
            return;
        if (client.emplace().open(data.at("host").get<std::string>()))
            until = nowMs() + 5000;
        else
            client.reset();
    }
    unsigned period() const override { return client ? 100 : 0; }
    Response run(const Job&, Observation& sample) override {
        try {
            if (client && client->poll()) {
                const auto& event = client->reading();
                if (!event.is_null()) {
                    sample = {.value = event, .sampled = nowMs()};
                    if (event.at("state") == "NO_MATCH")
                        client.reset();
                    return {};
                }
                if (nowMs() < until)
                    return {};
            }
        } catch (const std::exception&) {
        }
        client.reset();
        sample.value = {{"state", "UNAVAILABLE"}};
        sample.sampled = nowMs();
        return {};
    }
};
} // namespace

void Capture::start(const std::string& user, const std::string& address, bool heos) {
    if (heos && !started) {
        monitor.start("HEOS", std::make_unique<HeosReader>());
        started = true;
    }
    owner = user;
    compare = heos ? address : "";
    apply(PK_MONITOR_START, nowMs(), 0, heos);
}
void Capture::apply(uint32_t event, Time now, Time sampled, uint32_t value) {
    window = dial->monitor({{}, sampled, event, value}, now);
}
void Capture::observe(const Observation& sample, Time now) {
    if (!active() || finished() || !sample.sampled)
        return;
    tick(now);
    if (!active() || finished())
        return;
    const auto power = !sample.value.contains("on")        ? PK_POWER_UNKNOWN
                       : sample.value.at("on").get<bool>() ? PK_POWER_ON
                                                           : PK_POWER_OFF;
    apply(PK_MONITOR_RECEIVER, now, sample.sampled, power);
    if (window.samples > samples.size()) {
        if (samples.empty() && !compare.empty())
            monitor.configure({{"host", compare}});
        flush();
        const auto value = sim::readDenon({{"denon", sample.value}});
        samples.push_back(encoder.line(value, sample.sampled - window.origin, now - window.origin, true));
    }
    if (finished())
        stopComparison();
}
void Capture::flush() {
    if (compare.empty() || samples.empty())
        return;
    auto row = Json::parse(samples.back());
    row["heos"] = std::exchange(changes, Json::array());
    samples.back() = row.dump();
}
void Capture::tick(Time now) {
    if (!active())
        return;
    if (now >= window.expires) {
        discard();
        return;
    }
    if (finished())
        return;
    if (now >= window.until) {
        finish();
        return;
    }
    if (compare.empty() || samples.empty() || window.changes >= PK_MONITOR_LIMIT_CHANGES)
        return;
    Observation current;
    std::optional<Completion> unused;
    if (!monitor.read(current, unused) || !current.sampled || current.value == last)
        return;
    const auto before = window.changes;
    apply(PK_MONITOR_COMPARISON, nowMs(), current.sampled);
    if (window.phase == PK_CAPTURE_IDLE)
        return discard();
    if (finished())
        return stopComparison();
    if (window.changes == before)
        return;
    last = current.value;
    if (window.changes == PK_MONITOR_LIMIT_CHANGES) {
        last = {{"state", "LIMIT"}};
        monitor.configure(Json::object());
    }
    auto event = last;
    lastAt = current.sampled - window.origin;
    event["at_ms"] = lastAt;
    changes.push_back(std::move(event));
}
void Capture::stopComparison() {
    if (started && !compare.empty())
        monitor.configure(Json::object());
    flush();
}
void Capture::finish() {
    if (!active() || finished())
        return;
    apply(PK_MONITOR_FINISH, nowMs());
    stopComparison();
    if (window.phase == PK_CAPTURE_IDLE)
        discard();
}
void Capture::discard() {
    if (!active())
        return;
    if (!finished())
        stopComparison();
    apply(PK_MONITOR_DISCARD, nowMs());
    samples.clear();
    changes = Json::array();
    encoder = {};
    last = nullptr;
    lastAt = 0;
    owner.clear();
    compare.clear();
}
Json Capture::status(const std::string& user) const {
    if (!active())
        return Json::object();
    if (!owns(user))
        return {{"phase", "busy"}};
    const auto now = nowMs();
    const auto phase =
        finished() ? (samples.empty() ? "empty" : "ready") : (samples.empty() ? "waiting" : "recording");
    Json view{{"phase", phase},
              {"count", samples.size()},
              {"seconds", now >= window.until ? 0 : (window.until - now + 999) / 1000}};
    if (!compare.empty()) {
        auto report = last;
        if (!report.is_null())
            report["at_ms"] = lastAt;
        view["heos"] = {{"last", report}};
    }
    return view;
}
std::string Capture::download() const {
    if (!finished() || samples.empty())
        throw Problem{"Finish recording first.", 409};
    std::string text;
    for (const auto& row : samples)
        text += row + "\n";
    return text;
}
Json Room::recording(const Browser& browser, const Json& form) {
    const auto action = form.at("action").get<std::string>();
    if (capture.active() && !capture.owns(browser.id))
        throw Problem{"Another session is recording.", 409};
    if (action == "start" || action == "start-heos") {
        const auto& denon = devices.at("denon");
        if (capture.active() || !watch || !denon.linked())
            throw Problem{"Connect the receiver and discard any old reading first.", 409};
        capture.start(browser.id, denon.config.at("host").get<std::string>(), action == "start-heos");
        refresh("denon");
    } else if (!capture.active())
        throw Problem{"Start a recording first.", 409};
    else if (action == "finish")
        capture.finish();
    else if (action == "discard")
        capture.discard();
    else if (action == "download")
        return {{"text", capture.download()}};
    else
        throw Problem{"Unknown recording action."};
    return capture.status(browser.id);
}
} // namespace live_room
