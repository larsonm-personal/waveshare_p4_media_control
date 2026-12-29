#include "equipment.h"
#include <webos.h>

namespace live_room {
namespace {
using namespace webos;

class Television final : public Driver {
    Client tv;
    lan::Peer peer;
    std::string key;
    unsigned pause = 0;
    Time nextSample = 0;
    Response pair(const Json& data) {
        Response result;
        Client candidate;
        const auto host = data.at("host").get<std::string>();
        const auto status = candidate.connect({host, {}, true}, "", "Media Puck", cancelled);
        if (status != Registration::connected || cancelled()) {
            result.error = status == Registration::rejected ? "Pairing was declined."
                                                            : "TV unavailable or pairing expired.";
            return result;
        }
        result.save = {{"host", host},
                       {"model", "webOS"},
                       {"pin", candidate.fingerprint()},
                       {"key", candidate.clientKey()}};
        return result;
    }
    Response send(const Job& job) {
        Response reply;
        if (!tv.connected() || cancelled())
            return reply;
        const auto name = job.data.at("key").get<std::string>();
        const auto result =
            name == "input" ? tv.selectInput(job.data.at("input").get<std::string>()) : tv.press(name);
        switch (result) {
        case Delivery::submitted:
            reply.delivery = "sent";
            break;
        case Delivery::confirmed:
            reply.delivery = "confirmed";
            break;
        case Delivery::unchanged:
            reply.delivery = "unchanged";
            break;
        case Delivery::uncertain:
            reply.delivery = "uncertain";
            break;
        case Delivery::unavailable:
            reply.error = "TV input socket unavailable.";
            break;
        }
        return reply;
    }

public:
    void reset(const Json& config) override {
        tv.close();
        key.clear();
        peer = {};
        pause = 0;
        nextSample = 0;
        if (config.empty())
            return;
        peer.host = config.at("host").get<std::string>();
        peer.fingerprint = config.at("pin").get<std::string>();
        key = PrivateStore::secret(config, "tv");
    }
    unsigned period() const override { return pause; }
    Response run(const Job& job, Observation& sample) override {
        Response reply;
        if (job.op == Op::pair)
            return pair(job.data);
        if (key.empty() || peer.host.empty())
            return reply;
        // Only observation reconnects. Never replay a button after a disconnect.
        if (job.op == Op::poll && !tv.connected()) {
            const auto status = tv.connect(peer, key, "Media Puck", cancelled);
            if (status != Registration::connected) {
                pause = status == Registration::rejected ? 0 : 5000;
                sample = {};
                sample.value = {{"error", status == Registration::rejected
                                              ? "Pair the TV again."
                                              : "TV unreachable. Power unknown."}};
                sample.sampled = nowMs();
                return reply;
            }
            nextSample = 0;
        }
        if (job.op == Op::send)
            reply = send(job);
        if (job.op == Op::picture) {
            reply.value = tv.picture(job.data.at("group").get<std::string>());
            if (reply.value.empty())
                reply.error = "Check the TV power and selected input.";
        }
        const bool ready = tv.poll();
        pause = ready ? 30 : 3000;
        const auto now = nowMs();
        if (!ready || now >= nextSample || job.op != Op::poll || sample.source != tv.routeRevision()) {
            sample.source = tv.routeRevision();
            sample.value = tv.observation();
            sample.inputs = tv.ports();
            sample.keys = tv.keys();
            sample.sampled = now;
            nextSample = now + 250;
        }
        return reply;
    }
};
} // namespace
std::unique_ptr<Driver> televisionDriver() {
    return std::make_unique<Television>();
}
} // namespace live_room
