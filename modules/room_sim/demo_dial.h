#pragma once
#include "dial_defaults.h"
#include "dial_actions.h"
#include "keyboard/shortcut_menu.h"
#include "display_store.h"

namespace sim {
// Display-independent demo. Both the panel and the RAM display consume the same Face.
struct DemoDial {
    using DraftOutput = bool (*)(const std::string&);
    explicit DemoDial(puck::OutputLog output = {}, puck::Millis start = 0,
                      MockPlayer::Clock clock = MockPlayer::Clock::elapsed,
                      puck::DisplayStore* storage = nullptr, DialDefaults config = factoryDial(),
                      DraftOutput exportDraft = nullptr, const MockEquipment::Snapshot* existing = nullptr);
    ShortcutMenu keyboard;
    void shortcut(page_config::Trigger trigger, puck::Millis now);
    void press(puck::Key key, puck::Millis now);
    bool turn(int detents, puck::Millis now);
    // Use the same monotonic time as input. Tick even when the room is idle.
    // The interval is a scheduling hint. True means the face needs redrawing.
    static constexpr unsigned tickMs = 125;
    bool tick(puck::Millis now);
    bool previewingIr(puck::Millis now) const { return ir.active(now); }
    void refresh(puck::Millis now);

    puck::Power power;
    puck::Face face;
    const DialDefaults defaults;
    SceneRun worker;
    Buttons buttons;
    HomeStatus home;
    MockEquipment devices;
    HomeVolume level{defaults.volume};

private:
    puck::DisplayStore* store;
    DraftOutput exportDraft;
    SwitchMenu switches;
    IrPreview ir;
    DialActions actions() { return {defaults, worker, devices, level, face, switches, ir, buttons}; }
    void reset();
};
} // namespace sim
