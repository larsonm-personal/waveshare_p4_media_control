#pragma once
#include "scene_planner.h"
#include "home/home_source.h"
#include "home/equipment_actions.h"
#include <output_log.h>
#include <optional>
#include <memory>

namespace sim {
using Switches = std::vector<switch_plan::Switch>;
std::string deviceName(const av::Command& command, const Switches& switches);
bool staleSwitch(const av::Decision& step, const av::State& readings, av::Millis now);
// The receiver snapshot and the input sample come from the same poll.
bool currentAudioSource(const av::State& seen, const denon::Reading& receiver, av::Millis now);
const char* powerName(av::Power value);
std::string publicRoute(const std::string& input);
std::string audioValue(const denon::Command& value);
std::string request(const av::Command& cmd, const SceneTarget& target, const Switches& switches);

// A separate outlet transport may replace just the room's switch readings
// and actions. The host owns it. The Rust planner owns timing and retries.
struct SwitchPort {
    virtual void startScene() = 0;
    virtual bool activateLighting(const std::string& role) = 0;
    virtual const av::Command& sample(av::State& seen, av::Millis now) = 0;
    // Report the channel only when a write was dispatched.
    virtual const char* poll(const av::Decision& step, av::Millis now) = 0;

protected:
    ~SwitchPort() = default;
};

// The live session and the standalone headless simulator use the same
// observation and delivery path. Only one planner owns a selection.
struct ScenePoll {
    ScenePoll(SceneTarget& target, const av::State& seen, const denon::Reading& sample, av::Millis at,
              const av::Command& pending, std::string& reason, puck::OutputLog& log)
        : scene(target), readings(seen), receiver(sample), now(at), waiting(pending), branch(reason),
          output(log) {}
    SceneTarget& scene;
    const av::State& readings;
    const denon::Reading& receiver;
    av::Millis now;
    const av::Command& waiting;
    std::string& branch;
    puck::OutputLog& output;
};

// One controller for the entire session. The host supplies time and an
// equipment adapter. Replacing the goal leaves its accepted writes intact.
class SceneHost {
public:
    SceneHost(const SceneSet& room, puck::OutputLog log, bool linkedTv,
              std::unique_ptr<ScenePlanner> planner);
    virtual ~SceneHost() = default;
    SceneHost(SceneHost&&) = default;
    SceneHost& operator=(SceneHost&&) = default;
    SwitchPort* outlets = nullptr;
    bool rokuIrReady = false; // Only a host with a usable IR route can enable Roku navigation.
    void setConnected(bool connected, av::Millis now);
    bool connected() const { return online; }
    bool canReconfigure() const {
        return online && !running && !manualPending() && status().phase == av::Phase::ready;
    }
    bool changeTvGuard(bool linked);
    bool following() const { return scene.id.empty(); }
    std::optional<std::size_t> unconfirmedGuard(const av::State& observed, av::Millis now) const;
    bool roomOff(av::Millis now) const;
    bool off(av::Millis now) const { return shuttingDown() || (following() && roomOff(now)); }
    void select(const SceneTarget& target, av::Millis now);
    bool retry(av::Millis now);
    void cancel(av::Millis now);

    // A transport with separate sample and delivery messages uses the same
    // worker as tick(). Only acknowledge a write that actually left the host.
    const AudioTarget* poll(av::State sample, const denon::Reading& receiver, av::Millis now);
    void dispatched(av::Millis now, const char* channel);

    std::string_view homeScene(const SceneSet& room, av::Millis now) const;
    bool pending() const { return running; }
    bool shuttingDown() const { return scene.id == "off"; }
    const SceneTarget& target() const { return scene; }
    const std::string& ruleResult() const { return branch; }
    const av::Decision& status() const { return worker->status(); }
    const av::State& seen() const { return readings; }
    const PlayerRoutes& inputs() const { return routes; }
    bool tvRouteMatches(av::Millis now) const {
        return routes.acceptsTv(readings.input.at(now), readings.activeTvSource(now),
                                following() ? nullptr : &scene.equipment);
    }
    puck::Scene attachedPlayer() const { return routed; }
    bool playing(av::Millis now) const { return controls(now).playback && player.clock.playingAt(now); }
    puck::Controls controls(av::Millis now) const;
    puck::Navigation navigation(av::Millis now) const;
    const PlayerReport& playerReport() const { return player; }
    const Switches& switchRoles() const { return switches; }
    unsigned maxAttempts() const { return policy.maxAttempts; }
    std::string groupLabel(const av::Decision& step) const;
    std::string blockedAction(const av::Command& cmd, av::Millis now) const;

    puck::OutputLog output;
    const denon::Reading* availableReceiver(const denon::Reading& receiver, av::Millis now) const {
        return online && !running && !receiverPending && !inputPending && !shuttingDown() &&
                       readings.receiver.at(now) != av::Power::unknown
                   ? &receiver
                   : nullptr;
    }

private:
    friend class SceneRun;
    virtual bool manualPending() const { return false; }
    virtual void cancelManual(av::Millis, const char*) {}
    void start(av::Millis now, bool manualRetry);
    void checkFeedback(const denon::Reading& receiver, av::Millis now);
    const AudioTarget* advance(const denon::Reading& receiver, const av::Command& inFlight, bool linkedChange,
                               av::Millis now);
    void report(const av::Decision& step, av::Millis now, unsigned previousAttempt,
                const char* channel = nullptr);
    puck::Scene route(av::Millis now);
    void discardEarlierReadings();

    av::Policy policy;
    Switches switches;
    std::vector<std::string> groupLabels;
    std::unique_ptr<ScenePlanner> worker;
    av::State readings;
    // One accepted write at a time, even if its transport has already returned.
    av::Command checking;
    av::Millis sentAt = 0;
    SceneTarget scene;
    std::string branch;
    PlayerRoutes routes;
    puck::Scene routed = puck::Scene::off;
    PlayerReport player;
    av::Millis reconnectedAt = 0;
    bool online = true;
    bool running = false, receiverPending = false, inputPending = false;
};
// The demonstration and headless C++ consumer have an additional local
// equipment loop. Firmware supplies receipts separately and never instantiates it.
class SceneRun : public SceneHost {
public:
    SceneRun(const SceneSet& room, puck::OutputLog log, bool linkedTv = false,
             std::unique_ptr<ScenePlanner> planner = std::make_unique<ScenePlanner>())
        : SceneHost(room, std::move(log), linkedTv, std::move(planner)), goals(room.timing) {}
    EquipmentActions goals;
    // Read once and submit at most one command. The adapter owns the write slot.
    template <class Equipment> void tick(Equipment& devices, av::Millis now) {
        if (!online)
            return;
        devices.read(readings, now);
        const auto& equipment = devices.inFlight();
        const auto& switchStatus = outlets ? outlets->sample(readings, now) : equipment;
        if (reconnectedAt)
            discardEarlierReadings();
        const auto& waiting = equipment.device == av::Device::none ? switchStatus : equipment;
        if (outlets && goals.accessories.pending()) {
            const auto step = goals.accessories.poll(readings, now, waiting, output);
            if (const auto* channel = outlets->poll(step, now))
                goals.accessories.sent(now, output, channel);
        } else {
            const auto* setting = advance(devices.receiver(), waiting, devices.tvChangedReceiver(), now);
            const bool send = status().phase == av::Phase::send;
            const auto sent = [&](const char* channel) { dispatched(now, channel); };
            if (outlets && (!send || status().command.device == av::Device::outlet)) {
                if (const auto* channel = outlets->poll(status(), now))
                    sent(channel);
            } else if (send) {
                // The adapter calls back during submit only if it dispatches the write.
                devices.submit(status(), setting ? &setting->value : nullptr, now, sent);
            }
        }
        receiverPending = devices.receiverPending();
        inputPending = devices.inFlight().device == av::Device::input;
        routed = route(now);
        player = routed == puck::Scene::off ? PlayerReport{} : devices.readPlayer(routed, now);

        // Wait for a previously accepted write before comparing a newer target.
        if (goals.receiver.pending() && devices.inFlight().device == av::Device::none) {
            const auto* reading = availableReceiver(devices.receiver(), now);
            if (const auto change = goals.receiver.poll(reading, now, output, true).change) {
                const denon::Command command = *change;
                const av::Decision step{av::Phase::send,
                                        {av::Device::audio, av::Power::unknown, {}, "Compression"}};
                devices.submit(step, &command, now,
                               [&](const char* channel) { goals.receiver.sent(now, output, channel); });
            }
        }
    }

private:
    bool manualPending() const override { return goals.accessories.pending(); }
    void cancelManual(av::Millis now, const char* reason) override {
        goals.receiver.cancel(now, output, reason);
        goals.accessories.cancel(now, output, reason);
    }
};
} // namespace sim
