#pragma once
#include <denon/avr.h>
#include "accessory_buttons.h"
#include "lighting_buttons.h"
#include <output_log.h>
#include <sequence.h>
#include <optional>

namespace sim {
struct CompressionSource {
    denon::Zone zone;
    std::string codec;
    bool matches(const denon::Reading* reading) const {
        return reading && denon::sameSignalSource(zone, reading->zone) && reading->signal &&
               codec == reading->signal->codec;
    }
};

// One bounded receiver goal for both taps and shortcuts.
class CompressionGoal {
public:
    void configure(const av::Policy& timing);
    bool request(denon::Compression level, const denon::Reading& reading, puck::Millis now,
                 const puck::OutputLog& log);
    struct Step {
        std::optional<denon::Compression> change;
        bool satisfied = false; // The current observation matched the requested level and source.
    };
    // Supply a completed observation. Refreshes may confirm or cancel, never retry by themselves.
    Step poll(const denon::Reading* reading, puck::Millis now, const puck::OutputLog& log, bool allowSend);
    void sent(puck::Millis now, const puck::OutputLog& log, const char* channel, bool lostReply = false);
    void cancel(puck::Millis now, const puck::OutputLog& log, const char* reason);
    bool pending() const { return goal.has_value(); }
    puck::Millis nextCheck() const { return goal ? goal->due : 0; }
    const std::string& message() const { return notice; }
    puck::Millis noticeRemaining(puck::Millis now) const { return until > now ? until - now : 0; }

private:
    struct Goal {
        denon::Compression level{};
        CompressionSource source;
        unsigned attempts = 0;
        puck::Millis due = 0;
    };
    std::optional<Goal> goal;
    unsigned limit = 0;
    puck::Millis timeout = 0;
    std::string notice;
    puck::Millis until = 0;
    void finish(puck::Millis now, const puck::OutputLog& log, const std::string& result);
};

// A host can submit typed actions directly, without page bindings or a display.
struct EquipmentActions {
    explicit EquipmentActions(const av::Policy& timing) {
        receiver.configure(timing);
        accessories.configure(timing);
    }

    CompressionGoal receiver;
    AccessoryButtons accessories;
    LightingButtons lights;
};
} // namespace sim
