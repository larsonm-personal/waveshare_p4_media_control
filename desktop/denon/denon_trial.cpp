#include "denon_trial.h"
#include "denon_view.h"
#include <stdexcept>
#include <utility>

namespace sim {
DenonTrial::DenonTrial(double startDb, puck::OutputLog log) : DenonStep(startDb, std::move(log)) {
    if (!valid())
        throw std::invalid_argument("Enter the current negative dB level from -79.5 to -0.5 in half steps.");
}

Dashboard DenonTrial::snapshot(puck::Millis now, bool rehearsal) const {
    const auto* zone = current(now);
    auto d = zone ? denonDashboard({*zone, {}}) : denonUnavailable("");
    auto state = show(d.face, now, rehearsal);
    d.stepDemo = rehearsal;
    d.status = std::move(state.status);
    d.note = std::move(state.note);
    d.canArm = state.canArm;
    return d;
}
} // namespace sim
