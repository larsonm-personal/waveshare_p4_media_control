// Run the actual worker on two independent host threads. Barriers delimit
// the worker's notification waits and a simulated blocking network read.
#include "equipment.h"
#include "wake.h"
#include <puck_transport.hpp>
#include <chrono>
#include <condition_variable>
#include <cstdlib>
#include <iostream>
#include <semaphore>
#include <thread>
#include <vector>

using namespace live_room;
using namespace std::chrono_literals;

#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr)) {                                                                                       \
            std::cerr << __LINE__ << " " #expr "\n";                                                         \
            std::abort();                                                                                    \
        }                                                                                                    \
    } while (false)

namespace {
std::atomic<int64_t> clockMs{100};
struct Stop {};
thread_local TestTask* running{};
std::vector<std::unique_ptr<TestTask>> tasks;
} // namespace

struct TestTask {
    std::thread thread;
    std::mutex mutex;
    std::condition_variable condition;
    unsigned notifications{}, parked{};
    bool stop{};

    void wait(unsigned count) {
        std::unique_lock lock(mutex);
        CHECK(condition.wait_for(lock, 5s, [&] { return parked >= count; }));
    }
    void finish() {
        {
            std::lock_guard lock(mutex);
            stop = true;
            condition.notify_one();
        }
        thread.join();
    }
};

int64_t esp_timer_get_time() {
    return clockMs.load() * 1000;
}
unsigned xTaskCreate(void (*entry)(void*), const char*, unsigned, void* arg, unsigned, TaskHandle_t* slot) {
    auto* task = tasks.emplace_back(std::make_unique<TestTask>()).get();
    *slot = task;
    task->thread = std::thread([=] {
        running = task;
        try {
            entry(arg);
        } catch (const Stop&) {
        }
    });
    return pdPASS;
}
void xTaskNotifyGive(TaskHandle_t task) {
    std::lock_guard lock(task->mutex);
    ++task->notifications;
    task->condition.notify_all();
}
unsigned ulTaskNotifyTake(unsigned, unsigned) {
    std::unique_lock lock(running->mutex);
    ++running->parked;
    running->condition.notify_all();
    running->condition.wait(lock, [] { return running->notifications || running->stop; });
    if (running->stop)
        throw Stop{};
    const auto count = running->notifications;
    running->notifications = 0;
    return count;
}

namespace {
class Peer final : public Driver {
public:
    std::atomic<bool> hold{};
    std::binary_semaphore entered{0}, release{0};
    std::atomic<unsigned> writes{}, polls{}, revision{1};
    void reset(const Json&) override {}
    unsigned period() const override { return 0; }
    Response run(const Job& job, Observation& sample) override {
        Response response;
        const auto started = nowMs();
        if (hold.exchange(false)) {
            entered.release();
            CHECK(release.try_acquire_for(5s));
        }
        sample = {};
        sample.sampled = started;
        sample.received = nowMs();
        sample.source = revision;
        if (job.op == Op::poll) {
            sample.value["poll"] = ++polls;
        } else if (!cancelled()) {
            ++writes;
            response.delivery = "sent";
            response.evidence = {job.level.operation, started, started, nowMs(), {-81, PK_FLAG_LEVEL}};
        }
        return response;
    }
};

Peer& launch(Worker& worker) {
    auto peer = std::make_unique<Peer>();
    auto* ptr = peer.get();
    worker.start("synthetic", std::move(peer));
    tasks.back()->wait(1);
    return *ptr;
}
} // namespace

int main() {
    wake::init();
    RoutePins pins{};
    pins[5] = {&wake::browserEpoch, wake::browserEpoch.load()};
    const auto before = epochs(pins, false);
    wake::fromSwitch();
    wake::fromSwitch();
    CHECK(!stillCurrent(pins) && epochs(pins, true).owner == before.owner + 2);
    CHECK(xSemaphoreTake(wake::ready, 0));
    CHECK(!xSemaphoreTake(wake::ready, 0));
    Worker avr, assistant;
    Peer& first = launch(avr);
    Peer& second = launch(assistant);
    CHECK(xSemaphoreTake(wake::ready, 0));
    CHECK(!xSemaphoreTake(wake::ready, 0));
    auto& a = *tasks[0];
    auto& b = *tasks[1];
    Observation sample;
    std::optional<Completion> result;
    CHECK(avr.read(sample, result) && !result && sample.generation);
    auto initial = avr.pin(sample);
    Job write;
    write.op = Op::send;
    write.level.operation = 22;
    write.expires = 1000;
    write.sources[0] = initial;
    second.hold = true;
    assistant.refresh();
    CHECK(second.entered.try_acquire_for(5s));

    // A stalled HA read must not prevent submission or readback elsewhere.
    first.hold = true;
    CHECK(avr.submit(write));
    CHECK(first.entered.try_acquire_for(5s));
    CHECK(avr.busy() && !avr.submit(write));
    clockMs = 150;
    first.release.release();
    a.wait(2);
    CHECK(avr.busy() && !avr.submit(write));
    clockMs = 200;
    avr.refresh();
    a.wait(3);
    CHECK(avr.read(sample, result) && result && !avr.busy());
    CHECK(sample.sampled == 200 && sample.value.contains("poll"));
    const auto& proof = result->response.evidence;
    CHECK(proof.operation == 22 && proof.started == 100 && proof.received == 150);
    CHECK(proof.sample.level == -81 && proof.source == sample.generation);
    CHECK(!avr.read(sample, result));
    result.reset();
    CHECK(first.writes == 1);
    second.release.release();
    b.wait(2);

    // Revoke during a preflight read. An unrelated cancellation is harmless.
    write.level.operation = 23;
    first.hold = true;
    CHECK(avr.submit(write));
    CHECK(first.entered.try_acquire_for(5s));
    avr.revoke(22);
    avr.revoke(23);
    first.release.release();
    a.wait(4);
    CHECK(avr.read(sample, result) && result && result->response.delivery == "blocked");
    CHECK(first.writes == 1 && !avr.busy());
    result.reset();

    // Mirror the physical station-loss hook while both a browser approval
    // and a device request are outstanding. A new setup owner may reuse
    // neither the old permission nor a delayed result from the same device.
    puck::abi::Session dial;
    PkTicket ticket{};
    auto review = [&](uint64_t time, PkReview request) {
        CHECK(dial.exchange(PK_EVENT_REVIEW, time, request, ticket) == PK_STATUS_OK);
        return ticket.operation;
    };
    const auto window = review(100, {0, 0, 0, PK_REVIEW_OPEN, 0});
    const auto granted = review(101, {window, 1, 0, PK_REVIEW_BEGIN, PK_SCOPE_BROWSER});
    CHECK(window && granted);
    // A link change retires the slot before a delayed old worker can return.
    first.hold = true;
    write.level.operation = 24;
    CHECK(avr.submit(write));
    CHECK(first.entered.try_acquire_for(5s));
    review(102, {0, 0, granted, PK_REVIEW_CANCEL, 0});
    review(103, {window, 0, 0, PK_REVIEW_CLOSE, 0});
    ++wake::browserEpoch;
    avr.configure({{"link", 2}});
    CHECK(!review(104, {window, 1, granted, PK_REVIEW_FINISH, PK_SCOPE_BROWSER}));
    CHECK(!review(105, {window, 1, 0, PK_REVIEW_BEGIN, PK_SCOPE_BROWSER}));
    const auto reopened = review(106, {0, 0, 0, PK_REVIEW_OPEN, 0});
    const auto retry = review(107, {reopened, 2, 0, PK_REVIEW_BEGIN, PK_SCOPE_BROWSER});
    CHECK(reopened && reopened != window && retry && retry != granted);
    CHECK(!review(108, {window, 1, granted, PK_REVIEW_FINISH, PK_SCOPE_BROWSER}));
    CHECK(review(109, {reopened, 2, retry, PK_REVIEW_FINISH, PK_SCOPE_BROWSER}) == retry);
    CHECK(!initial.current() && !avr.busy());
    write.level.operation = 25;
    CHECK(avr.submit(write));
    first.release.release();
    // A restart passes straight through the loop. Its outstanding task
    // notification also schedules a background poll after the new job.
    a.wait(6);
    CHECK(avr.read(sample, result) && result && result->job.level.operation == 25);
    CHECK(result->response.delivery == "blocked" && first.writes == 1);
    result.reset();

    // Refresh the pin, complete once, and reject an expired dispatch.
    write.sources[0] = avr.pin(sample);
    write.level.operation = 26;
    CHECK(avr.submit(write));
    a.wait(7);
    CHECK(avr.read(sample, result) && result && result->response.delivery == "sent" && first.writes == 2);
    result.reset();
    clockMs = write.expires;
    CHECK(avr.submit(write));
    a.wait(8);
    CHECK(avr.read(sample, result) && result && result->response.delivery == "blocked" && first.writes == 2);
    result.reset();

    // Lose two poll values while the owner is delayed. Identity still changed.
    first.revision = 2;
    avr.refresh();
    a.wait(9);
    first.revision = 1;
    avr.refresh();
    a.wait(10);
    CHECK(!stillCurrent(write.sources));
    CHECK(avr.read(sample, result) && !result && sample.source == 1);
    // Direct and scene operations are independent of level operation numbering.
    clockMs = 300;
    write.sources[0] = avr.pin(sample);
    write.level = {};
    for (unsigned index = 0; index < 2; ++index) {
        write.direct = index == 0 ? 25 : 0;
        write.scene = index == 1 ? 25 : 0;
        first.hold = true;
        CHECK(avr.submit(write));
        CHECK(first.entered.try_acquire_for(5s));
        avr.revoke(25);
        avr.withdraw(write.direct, write.scene);
        first.release.release();
        a.wait(11 + index);
        CHECK(avr.read(sample, result) && result && result->response.delivery == "blocked" &&
              first.writes == 2);
        result.reset();
    }
    a.finish();
    b.finish();
    std::cout << "Device worker ordering, identity, expiry, slot and cancellation passed\n";
}
