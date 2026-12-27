// Native comparison tool for the firmware dial. The live service boots ESP-EMU.
#include <dial.h>
#include <iostream>

int main() try {
    nlohmann::json request;
    std::cin >> request;
    lv_init();
    auto* screen = lv_display_create(puck::ui::diameter, puck::ui::diameter);
    live_room::Dial dial(lv_screen_active());
    std::cout << dial.exchange(request).dump(-1, ' ', true) << '\n';
    lv_display_delete(screen);
    lv_deinit();
    return 0;
} catch (const std::exception&) {
    return 1;
}
