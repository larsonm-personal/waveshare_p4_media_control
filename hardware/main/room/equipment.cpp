#include "equipment.h"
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
    config = std::move(profile);
    sample = {};
    updated = true;
    occupied = false;
    next.reset();
    reply.reset();
    refresh();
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
    }
    return true;
}
void Worker::run() {
    unsigned active = 0;
    Observation observed;
    driver->cancelled = [this, &active] { return version != active; };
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
        Response response;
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
            sample = observed;
            updated = true;
            if (job.op != Op::poll)
                reply = Completion{std::move(job), std::move(response)};
        }
        const auto delay = driver->period();
        ulTaskNotifyTake(pdTRUE, delay ? pdMS_TO_TICKS(delay) : portMAX_DELAY);
    }
}
} // namespace live_room
