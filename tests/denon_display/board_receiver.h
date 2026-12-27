#pragma once
#include <denon/denon_dial.h>
#include "esp_idf/console.h"
#include "receiver.h"
#include <output_log.h>

namespace trial {
// Only the synthetic receiver responds to console input. The real panel
// driver still supplies every dial gesture, even during a delayed HTTP read.
struct BoardReceiver {
    explicit BoardReceiver(puck::Millis now);
    bool tick(puck::Millis now);
    puck::DenonDial dial;

private:
    dial_test::Console console;
    puck::OutputLog log = puck::OutputLog::serial("LOOPBACK");
    std::optional<Reply> queued = Reply::disc;
    bool readingSignal = false;
    std::string previous, previousSignal;
};
} // namespace trial
