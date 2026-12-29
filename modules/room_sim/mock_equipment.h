#pragma once
#include "home/home_source.h"
#include <output_log.h>
#include <puck_session.hpp>
#include <array>
#include <functional>
#include <map>
#include <optional>
#include <string_view>

namespace sim {
// Keep the simulated transport alive while the dial is disconnected.
class MockPlayer {
public:
    enum class Clock { elapsed, fixed };
    explicit MockPlayer(Clock mode) : mode(mode) {}
    PlayerReport read(puck::Scene source, av::Millis now);
    void press(puck::Scene source, puck::Key key, av::Millis now);
    void remoteInput(av::Millis available);
    void standby();
    bool waiting(av::Millis now) const { return now < ready; }
    const char* nextTitle() const;
    int chapter() const { return sessions[active].track + 1; }

private:
    // Presets sharing one player also share its clock and chapter.
    struct Session {
        puck::Playback clock;
        int track = 0;
    };
    std::array<Session, static_cast<std::size_t>(puck::Scene::phone) + 1> sessions{};
    std::size_t active = 0;
    Clock mode;
    av::Millis ready = 0;
    bool joining = true;
};

// Simulator only. The receiver can follow TV standby, or both TV power commands.
enum class TvLink { independent, standby, both };
const char* tvLinkName(TvLink link);
std::optional<TvLink> tvLinkFromName(std::string_view name);
TvLink parseTvLink(std::string_view value);
const char* tvLinkDescription(TvLink link);

// Physical state persists across reconnects. The dial polls the room and player separately.
class MockEquipment {
public:
    enum class PlugTest { normal, slow, offline, stale, stuck };
    // External device facts only. A new controller must sample them again.
    // No commands, reply timers, player clocks or worker state travel here.
    struct Snapshot {
        bool on{}, tvOn{};
        std::string input;
        double db = -80.0;
        bool muted{};
        std::string sound;
        denon::Compression compression{};
        denon::DynamicVolume dynamicVolume{};
        bool dynamicEq{}, loudness{};
        TvLink link{};
        std::map<std::string, bool> outlets;
        std::string testId;
        PlugTest test{};
        av::TvSource tvSource{};
    };
    Snapshot snapshot(const SceneSet& room) const;
    explicit MockEquipment(const SceneSet& room, TvLink tvLink = TvLink::independent,
                           MockPlayer::Clock clock = MockPlayer::Clock::elapsed,
                           const Snapshot* existing = nullptr);
    MockPlayer player;
    PlayerReport readPlayer(puck::Scene source, av::Millis now);
    void remoteInput(av::Millis now, const puck::OutputLog& log);
    void reconfigure(const SceneSet& previous, const SceneSet& next);
    void submit(const av::Decision& step, const denon::Command* setting, av::Millis now,
                const std::function<void(const char*)>& sent);
    const denon::Reading& receiver() const { return avr; }
    void setLevel(const denon::Command& command, av::Millis now, const puck::OutputLog& log);
    bool levelAvailable(av::Millis now) const { return now >= levelDue; }
    void dropLevelReply(av::Millis now, const puck::OutputLog& log);
    bool replyArmed() const { return dropNext; }
    void remoteQuieter(av::Millis now, const puck::OutputLog& log);
    // Submitted writes still reach the mock device if the user changes scenes.
    const av::Command& inFlight() const { return pending; }
    TvLink tvLink() const { return link; }
    void setTvLink(TvLink next) { link = next; }
    bool tvChangedReceiver() const { return linkedChange; }
    bool receiverPending() const {
        return pending.device == av::Device::receiver ||
               (link != TvLink::independent && pending.device == av::Device::tv);
    }
    void read(av::State& seen, av::Millis now);
    bool receiverReporting() const { return reports; }
    void setReceiverReporting(bool online) { reports = online; }
    bool switchServiceOnline() const { return service; }
    void setSwitchServiceOnline(bool online) { service = online; }
    void setPlugTest(PlugTest scenario, std::size_t slot);
    void setPlugTest(PlugTest scenario) { setPlugTest(scenario, testSlot); }
    std::size_t testSwitch() const { return testSlot; }
    void setSwitch(std::size_t slot, av::Power state) { outlets.at(slot) = state; }
    PlugTest test() const { return mode; }
    std::string testLabel(const SceneSet& room) const;

private:
    PlayerRoutes sources;
    TvLink link;
    bool linkedChange = false;
    bool reports = true;
    bool service = true;
    PlugTest mode = PlugTest::normal;
    std::size_t testSlot = 0;
    void chooseInput(const std::string& input);
    void applyAudio();
    av::Power tv;
    av::TvSource tvSource;
    std::vector<av::Power> outlets;
    denon::Reading avr{};
    double floorDb;
    puck::abi::DemoSample actual;
    av::Millis levelDue = 0;
    bool dropNext = false;
    denon::Command audio{};
    av::Command pending;
    bool ignoreWrite = false;
    av::Millis due = 0;
};
const char* testName(MockEquipment::PlugTest test);
std::optional<MockEquipment::PlugTest> parseTest(std::string_view name);

// Fast-forward the simulated clock on a private copy of the equipment.
void runSwitchTrial(const SceneSet& room, MockEquipment copy, std::size_t slot, MockEquipment::PlugTest mode,
                    av::Millis& now, const puck::OutputLog& log);
} // namespace sim
