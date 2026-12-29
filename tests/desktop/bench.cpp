// Warm, offline work on the production dial. Wall times here are host times.
#include <dial.h>
#include <chrono>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace {
using Json = nlohmann::json;
using Clock = std::chrono::steady_clock;
using Micros = std::chrono::duration<double, std::micro>;

void require(bool condition, const char* message) {
    if (!condition)
        throw std::runtime_error(message);
}

void level(Json& times) {
    const denon::Reading before{{denon::Power::on, "BD", -40.0, false, "Stereo"}, {}};
    auto after = before;
    after.zone.volumeDb = -40.5;
    const Json turn{{"action", {{"device", "denon"}, {"key", "turn"}, {"steps", -1}}}};
    const Json event = Json::object();
    const Json receipt{{"level_result", "sent"}};
    puck::abi::Session session;
    live_room::VolumeControl control(session);
    constexpr int count = 4000;
    const auto start = Clock::now();
    for (int i = 0; i < count; ++i) {
        Json request = turn, reply = Json::object();
        const auto now = 1000 + i * 100;
        control.handle(event, request, &before, -30, now, {});
        const auto& action = request.at("action");
        require(action.at("key") == "volume" && action.at("db") == -40.5, "Wrong volume request");
        control.handle(receipt, reply, &after, -30, now + 50, {});
        require(reply.empty(), "Readback failed");
    }
    times["level_roundtrip"].push_back(Micros(Clock::now() - start).count() / count);
}

Json reading(double db) {
    const Json zone{{"on", true}, {"input", "BD"}, {"db", db}, {"muted", false}};
    return {{"readings", {{"denon", zone}}}};
}

void displayCases(Json& times, live_room::Dial& dial, lv_display_t* display, int& flushes,
                  const std::vector<uint16_t>& pixels) {
    const auto home = reading(-40);
    const auto lower = reading(-40.5);
    const Json down{{"gesture", "touch 233 270 233 190"}};
    const Json up{{"gesture", "touch 233 190 233 270"}};
    auto first = home;
    first["page"] = "home";
    dial.exchange(first);
    lv_refr_now(display);

    // Keep the two operations separate. A faster unchanged poll must still skip paint.
    auto run = [&](const std::string& name, const Json& a, const Json& b, bool paint) {
        // LVGL writes through the buffer registered with the display.
        const std::vector<uint16_t> before(pixels.begin(), pixels.end());
        dial.exchange(a);
        lv_refr_now(display);
        require((pixels != before) == paint, "Unexpected pixel change");
        dial.exchange(b);
        lv_refr_now(display);
        require(pixels == before, "Alternating input did not return to its starting frame");
        constexpr int count = 100;
        Clock::duration exchange{}, render{};
        flushes = 0;
        for (int i = 0; i < count; ++i) {
            const auto start = Clock::now();
            dial.exchange(i % 2 ? b : a);
            const auto changed = Clock::now();
            lv_refr_now(display);
            const auto done = Clock::now();
            exchange += changed - start;
            render += done - changed;
        }
        require(flushes == (paint ? count : 0), "Unexpected LVGL flush count");
        times[name + "_exchange"].push_back(Micros(exchange).count() / count);
        if (paint)
            times[name + "_render"].push_back(Micros(render).count() / count);
    };
    run("idle", home, home, false);
    run("home", lower, home, true);
    dial.exchange({{"page", "settings"}});
    lv_refr_now(display);
    run("settings", down, up, true);
}
} // namespace

int main() try {
#ifndef NDEBUG
    require(false, "Use a Release build for benchmarks.");
#endif
    lv_init();
    constexpr int side = puck::ui::diameter;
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
    live_room::Dial dial(lv_screen_active());
    dial.exchange({{"wheel", sim::factorySettings()}});
    Json samples;
    for (int batch = 0; batch < 10; ++batch) {
        level(samples);
        displayCases(samples, dial, display, flushes, pixels);
        if (batch == 0)
            samples.clear();
    }
    lv_display_delete(display);
    lv_deinit();
    std::cout << samples.dump() << '\n';
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
