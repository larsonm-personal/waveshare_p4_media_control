#include "buttons.h"

namespace sim {
using namespace equipment_button;
using puck::Millis;
using puck::View;

ShortcutPress shortcutPress(const puck::Face& face, const page_config::Shortcuts& shortcuts,
                            page_config::Trigger trigger, Millis now, const puck::OutputLog& log) {
    if (face.screen != puck::Screen::awake || face.readOnly() || face.restore == puck::Restore::confirm ||
        (!face.onRing() && face.view != View::scenes && face.view != View::settings &&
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
    return {puck::Key::none, std::get_if<Button>(action), std::get_if<page_config::HandsetPress>(action)};
}

// Always start from ordinary Home. Bind the display and command slots together
// so an inherited slot cannot retain a previous scene's IR or equipment action.
void Buttons::bindHome(puck::Face& face, IrPreview& ir, const puck::PageBindings::Home& base,
                       const page_config::HomeBindings& actions, std::string_view id, bool live) {
    const auto* changes = actions.findHome(id);
    auto& home = face.pages.home;
    home = base;
    face.homeScene.reset();
    if (!actions.byScene.empty())
        face.homeScene = changes ? std::string(id) : "";
    if (changes) {
        home.center = changes->center.value_or(base.center);
        home.fullRemote = changes->fullRemote.value_or(base.fullRemote);
        for (const auto& [slot, binding] : changes->ring)
            page_config::setHomeAction(home, slot, binding);
    }
    ir = {};
    bindings = {};
    favorites = {};
    const auto bind = [&](size_t i, const page_config::HomeButton& binding, bool favorite) {
        auto& ring = favorite ? favorites : bindings;
        if (const auto* button = std::get_if<Button>(&binding))
            ring.equipment[i] = *button;
        else if (const auto* key = std::get_if<ir_button::Button>(&binding))
            ir.bind(face, i, key->label, ir_button::catalogReference(*key), favorite);
        else if (std::holds_alternative<page_config::HandsetPress>(binding))
            ring.block[i] = live ? nullptr : "No remote";
    };
    for (size_t i = 0; i < actions.buttons.size(); ++i)
        bind(i, actions.buttonAt(i, changes), false);
    for (const auto& [slot, binding] : actions.favorites)
        bind(slot, binding, true);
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
    if (face.view == View::choices)
        picker.refreshChoices(face, state.receiver);
    const auto& ring = face.view == View::favorites ? favorites : bindings;
    face.equipmentBlock = ring.block;
    for (size_t i = 0; i < ring.equipment.size(); ++i)
        if (ring.equipment[i])
            face.equipmentBlock[i] = blocked(*ring.equipment[i], state, goals.lights, now, outlet);
    if (face.onRing() && face.notice.empty()) {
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
        const auto& equipment = (face.view == View::favorites ? favorites : bindings).equipment;
        if (!face.onRing() || slot >= equipment.size() || face.activeRing().ring[slot] != key ||
            !equipment[slot])
            return Request::none;
        button = &*equipment[slot];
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
