#pragma once
#include "private_store.h"
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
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
    Time sampled{};
    bool operator==(const Observation&) const = default;
};
enum class Op {
    poll,
    send,
    route,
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
struct Job {
    Op op = Op::poll;
    Json data = Json::object();
    Json shown = Json::object();
    Time expires{};
    unsigned scene{};
    bool handset{};
    std::string ticket;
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
    void refresh();
    bool read(Observation& current, std::optional<Completion>& result);

private:
    std::mutex lock;
    TaskHandle_t task{};
    std::unique_ptr<Driver> driver;
    std::atomic<unsigned> version{1};
    Json config;
    Observation sample;
    bool occupied = false, updated = false;
    std::optional<Job> next;
    std::optional<Completion> reply;
    void run();
};
} // namespace live_room
