#include "equipment.h"
#include "timing.h"
#include "wake.h"
#include <esp_timer.h>
#include <utility>

namespace live_room {
Time nowMs() {
    return esp_timer_get_time() / 1000;
}

void Worker::start(const char* name, std::unique_ptr<Driver> handler) {
    driver = std::move(handler);
    if (xTaskCreate([](void* ctx) { static_cast<Worker*>(ctx)->run(); }, name, 20 * 1024, this, 2, &task) !=
        pdPASS)
        throw std::runtime_error("Equipment task could not start");
}
void Worker::configure(Json profile) {
    std::lock_guard guard(lock);
    ++version;
    ++serial;
    revoked = false;
    levelOperation = directOperation = 0;
    sceneOperation = 0;
    config = std::move(profile);
    sample = {};
    updated = true;
    wake::signal();
    occupied = false;
    next.reset();
    reply.reset();
    refresh();
}
void Worker::revoke(uint64_t operation) {
    std::lock_guard guard(lock);
    if (operation && operation == levelOperation) {
        revoked = true;
        wake::signal();
    }
}
void Worker::withdraw(uint64_t direct, unsigned scene) {
    std::lock_guard guard(lock);
    if ((direct && directOperation == direct) || (scene && sceneOperation == scene)) {
        revoked = true;
        wake::signal();
    }
}
bool Worker::busy() {
    std::lock_guard guard(lock);
    return occupied;
}
void Worker::refresh() {
    if (task)
        xTaskNotifyGive(task);
}
bool Worker::submit(Job job) {
    std::lock_guard guard(lock);
    if (!task || occupied)
        return false;
    occupied = true;
    levelOperation = job.level.operation;
    directOperation = job.direct;
    sceneOperation = job.scene;
    next = std::move(job);
    refresh();
    return true;
}
bool Worker::read(Observation& current, std::optional<Completion>& result) {
    std::lock_guard guard(lock);
    if (!updated)
        return false;
    updated = false;
    current = std::move(sample);
    if (reply) {
        result = std::exchange(reply, std::nullopt);
        occupied = false;
        levelOperation = directOperation = 0;
        sceneOperation = 0;
        revoked = false;
    }
    return true;
}
void Worker::run() {
#ifdef PUCK_TIMING
    timing::watchTask();
#endif
    unsigned active = 0;
    Observation observed;
    unsigned lastSource = 0;
    RoutePins sources{};
    driver->waiting = [this] {
        std::lock_guard guard(lock);
        return next.has_value();
    };
    driver->cancelled = [this, &active, &sources] {
        return version != active || revoked || !stillCurrent(sources);
    };
    while (true) {
        Job job;
        Json profile;
        bool changed;
        {
            std::lock_guard guard(lock);
            changed = active != version;
            if (changed) {
                active = version;
                profile = config;
                observed = {};
            }
            if (next) {
                job = std::move(*next);
                next.reset();
            }
        }
        sources = job.sources;
        Response response;
        const bool sending = job.op == Op::send;
        if (sending)
            timing::mark("worker");
        try {
            if (changed)
                driver->reset(profile);
            if (job.expires && nowMs() >= job.expires)
                response.error = "Request expired. Nothing sent.";
            else if (!driver->cancelled())
                response = job.inspect ? job.inspect() : driver->run(job, observed);
        } catch (const std::exception&) {
            response.error = "Device request failed.";
            if (job.op == Op::send)
                response.delivery = "uncertain";
            if (job.op == Op::poll)
                observed = {};
        }
        {
            std::lock_guard guard(lock);
            if (active != version)
                continue;
            if (lastSource != observed.source) {
                lastSource = observed.source;
                ++serial;
            }
            sample = observed;
            sample.generation = serial.load();
            if (response.evidence.operation)
                response.evidence.source = sample.generation;
            for (auto& item : sample.switches)
                item.source = sample.generation;
            updated = true;
            if (job.op != Op::poll)
                reply = Completion{std::move(job), std::move(response)};
        }
        if (sending)
            timing::mark("complete");
        wake::signal();
        const auto delay = driver->period();
        ulTaskNotifyTake(pdTRUE, delay ? pdMS_TO_TICKS(delay) : portMAX_DELAY);
    }
}
} // namespace live_room
