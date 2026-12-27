#pragma once
#include "panel/dashboard.h"
#include <denon/denon_step.h>

namespace sim {
class DenonTrial : public puck::DenonStep {
public:
    explicit DenonTrial(double startDb, puck::OutputLog log = {});
    Dashboard snapshot(puck::Millis now, bool rehearsal = false) const;
};
} // namespace sim
