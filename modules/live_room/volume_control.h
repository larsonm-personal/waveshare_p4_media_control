#pragma once
#include <denon/avr.h>
#include <output_log.h>
#include <volume.h>
#include <nlohmann/json_fwd.hpp>

namespace live_room {
// One completed gesture per exchange. The P4 owns the target and can
// request additional reads, but never repeats a volume or mute write.
class VolumeControl {
public:
    void handle(const nlohmann::json& data, nlohmann::json& result, const denon::Reading* reading,
                std::optional<double> ceiling, puck::Millis now, const puck::OutputLog& log);

private:
    std::optional<volume::Dial> dial;
    denon::Zone before;
    unsigned retries = 0;
};
} // namespace live_room
