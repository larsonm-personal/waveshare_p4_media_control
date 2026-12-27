#pragma once
#include <review.h>
#include <atomic>
#include <optional>

namespace maintenance {
using Path = firmware::Source;
// Presentation only. A screen never selects the operation run by a worker.
enum class Screen {
    boot,
    menu,
    armed,
    receiving,
    copied,
    reading,
    review,
    installing,
    failed,
    reboot,
    room,
    opening,
    login,
    signingIn,
    closing,
    wifiReview,
    saving,
    mounting,
    wheelReview,
    applying,
    restarting,
    loadingSettings,
    checkingSettings,
    stopping,
    live
};

class Access {
public:
    bool acquire(Path path) {
        if (owner)
            return false;
        owner = path;
        return true;
    }
    bool owns(Path path) const { return owner == path; }
    void release() { owner.reset(); }

private:
    std::optional<Path> owner;
};

struct Progress {
    std::atomic<bool> cancel{false};
    std::atomic<unsigned> percent{0};
    const char* problem{};
    bool progress(size_t n, size_t total);
    bool fail(const char* message);
};

using Work = Screen (*)();
extern Progress job;
extern firmware::Review image;
extern std::atomic<Screen> screen;

// LVGL thread. The selected source keeps the lease across jobs and local review.
// The worker publishes its next screen after closing any active peripherals.
bool enter(Path source, void (*close)());
bool start(Screen activity, Work work);
bool working();
bool owns(Path source);
void stop(const char* problem = nullptr);
void approveImage();
void rejectImage();
} // namespace maintenance
