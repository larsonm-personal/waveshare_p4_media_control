#pragma once
#include "compression_picker.h"
#include "equipment_actions.h"
#include <switch_plan.h>
#include <shortcuts.h>

namespace sim {
struct ShortcutPress {
    puck::Key key = puck::Key::none;
    const equipment_button::Button* equipment = nullptr;
};
ShortcutPress shortcutPress(const puck::Face& face, const page_config::Shortcuts& shortcuts,
                            page_config::Trigger trigger, puck::Millis now, const puck::OutputLog& log);

struct ButtonState {
    ButtonState(const denon::Reading* reading, const std::vector<switch_plan::Switch>& roles,
                const av::State& observations, bool switchesAvailable, bool lightingAvailable)
        : receiver(reading), switches(roles), seen(observations), canSwitch(switchesAvailable),
          canLight(lightingAvailable) {}

    const denon::Reading* receiver;
    const std::vector<switch_plan::Switch>& switches;
    const av::State& seen;
    bool canSwitch, canLight;
};

enum class Request { none, compression, accessory, lighting };

// Resolve a position once. Dispatch a typed command regardless of its input device.
class Buttons {
public:
    void configure(const equipment_button::Slots& slots) {
        bindings = slots;
        picker = {};
    }
    void show(puck::Face& face, const ButtonState& state, const EquipmentActions& goals,
              puck::Millis now) const;
    Request press(puck::Face& face, puck::Key key, const equipment_button::Button* shortcut,
                  const ButtonState& state, EquipmentActions& goals, puck::Millis now,
                  const puck::OutputLog& log);

private:
    CompressionPicker picker;
    equipment_button::Slots bindings;
    const char* blocked(const equipment_button::Button& button, const ButtonState& state,
                        const LightingButtons& lights, puck::Millis now, size_t& outlet) const;
};
} // namespace sim
