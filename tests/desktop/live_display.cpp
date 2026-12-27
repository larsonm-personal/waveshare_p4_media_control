#include <dial.h>
#include <iostream>
#include <utility>
#include <vector>

// Use the live dial's normal refresh boundary. An unchanged RGB565 buffer alone
// cannot tell us whether LVGL spent time repainting the same picture.
int main() {
    using Json = nlohmann::json;
    constexpr int side = puck::ui::diameter;
    lv_init();
    auto* display = lv_display_create(side, side);
    std::vector<uint16_t> pixels(side * side);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB565);
    lv_display_set_buffers(display, pixels.data(), nullptr, side * side * 2, LV_DISPLAY_RENDER_MODE_FULL);
    int flushes = 0;
    lv_display_set_user_data(display, &flushes);
    lv_display_set_flush_cb(display, [](lv_display_t* d, const lv_area_t*, uint8_t*) {
        ++*static_cast<int*>(lv_display_get_user_data(d));
        lv_display_flush_ready(d);
    });
    int requests = 0;
    lv_display_add_event_cb(
        display, [](lv_event_t* e) { ++*static_cast<int*>(lv_event_get_user_data(e)); },
        LV_EVENT_REFR_REQUEST, &requests);

    // A loader enables the remote picker. The test never opens a drawing.
    live_room::Dial dial(lv_screen_active(), [](std::string_view) { return live_room::Handset{}; });
    std::vector<uint16_t> previousPixels(pixels.size());
    Json previousCommands;
    bool ok = true;
    auto check = [&](const char* step, const Json& input, bool changed) {
        requests = flushes = 0;
        auto reply = dial.exchange(input);
        lv_refr_now(display);
        const bool pixelsChanged = pixels != previousPixels;
        const bool commandsChanged = reply.at("commands") != previousCommands;
        if (requests != int(changed) || flushes != int(changed) || pixelsChanged != changed ||
            commandsChanged != changed) {
            std::cerr << step << " expected " << int(changed) << " redraws, got " << requests
                      << " requests and " << flushes << " flushes, pixels changed " << pixelsChanged
                      << ", Webmin changed " << commandsChanged << '\n';
            ok = false;
        }
        previousPixels = pixels;
        previousCommands = std::move(reply.at("commands"));
        return reply;
    };
    const Json poll = {{"readings", Json::object()}};
    check("Home", {{"wheel", sim::factorySettings()}, {"readings", Json::object()}}, true);
    check("same Home", poll, false);
    check("remote picker", {{"gesture", "touch 307 75 307 75"}}, true);
    check("unchanged picker", poll, false);
    check("Settings", {{"page", "settings"}}, true);
    check("unchanged poll", poll, false);
    check("at top", {{"gesture", "turn 1"}}, false);
    check("swipe", {{"gesture", "touch 233 270 233 190"}}, true);
    check("same rows", poll, false);
    check("turn back", {{"gesture", "turn 4"}}, true);
    check("timer tap", {{"gesture", "touch 233 143 233 143"}}, true);
    check("after save", poll, false);
    check("pairing", {{"page", "pairing"}}, true);
    const Json tap = {{"gesture", "touch 233 143 233 143"}};
    check("find", tap, true);
    auto results = [](const char* id) {
        Json match = {{"label", "Receiver"}, {"note", "Main zone"}, {"id", id}};
        return Json{{"pairing", {{"matches", Json::array({match})}}}};
    };
    check("first match", results("old"), true);
    // Keep a real LVGL contact down across an invisible change in row identity.
    auto* touch = lv_indev_create();
    lv_indev_set_type(touch, LV_INDEV_TYPE_POINTER);
    lv_indev_set_mode(touch, LV_INDEV_MODE_EVENT);
    lv_indev_state_t state = LV_INDEV_STATE_PRESSED;
    lv_indev_set_user_data(touch, &state);
    lv_indev_set_read_cb(touch, [](lv_indev_t* device, lv_indev_data_t* data) {
        data->state = *static_cast<lv_indev_state_t*>(lv_indev_get_user_data(device));
        data->point = {233, 143};
    });
    lv_indev_read(touch);
    check("same label, new target", results("new"), false);
    state = LV_INDEV_STATE_RELEASED;
    lv_indev_read(touch);
    check("release on replacement", poll, false);
    lv_indev_delete(touch);
    check("fresh tap", tap, true);
    auto confirm = check("confirm", {{"gesture", "touch 233 203 233 203"}}, true);
    if (confirm.at("pair").at("id") != "new")
        ok = false;
    lv_display_delete(display);
    lv_deinit();
    return ok ? 0 : 1;
}
