// Only the native demonstration dispatches to simulated equipment.
#include "buttons.h"
namespace sim {
using namespace equipment_button;
using puck::Millis;
ButtonFeedback Buttons::feedback(const EquipmentActions& goals, Millis now) {
    std::string_view notice;
    if (goals.lights.noticeRemaining(now))
        notice = goals.lights.message();
    else if (goals.receiver.noticeRemaining(now))
        notice = goals.receiver.message();
    return {goals.lights.linked, !goals.lights.pending().empty(), notice};
}

void Buttons::show(puck::Face& face, const ButtonState& state, const EquipmentActions& goals,
                   Millis now) const {
    show(face, state, feedback(goals, now), now);
}

Request Buttons::press(puck::Face& face, puck::Key key, const Button* shortcut, const ButtonState& state,
                       EquipmentActions& goals, Millis now, const puck::OutputLog& log) {
    const auto choice = resolve(face, key, shortcut, state,
                                {goals.lights.linked, !goals.lights.pending().empty(), {}}, now, log);
    if (const auto* scene = std::get_if<LightingScene>(&choice.command)) {
        goals.lights.press(scene->target, now, log);
        return Request::lighting;
    }
    if (const auto* action = std::get_if<Accessory>(&choice.command))
        return goals.accessories.press(*action, choice.slot, now) ? Request::accessory : Request::none;
    if (const auto* level = std::get_if<denon::Compression>(&choice.command))
        return goals.receiver.request(*level, *state.receiver, now, log) ? Request::compression
                                                                         : Request::none;
    return Request::none;
}
} // namespace sim
