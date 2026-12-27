#include "session.h"
#include "settings/import.h"
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <cstdio>

namespace maintenance {
Progress job;
firmware::Review image;
std::atomic<Screen> screen{Screen::room};

bool Progress::fail(const char* message) {
    problem = message;
    return false;
}

bool Progress::progress(size_t n, size_t total) {
    if (cancel)
        return fail("Transfer cancelled");
    const unsigned pc = total ? n * 100 / total : 0;
    if (pc / 5 != percent.load() / 5) {
        std::printf("OTA progress %u\n", pc);
        vTaskDelay(1);
    }
    percent = pc;
    return true;
}

namespace {
Access access;
std::atomic<bool> busy{false};
Work operation;
void (*closeSource)();
const char* stopReason;

void finish(Screen next) {
    if (next == Screen::failed || next == Screen::menu || next == Screen::room) {
        // Stop HTTPS and USB before discarding anything a handler could still use.
        closeSource();
        access.release();
        edits.discard();
        firmware::abort();
        if (next == Screen::failed && !job.problem)
            job.fail(*firmware::error() ? firmware::error() : "Transfer failed");
    }
    screen = next;
    busy = false;
}

void worker(void*) {
    const auto next = operation();
    if (job.cancel && next != Screen::room && next != Screen::reboot)
        job.fail("Transfer cancelled");
    finish(job.problem ? Screen::failed : next);
    vTaskDelete(nullptr);
}

Screen stopSession() {
    rejectImage();
    if (stopReason) {
        job.fail(stopReason);
        return Screen::failed;
    }
    std::printf("OTA cancelled\n");
    return Screen::menu;
}

} // namespace

bool working() {
    return busy.load();
}

bool owns(Path source) {
    return access.owns(source);
}

bool enter(Path source, void (*close)()) {
    if (working() || screen != Screen::menu || !access.acquire(source))
        return false;
    image.source = source;
    image.file = {};
    closeSource = close;
    screen = Screen::armed;
    return true;
}

bool start(Screen activity, Work work) {
    if (working() || !owns(image.source))
        return false;
    busy = true;
    job.cancel = false;
    job.percent = 0;
    job.problem = nullptr;
    operation = work;
    screen = activity;
    if (xTaskCreate(worker, "maintenance", 32768, nullptr, 4, nullptr) != pdPASS) {
        job.fail("Cannot start worker");
        finish(Screen::failed);
        return false;
    }
    return true;
}

void stop(const char* problem) {
    if (working()) {
        if (screen != Screen::installing)
            job.cancel = true;
        return;
    }
    stopReason = problem;
    start(Screen::stopping, stopSession);
}

} // namespace maintenance
