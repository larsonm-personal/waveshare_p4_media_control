#pragma once
#include "dial.h"
#include "timing.h"
#include "password_card.h"
#include "equipment.h"
#include "capture.h"
#include "settings.h"
#include "web.h"
#include <knob_board.h>

namespace live_room {
struct DisplayLock {
    [[no_unique_address]] timing::Span duration{"display"};
    DisplayLock() {
        ESP_ERROR_CHECK(knob_board_display_lock(-1) ? ESP_OK : ESP_ERR_TIMEOUT);
        duration.acquired();
    }
    ~DisplayLock() { knob_board_display_unlock(); }
};

// The room runs whether or not a browser has connected. The main task and
// Webmin serialize input here. Each device task owns its network operations.
class Room {
public:
    void start(lv_display_t* display);
    unsigned tick();
#ifdef PUCK_BOARD_RELEASE
    void pollBoard();
#endif

private:
    struct Link {
        Worker worker;
        Observation sample;
        Json config;
        bool linked() const { return !config.empty(); }
    };
    std::mutex owner;
    mutable std::mutex leaseLock;
    void serveBrowser(bool firstLogin);
#ifdef PUCK_BOARD_RELEASE
    void mountBoard(lv_display_t* display);
    Time nextNetworkCheck{};
    bool maintenanceInput();
#endif
    Settings settings;
    Web web;
    PasswordCard password;
    std::unique_ptr<Dial> dial;
    std::map<std::string, Link> devices;
    LevelEvidence levelEvidence;
    std::deque<std::string> output;
    std::deque<Json> history;
    unsigned dropped = 0;
    Json frame, readings = Json::object(), keys = Json::object(), network = Json::object();
    Json pending = Json::object();
    std::string message, openForm;
    bool watch = true, sceneBusy = false, localHeld = false;
    unsigned sceneRun{}, version{};
    std::atomic<unsigned> controlGeneration{1};
    std::string controlBrowser;
    uint64_t picture{}, published{};
    unsigned displayedVersion{};
    std::string displayedAssets;
    // One latest authorized public image. A response takes its own copy
    // before releasing the room lock. Socket writes run after that.
    mutable uint64_t prepared{};
    mutable Json commands;
    Json dialView() const;
    Time expireAt{}, flushAt{}, noticeAt{}, retryAt{}, sceneAt{};
    lv_timer_t* refreshTimer{};
    unsigned nextDelay() const;
    bool observe(Time now);
    void collect(Time now);
    void advance(Json event, int steps = 0, const std::string* browser = nullptr);
    void render(Json& result);
    void deliver(const Job& job, const Response& reply);
    void send(Json action, bool handset, unsigned scene = 0, unsigned browser = 0);
    PkPermit authorize(const Job& job, uint32_t event);
    void dispatch(Job job);
    static Json routeSnapshot(const Json& values, bool shield);
    void record(std::string line);
    void trace(const Json& result);
    void refresh(const std::string& name);
    // A single authenticated browser may make setup changes at a time.
    struct Browser {
        std::string id;
        bool setup{};
        bool onDial{};
    };
    std::string setupOwner;
    uint64_t setupId{};
    Time setupUntil{};
    bool shieldPrompt{};
    void endSetup();
    void cancelAttempt();
    void expireAttempt();
    Capture capture;
    Json recording(const Browser& browser, const Json& form);
    RoutePins routePins(bool shield) const;
    Json castRoute;
    std::string castMessage;
    void watchCast(bool enable);
    void checkCast(Json& values);
    void bind(std::string name);
    void startAssistant();
    uint32_t service(Link& link, Job& job);
    Json assistantConfig() const;
    Json assistantSetup(const Browser& browser, const std::string& action, const Json& form);
    void saveAssistant();
    struct Enrollment;
    std::shared_ptr<Enrollment> enrollment;
    bool local(const std::string& address) const;
    void setup();
    Json sceneSample(Time now) const;
    Json state(const Browser& browser) const;
    Json api(const std::string& session, const std::string& action, const Json& form, bool post);
    Json input(const Browser& browser, const Json& form);
    Json settingsApi(const Browser& browser, const std::string& action, const Json& form, bool post);
    uint64_t editorGeneration{};
    Json buttons(const Json& form, bool post, std::unique_lock<std::mutex>& lock, timing::Span& span);
    Json volumeLimit() const;
    Json limit(const Browser& browser, const Json& form, std::unique_lock<std::mutex>& lock,
               timing::Span& span);
    void configure();
    void remember(Json& result, bool follow);
    void pairing(const Json& request, bool browser);
    Json begin(const Browser& browser, const std::string& name, Job job);
    Json poll(const Browser& browser, const Json& form);
    void received(const std::string& name, Completion& done);
    struct Attempt {
        std::string ticket, device, owner;
        uint64_t approval{};
        Op op{};
        uint32_t scope{};
        Time deadline{};
        std::string error;
        Json result;
        bool onDial{};
        bool complete = false;
    };
    std::optional<Attempt> attempt;
    std::map<std::string, Json> candidates;
    uint64_t candidateWindow{}, candidateBase{};
};
} // namespace live_room
