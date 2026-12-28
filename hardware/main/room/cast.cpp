#include "room.h"
#include <monitor.h>

namespace live_room {
namespace {
class CastReader final : public Driver {
    std::optional<cast_status::Monitor> reader;

public:
    void reset(const Json& config) override {
        reader.reset();
        if (!config.empty())
            reader.emplace(config.at("host").get<std::string>());
    }
    unsigned period() const override { return reader ? 2000 : 0; }
    Response run(const Job&, Observation& sample) override {
        if (!reader)
            return {};
        auto view = reader->read();
        sample.sampled = nowMs();
        if (view)
            sample.value = std::move(*view);
        else {
            reader.reset();
            sample.value = {{"error", "Cast unavailable. Check the player and try again."}};
        }
        return {};
    }
};

} // namespace

void Room::watchCast(bool enable) {
    if (!enable) {
        if (castRoute.is_null())
            return;
        castRoute = nullptr;
        devices.at("cast").worker.configure(Json::object());
        devices.at("cast").config.clear();
        devices.at("cast").sample = {};
        readings.erase("cast");
        return;
    }
    const auto& shield = devices.at("shield");
    if (!watch || sceneRun || !frame.value("castReady", false) || !shield.linked() || !castRoute.is_null())
        throw Problem{"Select the paired Shield and wait for the active app and input.", 409};
    auto initial = routeSnapshot(readings, true);
    if (initial.is_null())
        throw Problem{"Wait for a fresh Shield and receiver reading.", 409};
    if (!devices.contains("cast"))
        devices["cast"].worker.start("Cast", std::make_unique<CastReader>());
    auto& cast = devices.at("cast");
    castRoute = std::move(initial);
    cast.config = {{"host", shield.config.at("host")}};
    cast.worker.configure(cast.config);
}
void Room::checkCast(Json& values) {
    if (castRoute.is_null())
        return;
    const auto& sample = devices.at("cast").sample;
    if (!watch || !devices.at("cast").linked() || routeSnapshot(values, true) != castRoute) {
        castMessage = "Cast stopped. The app, input or connection changed.";
    } else if (sample.value.contains("error")) {
        castMessage = sample.value.at("error").get<std::string>();
    } else
        return;
    watchCast(false);
    values.erase("cast");
}
} // namespace live_room
