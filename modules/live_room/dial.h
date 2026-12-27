#pragma once
#include "volume_control.h"
#include "scene_control.h"
#include "pairing_menu.h"
#include <scene_config.h>
#include <image_remote.h>
#include <face.h>
#include <home/buttons.h>
#include <keyboard/shortcut_menu.h>
#include <home/ir_preview.h>
#include <ui/navigation.h>
#include <nlohmann/json.hpp>

namespace live_room {
// The device owns navigation, touch handling, view state and command selection.
// Adapters supply observations and deliver the resulting equipment request once.
class Dial {
public:
    explicit Dial(lv_obj_t* screen);
    void turn(int steps);
    nlohmann::json exchange(const nlohmann::json& data, const image_remote::Profile* handset = nullptr);

private:
    sim::Config config;
    puck::Face face;
    puck::Navigation route;
    puck::Key playerKey = puck::Key::none; // For the adapter receipt only. Never replay a press.
    sim::EquipmentActions goals{config.timing};
    sim::Buttons buttons;
    VolumeControl volume;
    SceneControl scene;
    puck::Key sceneKey = puck::Key::none;
    void applyKey(puck::Key key);
    sim::ShortcutMenu keyboard;
    PairingMenu pairing;
    av::State outlets;
    av::Millis sampled = 0, checkAt = 0;
    static void showPages(puck::Face& face, const page_config::Definition& pages, sim::IrPreview& ir);
    void refresh(const nlohmann::json& devices, puck::Millis now);
    void accessory(const nlohmann::json& data, bool pressed, av::Millis now, const puck::OutputLog& log);
    sim::IrPreview ir;
    std::optional<denon::Reading> receiver;
    puck::Key tapped = puck::Key::none;
    void equipment(const nlohmann::json& data);
    nlohmann::json remotes;
    std::string handsetKey;
    void selectKey(const nlohmann::json& data, const image_remote::Profile* profile);
    void handsetFeedback(const std::string& message, av::Millis now, const puck::OutputLog& log);
    nlohmann::json editPages(const nlohmann::json& wheel, const nlohmann::json& request) const;
    nlohmann::json pending = nlohmann::json::object();
    puck::FaceView widget;
    void press(puck::Key key);
};
} // namespace live_room
