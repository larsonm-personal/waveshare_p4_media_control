#pragma once
#include "private_store.h"
#include "level_evidence.h"
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>

namespace live_room {
using Time = uint64_t;
Time nowMs();

struct Observation {
    Json value = Json::object(), keys = Json::array(), inputs = Json::object();
    Time sampled{}, received{}, signalAt{};
    // A transition can disappear before the owner sees the latest poll.
    unsigned source{}, generation{};
    std::vector<PkObservation> switches{};
};
enum class Op {
    poll,
    send,
    route,
    guard,
    pair,
    inputs,
    picture,
    discover,
    catalog,
    account,
    assign,
    startShield,
    usb
};
struct Response;
// The static room owns every source for the lifetime of the workers. A
// ticket can be revoked while queued or while a different worker is reading.
struct SourcePin {
    const std::atomic<unsigned>* serial{};
    unsigned seen{};
    bool current() const { return !serial || serial->load() == seen; }
};
// Receiver, TV, Shield, assistant, installed control map and browser.
using RoutePins = std::array<SourcePin, 6>;
inline PkEpoch epochs(const RoutePins& pins, bool current) {
    auto read = [&](std::size_t i) {
        const auto& pin = pins[i];
        return current && pin.serial ? pin.serial->load() : pin.seen;
    };
    return {read(4), read(5), read(0), read(1), read(2), read(3)};
}
inline bool stillCurrent(const RoutePins& pins) {
    return std::all_of(pins.begin(), pins.end(), [](const SourcePin& pin) { return pin.current(); });
}
struct Job {
    Op op = Op::poll;
    Json data = Json::object();
    Json shown = Json::object();
    Time expires{}, issued{};
    PkTicket level{};
    uint64_t direct{}, press{};
    uint32_t lane{};
    RoutePins sources{};
    unsigned scene{};
    bool handset{};
    uint64_t approval{};
    // Run a setup read on the device's own task. Commit only after the
    // controller checks that the request is still current.
    std::function<Response()> inspect;
};
struct Response {
    std::string delivery = "blocked";
    std::string error;
    Json value = Json::object();
    Json save{};
    std::function<bool()> commit{};
    LevelEvidence evidence{};
};
struct Completion {
    Job job;
    Response response;
};

// A driver and all of its sockets live on just one task. The controller
// supplies a snapshot of what was shown when the action was selected.
class Driver {
public:
    virtual ~Driver() = default;
    virtual void reset(const Json& config) = 0;
    virtual Response run(const Job& job, Observation& sample) = 0;
    virtual unsigned period() const = 0;
    std::function<bool()> cancelled;
    std::function<bool()> waiting;
};

std::unique_ptr<Driver> discoveryDriver(std::function<bool(const std::string&)> nearby);
std::unique_ptr<Driver> receiverDriver();
std::unique_ptr<Driver> shieldDriver();
std::unique_ptr<Driver> televisionDriver();

// Polls never hold the dial lock. At most one explicit request is outstanding
// per device. Changing a link invalidates any result from its old connection.
class Worker {
public:
    void start(const char* name, std::unique_ptr<Driver> handler);
    void configure(Json profile);
    bool submit(Job job);
    bool busy();
    void revoke(uint64_t operation);
    void withdraw(uint64_t direct, unsigned scene);
    SourcePin pin(const Observation& shown) const { return {&serial, shown.generation}; }
    SourcePin linkPin() const { return {&serial, serial.load()}; }
    unsigned generation() const { return serial.load(); }
    void refresh();
    bool read(Observation& current, std::optional<Completion>& result);

private:
    std::mutex lock;
    TaskHandle_t task{};
    std::unique_ptr<Driver> driver;
    std::atomic<unsigned> version{1}, serial{1};
    std::atomic<bool> revoked{false};
    uint64_t levelOperation{}, directOperation{};
    unsigned sceneOperation{};
    Json config;
    Observation sample;
    bool occupied = false, updated = false;
    std::optional<Job> next;
    std::optional<Completion> reply;
    void run();
};
} // namespace live_room
