#include "demo_dial.h"
#include <tuple>
#include <utility>

namespace sim {
using namespace puck;

DemoDial::DemoDial(OutputLog output, Millis start, MockPlayer::Clock clock, DisplayStore* storage,
                   DialDefaults config, DraftOutput writer, const MockEquipment::Snapshot* existing)
    : defaults(std::move(config)),
      worker(defaults, std::move(output), existing && existing->link != TvLink::independent),
      devices(defaults, TvLink::independent, clock, existing), store(storage), exportDraft(writer) {
    reset();
    if (store && !store->load(face.settings))
        worker.output.line(start, "Display settings unavailable. Using defaults");
    power.accept(start, Key::wake);
    refresh(start);
}

void DemoDial::refresh(Millis now) {
    actions().tick(power, now);
    face.screen = power.screen;
    if (face.homeScene) {
        const auto id = worker.homeScene(defaults, now);
        if (*face.homeScene != defaults.layoutId(id))
            buttons.bindHome(face, ir, defaults.pages.home, defaults, id);
    }
    home = showHome(face, worker, defaults.targets, devices.receiver(), now, buttons);
    ir.show(face, now);
    level.show(face);
}

void DemoDial::reset() {
    SceneDraft::Save save;
    if (exportDraft)
        save = [this](const SceneSet& room, const SceneDraft& draft) {
            const auto& prefix = defaults.draftPrefixes[draft.sourceIndex()];
            return !prefix.empty() && exportDraft(draft.json(room, prefix)) ? SceneDraft::Result::exported
                                                                            : SceneDraft::Result::failed;
        };
    switches.configure(defaults, {}, std::move(save));
    actions().configure(defaults.settings, defaults.pages, store ? DisplaySave::ready : DisplaySave::hidden,
                        Restore::ready);
    buttons = {};
    buttons.bindHome(face, ir, defaults.pages.home, defaults, {});
}

void DemoDial::shortcut(page_config::Trigger trigger, Millis now) {
    keyboard.tick(face, now);
    if (keyboard.capture(face, trigger))
        return;
    const auto& bindings = face.hasShortcuts ? keyboard.saved() : defaults.shortcuts;
    const auto action = shortcutPress(face, bindings, trigger, now, worker.output);
    if (action.key != Key::none)
        press(action.key, now);
    else if (action.handset)
        worker.output.line(now,
                           action.handset->role + " / " + action.handset->button + " - Remote unavailable");
    else if (action.equipment && power.accept(now, Key::none)) {
        actions().equipment(Key::none, action.equipment, now);
        refresh(now);
    }
}

void DemoDial::press(Key key, Millis now) {
    if (!power.accept(now, key)) {
        refresh(now);
        return;
    }
    if (!keyboard.press(face, key, now) && !actions().press(key, now)) {
        if (key == Key::saveDisplay && store) {
            actions().saveDisplay(now, [this](const Settings& settings) { return store->save(settings); });
        } else if (key == Key::confirmDefaults && face.restore == Restore::confirm) {
            if (store && !store->clear()) {
                face.restore = Restore::failed;
                worker.output.line(now, "Restore defaults failed");
            } else {
                actions().resetGoal(now);
                reset();
            }
        }
    }
    refresh(now);
}

bool DemoDial::turn(int detents, Millis now) {
    const bool waking = power.screen == Screen::dark;
    if (!detents || !power.accept(now, Key::none, true))
        return false;
    actions().turn(detents, waking, now);
    refresh(now);
    return true;
}

bool DemoDial::tick(Millis now) {
    // Keep observations fresh without repainting for each poll or a hidden clock.
    const auto visible = [this] {
        const bool onHome = face.view == View::home;
        return std::make_tuple(face.view, face.choices.current, face.active, face.homeScene,
                               face.equipmentBlock, face.canTurnOff, face.canRetryOff, face.scenePending,
                               face.warning, face.notice, face.source, face.preset, face.detail, face.audio,
                               face.video, face.volume, face.muted, onHome && face.playing,
                               onHome ? face.progress : -1, onHome ? face.time : "");
    };
    const auto screen = face.screen;
    const auto before = visible();
    refresh(now);
    if (keyboard.tick(face, now) || power.screen != screen)
        return true;
    return face.screen == Screen::awake && before != visible();
}
} // namespace sim
