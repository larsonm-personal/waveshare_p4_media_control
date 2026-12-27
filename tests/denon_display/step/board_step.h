#pragma once
#include "step_dial.h"
#include "esp_idf/console.h"

namespace trial {
struct BoardStep {
    explicit BoardStep(puck::Millis now);
    bool tick(puck::Millis now);
    StepDial dial;

private:
    dial_test::Console console;
    std::optional<puck::Millis> started;
    std::string previous;
};
} // namespace trial
