#include "equipment.h"
#include <android_tv.h>
#include <utility>

namespace live_room {
namespace {
using namespace android_tv;
class Shield final : public Driver {
    Connection connection;
    Remote remote;
    unsigned delay{};
    struct Prompt {
        Pairing pair;
        std::string owner, host, id;
        uint64_t generation{};
        Time expires{};
        bool matches(const Json& data) const {
            return data.at("configuration") == generation && data.at("owner") == owner &&
                   data.at("host") == host && data.at("attempt") == id;
        }
    };
    std::unique_ptr<Prompt> prompt;

    Response start(const Json& data) {
        Response result;
        prompt.reset();
        auto next = std::make_unique<Prompt>();
        data.at("configuration").get_to(next->generation);
        data.at("owner").get_to(next->owner);
        data.at("attempt").get_to(next->id);
        data.at("host").get_to(next->host);
        if (!next->pair.start(next->host, "Media Puck", cancelled)) {
            result.error = "No Shield pairing prompt. Check Android TV Remote Service.";
            return result;
        }
        next->expires = nowMs() + 90000;
        prompt = std::move(next);
        delay = 50;
        return result;
    }

    Response finish(const Json& data) {
        Response result;
        if (!prompt || !prompt->matches(data) || nowMs() >= prompt->expires) {
            result.error = "Request a fresh pairing code on this Shield.";
            return result;
        }
        auto pending = std::move(prompt);
        auto pair = pending->pair.finish(data.at("code").get<std::string>());
        if (!pair || cancelled()) {
            result.error = "Pairing failed. Check the code and try again.";
            return result;
        }
        result.save = {{"host", pair->peer.host},
                       {"pin", pair->peer.fingerprint},
                       {"certificate", std::move(pair->identity.certificate)},
                       {"key", std::move(pair->identity.key)}};
        return result;
    }

public:
    void reset(const Json& profile) override {
        prompt.reset();
        remote.close();
        connection = {};
        delay = 0;
        if (profile.empty())
            return;
        connection.peer = {profile.at("host").get<std::string>(), profile.at("pin").get<std::string>()};
        connection.identity = {profile.at("certificate").get<std::string>(),
                               PrivateStore::secret(profile, "shield")};
    }
    unsigned period() const override { return delay; }
    Response run(const Job& job, Observation& sample) override {
        if (job.op == Op::startShield)
            return start(job.data);
        if (job.op == Op::pair)
            return finish(job.data);
        if (prompt && nowMs() >= prompt->expires)
            prompt.reset();
        Response result;
        if (connection.identity.key.empty()) {
            delay = prompt ? 1000 : 0;
            return result;
        }
        if (job.op == Op::poll && !remote.connected())
            remote.open(connection);
        if (job.op == Op::send && job.shown.contains("shield") && !cancelled()) {
            const auto revision = job.shown.at("shield").value("revision", 0u);
            const auto sent = remote.press(job.data.at("key").get<std::string>(), revision, [&] {
                return cancelled() || (job.expires && nowMs() >= job.expires);
            });
            if (sent == Remote::Delivery::sent)
                result.delivery = "sent";
            if (sent == Remote::Delivery::uncertain)
                result.delivery = "uncertain";
        }
        if (!remote.poll()) {
            delay = 3500;
            sample = {};
            sample.value = {{"error", "Shield unavailable."}};
        } else {
            delay = 45;
            const auto& status = remote.status();
            sample.source = status.revision;
            sample.value = {{"model", status.model.empty() ? "Shield" : status.model},
                            {"app_id", status.app},
                            {"revision", status.revision}};
            if (status.on)
                sample.value["on"] = *status.on;
            sample.keys = remote.keys();
        }
        sample.sampled = nowMs();
        return result;
    }
};
} // namespace
std::unique_ptr<Driver> shieldDriver() {
    return std::make_unique<Shield>();
}
} // namespace live_room
