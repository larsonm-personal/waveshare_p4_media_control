#include "server.h"
#include "updates/update_view.h"
#include <cstdio>

namespace maintenance::webmin {
int loginStatus;
namespace {
lv_obj_t* countdown;
lv_obj_t* loginPrompt;
unsigned lastWait, seconds;
} // namespace
void draw(Screen shown, bool details) {
    using namespace update_view;
    loginPrompt = nullptr;
    countdown = nullptr;
    switch (shown) {
    case Screen::opening:
    case Screen::closing:
    case Screen::signingIn:
        line("LAN admin", 132, &lv_font_montserrat_28);
        line(shown == Screen::opening   ? "Opening HTTPS"
             : shown == Screen::closing ? "Closing HTTPS"
                                        : "Signing in",
             212, titleFont(), style.dial.accent);
        if (shown == Screen::signingIn)
            buttons(layout::signingIn);
        break;
    case Screen::login:
    case Screen::armed:
    case Screen::copied:
        seconds = 0;
        if (shown == Screen::login && details) {
            countdown = certificate(portal.endpoint(), portal.certificateSha256());
            std::printf("OTA LAN certificate %s\n", portal.certificateSha256().c_str());
            break;
        }
        line("LAN admin", 81, &lv_font_montserrat_28);
        line("Time remaining", 134, labelFont(), style.dial.secondary);
        countdown = line("", 184, readoutFont(), style.dial.accent);
        if (shown == Screen::armed) {
            buttons(layout::sharing);
        } else {
            const char* prompt = loginStatus == 403   ? "Network refused"
                                 : loginStatus == 401 ? "Sign-in failed"
                                                      : "Sign in through Webmin";
            loginPrompt =
                line(prompt, 240, titleFont(), loginStatus >= 400 ? style.dial.warning : style.dial.text);
            lastWait = 11;
            buttons(layout::login);
        }
        break;

    default:
        break;
    }
}

bool refresh(Screen shown) {
    if (shown != Screen::login && shown != Screen::armed)
        return true;
    const auto left = portal.remaining();
    if (!left || !portal.connected() || job.cancel) {
        if (!portal.connected())
            std::printf("OTA LAN changed\n");
        if (!left)
            std::printf("OTA LAN expired\n");

        start(Screen::closing, [] { return Screen::menu; });
        return false;
    }
    if (shown == Screen::login && lastWait != portal.retryAfter()) {
        lastWait = portal.retryAfter();
        if (loginPrompt) {
            if (lastWait)
                lv_label_set_text_fmt(loginPrompt, "Try again in %u s", lastWait);
            else if (loginStatus == 401 || loginStatus == 429)
                lv_label_set_text(loginPrompt, "Try signing in again");
        }
        std::printf("OTA LAN retry %u\n", lastWait);
    }
    if (seconds != left) {
        seconds = left;
        lv_label_set_text_fmt(countdown, "%02u:%02u", left / 60, left % 60);
        std::printf("OTA LAN time %u\n", left);
    }

    return true;
}
} // namespace maintenance::webmin
