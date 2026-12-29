#pragma once
#include "volume_control.h"
#include "direct_control.h"
#include "routing.h"
#include <ui/touch_surface.h>
#include "switch_feedback.h"
#include "remote_panel.h"
#include <ui/presenter.h>
#include "scene_control.h"
#include "pairing_menu.h"
#include <scene_config.h>
#include <image_remote.h>
#include <map>
#include <set>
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
    explicit Dial(lv_obj_t* screen, LoadHandset load = {});
    // Apply encoder steps under the same display lock as the following exchange.
    void turn(int steps);
    nlohmann::json buttonForm(const nlohmann::json& wheel, const nlohmann::json& request);
    // A snapshot never borrows a live overlay, transport, binding or
    // controller session. Only projection needs the caller's LVGL lock.
    class PageDraft {
    public:
        using WithDisplay = std::function<void(const std::function<void()>&)>;
        explicit PageDraft(const Dial& dial);
        nlohmann::json evaluate(const nlohmann::json& wheel, const nlohmann::json& request,
                                const WithDisplay& measure = {}) const;

    private:
        puck::Face face;
        std::optional<denon::Reading> receiver;
        av::State outlets;
        av::Millis sampled;
        std::set<std::string> lights;
    };
    // The firmware takes the local result first. Viewers project that
    // revision on demand. The host exchange includes both for comparison.
    nlohmann::json update(const nlohmann::json& data, bool deferLevel = false);
    nlohmann::json exchange(const nlohmann::json& data, bool deferLevel = false);
    uint64_t picture() const { return presenter.serial(); }
    bool reuseViewer() const { return presenter.reuseViewer(); }
    void prepareViewer() const { presenter.prepareViewer(); }
    nlohmann::json commands() const;
    puck::ui::Presenter::Profile displayProfile() const { return presenter.usage(); }
    std::optional<puck::ui::Readout> loginSlot() const {
        if (face.view == puck::View::network && face.network && !face.network->webmin.empty())
            return face.pages.content().network.login;
        return {};
    }
    std::vector<uint32_t> observeSwitches(const std::vector<PkObservation>& samples, uint64_t generation,
                                          puck::Millis now);
    void onContact(puck::FaceView::OnContact callback) { widget.onContact(callback); }
    void touchSources(const PkEpoch& pins) {
        if (surface.sources(pins) && panel.viewing())
            panel.pointer(LV_EVENT_PRESS_LOST, 0, 0);
    }
    bool hasInput() const { return widget.hasInput() || surface.waiting() || !pending.empty(); }
    bool touching() const { return widget.touching(); }
    bool localContact() const { return widget.touching() || widget.hasInput() || surface.waiting(); }
    void stamp(nlohmann::json& action, bool handset);
    PkPermit permit(const PkPress& request, puck::Millis now) { return routing.permit(request, now); }
    PkMonitoring monitor(const PkMonitor& request, puck::Millis now) {
        PkMonitoring state{};
        if (session.exchange(PK_EVENT_MONITOR, now, request, state) != PK_STATUS_OK)
            throw std::invalid_argument("Invalid monitoring request");
        return state;
    }
    uint32_t service(const PkService& request, puck::Millis now) {
        uint32_t gate{};
        return session.exchange(PK_EVENT_SERVICE, now, request, gate) == PK_STATUS_OK ? gate : PK_GATE_REFUSE;
    }
    PkTicket review(const PkReview& request, puck::Millis now) {
        PkTicket result{};
        if (session.exchange(PK_EVENT_REVIEW, now, request, result) != PK_STATUS_OK)
            throw std::invalid_argument("Invalid approval request");
        return result;
    }
    uint64_t directTicket() const { return direct.operation(); }
    uint64_t lightTicket() const { return direct.light(); }
    PkTicket levelTicket() const { return volume.ticket(); }
    bool levelDue(puck::Millis now) const { return volume.due(now); }
    void cancelLevel(puck::Millis now) { volume.reset(now); }
    void volumeLimit(std::optional<double> limit) { config.volumeCeilingDb = limit; }
    void levelInput(puck::Millis started, puck::Millis received, const LevelEvidence* evidence,
                    uint64_t generation, puck::Millis signalAt = 0) {
        direct.supply(generation, signalAt);
        volume.supply(started, received, evidence, generation);
    }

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
        uint32_t commands{};
    };
    std::map<puck::Scene, IrKeypad> irKeypads;
    void loadIrKeypads(const nlohmann::json& wheel);
    bool checkTvInput = false;
    puck::Key playerKey = puck::Key::none; // For the adapter receipt only. Never replay a press.
    sim::Buttons buttons;
    puck::abi::Session session;
    VolumeControl volume{session};
    DirectControl direct{session};
    Routing routing{session};
    puck::ui::TouchSurface surface{session};
    void drain();
    std::optional<puck::ui::TouchSurface::Sample> cue;
    void clearCue();
    void motion(const PkMotion& input);
    PkNavigation navigation{};
    SceneControl scene;
    std::string observedScene, routeIssue;
    void bindHome();
    puck::Key sceneKey = puck::Key::none;
    void applyKey(puck::Key key);
    sim::ShortcutMenu keyboard;
    PairingMenu pairing;
    av::State outlets;
    SwitchFeedback switches;
    av::Millis sampled = 0;
    static void showPages(puck::Face& face, const page_config::Definition& pages);
    void refresh(const nlohmann::json& devices, puck::Millis now);
    sim::IrPreview ir;
    std::optional<denon::Reading> receiver;
    puck::Key tapped = puck::Key::none;
    void equipment(const nlohmann::json& data, std::optional<denon::Compression> compression);
    nlohmann::json remotes;
    RemotePanel panel;
    sim::HandsetMenu handsetMenu();
    std::string handsetKey;
    bool notifyDial = false;
    std::optional<denon::Compression> selectKey(const nlohmann::json& data, const std::string& role,
                                                const std::string& id = {});
    void handsetFeedback(const std::string& message, av::Millis now, const puck::OutputLog& log);
    nlohmann::json pending = nlohmann::json::object();
    puck::FaceView widget;
    puck::ui::Presenter presenter{session};
    void show();
    void press(puck::Key key);
};
} // namespace live_room
