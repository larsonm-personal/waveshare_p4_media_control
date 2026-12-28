#pragma once
#include "volume_control.h"
#include "remote_panel.h"
#include "scene_control.h"
#include "pairing_menu.h"
#include <scene_config.h>
#include <image_remote.h>
#include <map>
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
    using LoadProfile = std::function<image_remote::Profile(std::string_view)>;
    explicit Dial(lv_obj_t* screen, LoadHandset load = {}, LoadProfile read = {});
    // Apply encoder steps under the same display lock as the following exchange.
    void turn(int steps);
    nlohmann::json editPages(const nlohmann::json& wheel, const nlohmann::json& request);
    nlohmann::json exchange(const nlohmann::json& data, bool deferLevel = false);
    std::optional<puck::ui::Readout> loginSlot() const {
        if (face.view == puck::View::network && face.network && !face.network->webmin.empty())
            return face.pages.content().network.login;
        return {};
    }
    bool hasInput() const { return widget.hasInput() || !pending.empty(); }
    bool touching() const { return widget.touching(); }

private:
    nlohmann::json advance(const nlohmann::json& data, bool deferLevel);
    sim::Config config;
    puck::Face face;
    // A selection, cancellation or completed poll can change the route
    // without changing any of the equipment readings.
    struct PlayerReadings {
        std::string input;
        av::TvSource source;
        bool inputExpired = false;
        bool tvOff = false;
        bool shieldOn = false;
        bool shieldHasApp = false;
        std::optional<puck::Playback> cast;
        bool irReady = false;
    } player;
    void updatePlayer();
    bool castReady() const;
    puck::Navigation route;
    struct IrKeypad {
        nlohmann::json link;
        puck::PlayerKeyFilter keys;
        bool navigation = false, playback = false;
    };
    std::map<puck::Scene, IrKeypad> irKeypads;
    void loadIrKeypads(const nlohmann::json& wheel);
    bool checkTvInput = false;
    puck::Key playerKey = puck::Key::none; // For the adapter receipt only. Never replay a press.
    sim::EquipmentActions goals{config.timing};
    sim::Buttons buttons;
    VolumeControl volume;
    SceneControl scene;
    std::string observedScene, routeIssue;
    void bindHome();
    puck::Key sceneKey = puck::Key::none;
    void applyKey(puck::Key key);
    sim::ShortcutMenu keyboard;
    PairingMenu pairing;
    av::State outlets;
    av::Millis sampled = 0, checkAt = 0;
    static void showPages(puck::Face& face, const page_config::Definition& pages);
    void refresh(const nlohmann::json& devices, puck::Millis now);
    void accessory(const nlohmann::json& data, bool pressed, av::Millis now, const puck::OutputLog& log);
    sim::IrPreview ir;
    std::optional<denon::Reading> receiver;
    puck::Key tapped = puck::Key::none;
    void equipment(const nlohmann::json& data, std::optional<denon::Compression> compression);
    nlohmann::json remotes;
    RemotePanel panel;
    LoadProfile readProfile;
    std::map<std::string, image_remote::Profile> profiles;
    const image_remote::Profile* profileFor(const std::string& role);
    sim::HandsetMenu handsetMenu();
    std::string handsetKey;
    bool notifyDial = false;
    std::optional<denon::Compression> selectKey(const nlohmann::json& data, const std::string& role,
                                                const image_remote::Profile* profile,
                                                const std::string& id = {});
    void handsetFeedback(const std::string& message, av::Millis now, const puck::OutputLog& log);
    nlohmann::json pending = nlohmann::json::object();
    puck::FaceView widget;
    std::string lastCommands;
    void show();
    void press(puck::Key key);
};
} // namespace live_room
