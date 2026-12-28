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
    const Time now = nowMs();
    until = now + 600000;
    expire = now + 900000;
}
void Capture::observe(const Observation& sample, Time now) {
    if (!active() || finished || !sample.sampled || now >= until)
        return;
    if (samples.empty()) {
        if (!sample.value.value("on", false))
            return;
        origin = sample.sampled;
        until = origin + 60000;
        if (!compare.empty())
            monitor.configure({{"host", compare}});
    }
    flush();
    const auto value = sim::readDenon({{"denon", sample.value}});
    samples.push_back(encoder.line(value, sample.sampled - origin, now - origin, true));
    if (!sample.value.value("on", true) || samples.size() >= 128)
        finish();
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
    if (now >= expire) {
        discard();
        return;
    }
    if (finished)
        return;
    if (now >= until) {
        finish();
        return;
    }
    if (compare.empty() || samples.empty() || count >= 256)
        return;
    Observation current;
    std::optional<Completion> unused;
    if (!monitor.read(current, unused) || !current.sampled || current.value == last)
        return;
    last = current.value;
    if (++count == 256)
        last = {{"state", "LIMIT"}};
    auto event = last;
    lastAt = now - origin;
    event["at_ms"] = lastAt;
    changes.push_back(std::move(event));
}
void Capture::finish() {
    if (finished)
        return;
    if (started && !compare.empty())
        monitor.configure(Json::object());
    flush();
    finished = true;
}
void Capture::discard() {
    finish();
    samples.clear();
    encoder = {};
    count = 0;
    last = nullptr;
    until = origin = expire = 0;
    finished = false;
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
        finished ? (samples.empty() ? "empty" : "ready") : (samples.empty() ? "waiting" : "recording");
    Json view{{"phase", phase},
              {"count", samples.size()},
              {"seconds", now >= until ? 0 : (until - now + 999) / 1000}};
    if (!compare.empty()) {
        auto report = last;
        if (!report.is_null())
            report["at_ms"] = lastAt;
        view["heos"] = {{"last", report}};
    }
    return view;
}
std::string Capture::download() const {
    if (!finished || samples.empty())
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
