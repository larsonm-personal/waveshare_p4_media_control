#pragma once
#include "home/home_volume.h"
#include "home/ir_preview.h"
#include "mock_equipment.h"
#include "home/home_view.h"
#include "switches/switch_menu.h"
#include <functional>
#include <puck_transport.hpp>

namespace sim {
// Borrow the room for one input or tick. The host owns the clock and any local menus.
struct DialActions {
    DialActions(puck::abi::Session& owner, const SceneSet& room, SceneRun& run, MockEquipment& equipment,
                HomeVolume& volume, puck::Face& display, SwitchMenu& menu, IrPreview& preview, Buttons& panel)
        : controller(owner), config(room), worker(run), devices(equipment), level(volume), face(display),
          switches(menu), ir(preview), buttons(panel) {}

    puck::abi::Session& controller;
    const SceneSet& config;
    SceneRun& worker;
    MockEquipment& devices;
    HomeVolume& level;
    puck::Face& face;
    SwitchMenu& switches;
    IrPreview& ir;
    Buttons& buttons;

    void configure(const puck::Settings& settings, const puck::PageBindings& pages, puck::DisplaySave save,
                   puck::Restore restore) const;
    void tick(puck::Power& power, puck::Millis now) const;
    void resetGoal(puck::Millis now) const;
    void saveDisplay(puck::Millis now, const std::function<bool(const puck::Settings&)>& write) const;
    void select(std::size_t index, puck::Millis now) const;
    void turn(int steps, bool waking, puck::Millis now) const;
    // False leaves a host-specific action (file access, IR browser) to the caller.
    void equipment(puck::Key key, const equipment_button::Button* shortcut, puck::Millis now) const;
    bool press(puck::Key key, puck::Millis now) const;
};
} // namespace sim
