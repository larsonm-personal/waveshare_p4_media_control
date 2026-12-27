#pragma once
#include <denon/denon_step.h>
#include <utility>

namespace trial {
// The P4 and the native display trace feed the same controller through this
// dial. Only a gesture on the dial can request the step.
struct StepDial {
    explicit StepDial(puck::OutputLog log = {}) : controller(-45.0, std::move(log)) { refresh(0); }
    void press(puck::Key key, puck::Millis now) {
        if (key == puck::Key::armStep)
            controller.arm(now);
        if (key == puck::Key::cancelStep)
            controller.cancel();
        if (key == puck::Key::quieter)
            controller.turn(-1, now);
        refresh(now);
    }
    bool turn(int steps, puck::Millis now) {
        controller.turn(steps, now);
        return refresh(now);
    }
    bool refresh(puck::Millis now) {
        const auto volume = face.volume, status = face.audio, source = face.source;
        const bool muted = face.muted;
        const auto action = face.stepAction;
        controller.tick(now);
        controller.show(face, now, true);
        face.pages.step = layout;
        return volume != face.volume || status != face.audio || action != face.stepAction ||
               source != face.source || muted != face.muted;
    }

    puck::PageBindings::Step layout;
    puck::DenonStep controller;
    puck::Face face;
};
} // namespace trial
