#pragma once
#include "compression_picker.h"
#include "ir_preview.h"
#include "equipment_actions.h"
#include <switch_plan.h>
#include <shortcuts.h>
#include <puck_transport.hpp>

namespace sim {
struct ShortcutPress {
    puck::Key key = puck::Key::none;
    const equipment_button::Button* equipment = nullptr;
    const page_config::HandsetPress* handset = nullptr;
};
ShortcutPress shortcutAction(puck::abi::Session& owner, const puck::Face& face,
                             const page_config::HomeButton* action, puck::Millis now,
                             const puck::OutputLog& log);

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

struct ButtonFeedback {
    ButtonFeedback(const std::set<std::string>& roles, bool busy, std::string_view message)
        : links(roles), sending(busy), notice(message) {}
    const std::set<std::string>& links;
    bool sending;
    std::string_view notice;
};
struct Selection {
    std::variant<std::monostate, denon::Compression, equipment_button::Accessory,
                 equipment_button::LightingScene>
        command;
    size_t slot = 0;
};

enum class Request { none, compression, accessory, lighting };

// Resolve a position once. Dispatch a typed command regardless of its input device.
class Buttons {
public:
    static ButtonFeedback feedback(const EquipmentActions&, puck::Millis);
    void bindHome(puck::Face& face, IrPreview& ir, const puck::PageBindings::Home& base,
                  const page_config::HomeBindings& actions, std::string_view id, bool live = false);
    void show(puck::Face& face, const ButtonState& state, const EquipmentActions& goals,
              puck::Millis now) const;
    void show(puck::Face& face, const ButtonState& state, ButtonFeedback feedback, puck::Millis now) const;
    Selection resolve(puck::Face& face, puck::Key key, const equipment_button::Button* shortcut,
                      const ButtonState& state, ButtonFeedback feedback, puck::Millis now,
                      const puck::OutputLog& log);
    Request press(puck::Face& face, puck::Key key, const equipment_button::Button* shortcut,
                  const ButtonState& state, EquipmentActions& goals, puck::Millis now,
                  const puck::OutputLog& log);

private:
    CompressionPicker picker;
    struct RingButtons {
        equipment_button::Slots equipment;
        std::array<const char*, 4> block{"No link", "No link", "No link", "No link"};
    };
    RingButtons bindings, favorites;
    const char* blocked(const equipment_button::Button& button, const ButtonState& state,
                        ButtonFeedback feedback, puck::Millis now, size_t& outlet) const;
};
} // namespace sim
