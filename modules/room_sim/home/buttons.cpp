#include "buttons.h"

namespace sim {
using namespace equipment_button;
using puck::Millis;
using puck::View;

ShortcutPress shortcutPress(const puck::Face& face, const page_config::Shortcuts& shortcuts,
                            page_config::Trigger trigger, Millis now, const puck::OutputLog& log) {
    if (face.screen != puck::Screen::awake || face.readOnly() || face.restore == puck::Restore::confirm ||
        (face.view != View::home && face.view != View::scenes && face.view != View::settings &&
         face.view != View::keypad))
        return {};
    const auto match = page_config::findShortcut(shortcuts, trigger);
    if (match == shortcuts.end())
        return {};
    const auto* action = &match->bind;
    const auto* link = std::get_if<page_config::SceneLink>(action);
    if (link || std::holds_alternative<puck::Key>(*action)) {
        const auto key = link ? link->key : std::get<puck::Key>(*action);
        const auto enabled = face.homeAction(key);
        if (enabled == puck::Key::none)
            log.line(now, "Shortcut unavailable. Check the active device.");
        return {enabled, nullptr};
    }
    if (const auto* ir = std::get_if<ir_button::Button>(action)) {
        log.line(now, "IR preview (shortcut)  " + ir_button::catalogReference(*ir) + "  /  No signal sent");
        return {};
    }
    return {puck::Key::none, std::get_if<Button>(action)};
}

const char* Buttons::blocked(const Button& button, const ButtonState& state, const LightingButtons& lights,
                             Millis now, size_t& outlet) const {
    if (const auto* scene = std::get_if<LightingScene>(&button.command))
        return lights.blocked(scene->target, state.canLight);
    if (const auto* action = std::get_if<Accessory>(&button.command)) {
        if (!state.canSwitch)
            return "No link";
        for (size_t i = 0; i < state.switches.size(); ++i) {
            const auto& role = state.switches[i];
            if (!role.guarded && role.id == action->target) {
                outlet = i;
                return state.seen.outlet(i).at(now) == av::Power::unknown ? "No data" : nullptr;
            }
        }
        return "No link";
    }
    if (!state.receiver)
        return "No link";
    if (const auto* level = std::get_if<denon::Compression>(&button.command))
        return denon::compressionBlock(*state.receiver, *level);
    return denon::compressionBlock(*state.receiver);
}

void Buttons::show(puck::Face& face, const ButtonState& state, const EquipmentActions& goals,
                   Millis now) const {
    size_t outlet = 0;
    for (size_t i = 0; i < bindings.size(); ++i)
        if (bindings[i])
            face.equipmentBlock[i] = blocked(*bindings[i], state, goals.lights, now, outlet);
    if (face.view == View::choices)
        picker.refreshChoices(face, state.receiver);
    if (face.view == View::home && face.notice.empty()) {
        if (goals.lights.noticeRemaining(now))
            face.notice = goals.lights.message();
        else if (goals.receiver.noticeRemaining(now))
            face.notice = goals.receiver.message();
    }
}

Request Buttons::press(puck::Face& face, puck::Key key, const Button* shortcut, const ButtonState& state,
                       EquipmentActions& goals, Millis now, const puck::OutputLog& log) {
    if (face.view == View::choices) {
        const auto selected = picker.selection(face, key, state.receiver);
        return selected && goals.receiver.request(*selected, *state.receiver, now, log) ? Request::compression
                                                                                        : Request::none;
    }
    const auto* button = shortcut;
    if (!button) {
        const auto slot = puck::equipmentSlot(key);
        if (slot >= bindings.size() || face.view != View::home || face.pages.home.ring[slot] != key ||
            !bindings[slot])
            return Request::none;
        button = &*bindings[slot];
    }
    size_t outlet = 0;
    if (const auto* reason = blocked(*button, state, goals.lights, now, outlet)) {
        if (shortcut)
            log.line(now, "Shortcut unavailable. " + button->caption() + " / " + reason);
        return Request::none;
    }
    const auto& command = button->command;
    if (const auto* scene = std::get_if<LightingScene>(&command)) {
        goals.lights.press(scene->target, now, log);
        return Request::lighting;
    }
    if (const auto* action = std::get_if<Accessory>(&command))
        return goals.accessories.press(*action, outlet, now) ? Request::accessory : Request::none;
    if (const auto* level = std::get_if<denon::Compression>(&command))
        return goals.receiver.request(*level, *state.receiver, now, log) ? Request::compression
                                                                         : Request::none;
    picker.openChoices(face, *state.receiver);
    return Request::none;
}
} // namespace sim
