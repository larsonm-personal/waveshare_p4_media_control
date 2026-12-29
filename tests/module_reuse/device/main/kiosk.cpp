// A kiosk using only public client APIs. Verify inactive controls before
// letting anyone enroll a screen. No network interfaces are brought up.
#include <android_tv.h>
#include <monitor.h>
#include <observer.h>
#include <tests/messages.h>
#include <webos.h>
#include <cstdio>

namespace {
bool test() {
    using namespace android_tv;
    webos::Client screen;
    if (screen.connect({"192.0.2.4", {}, false}, "", "Museum kiosk") != webos::Registration::rejected ||
        screen.press("up") != webos::Delivery::unavailable)
        return false;
    Pairing pairing;
    if (pairing.start("192.0.2.7", "Museum kiosk", [] { return true; }))
        return false;
    Remote box;
    box.close();
    if (box.connected() || box.poll() || box.press("up", box.status().revision) != Remote::Delivery::blocked)
        return false;
    heos::Observer audio;
    cast_status::Monitor stream("192.0.2.5");
    auto volatile read = &cast_status::Monitor::read;
    auto volatile enroll = &Pairing::start;
    std::printf("client bytes LG=%u Android=%u HEOS=%u Cast=%u pairing=%u\n", unsigned(sizeof(screen)),
                unsigned(sizeof(box)), unsigned(sizeof(audio)), unsigned(sizeof(stream)),
                unsigned(sizeof(Pairing)));
    return read && enroll && !audio.poll() && lan::tests::messages();
}
} // namespace
extern "C" void app_main() {
    std::puts(test() ? "Kiosk clients passed" : "Kiosk clients failed");
}
