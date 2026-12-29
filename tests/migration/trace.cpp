// Optional host trace. Use the same exchange and LVGL paths as the quick
// suite. No timing threshold is a correctness condition.
#include <dial.h>
#include <ui/pages.h>
#include <algorithm>
#include <numeric>
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <new>
#include <stdexcept>
#include <vector>

namespace {
struct Allocations {
    size_t calls{}, bytes{};
};
thread_local Allocations* counter{};
} // namespace

// This executable only. Count ordinary C++ heap requests, excluding LVGL,
// aligned allocation, C library malloc and test records after the final band.
void* operator new(size_t n) {
    if (counter) {
        ++counter->calls;
        counter->bytes += n;
    }
    if (auto* data = std::malloc(n ? n : 1))
        return data;
    throw std::bad_alloc();
}
void* operator new[](size_t n) {
    return ::operator new(n);
}
void operator delete(void* data) noexcept {
    std::free(data);
}
void operator delete[](void* data) noexcept {
    std::free(data);
}
void operator delete(void* data, size_t) noexcept {
    std::free(data);
}
void operator delete[](void* data, size_t) noexcept {
    std::free(data);
}

namespace {
using Json = nlohmann::json;
using Clock = std::chrono::steady_clock;
using Stamp = Clock::time_point;
constexpr int side = puck::ui::diameter;
double elapsed(Stamp start, Stamp end) {
    return end == Stamp{} ? 0. : std::chrono::duration<double, std::micro>(end - start).count();
}
void require(bool ok, const char* message) {
    if (!ok)
        throw std::runtime_error(message);
}

struct Screen {
    std::vector<uint16_t> band = std::vector<uint16_t>(side * 32),
                          pixels = std::vector<uint16_t>(side * side);
    lv_display_t* display = lv_display_create(side, side);
    struct Event {
        Stamp first{}, last{};
        unsigned bands{}, submitted{}, invalidated{};
    } event;
    bool tracing{};
    Screen() {
        lv_display_set_user_data(display, this);
        lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB565);
        lv_display_set_buffers(display, band.data(), nullptr, uint32_t(band.size() * 2),
                               LV_DISPLAY_RENDER_MODE_PARTIAL);
        lv_display_add_event_cb(
            display,
            [](lv_event_t* e) {
                if (const auto* box = static_cast<const lv_area_t*>(lv_event_get_param(e))) {
                    auto& s = *static_cast<Screen*>(lv_event_get_user_data(e));
                    s.event.invalidated += lv_area_get_size(box);
                }
            },
            LV_EVENT_INVALIDATE_AREA, this);
        lv_display_set_flush_cb(display, [](lv_display_t* d, const lv_area_t* box, uint8_t* source) {
            auto& s = *static_cast<Screen*>(lv_display_get_user_data(d));
            auto& point = s.event;
            if (!point.bands && s.tracing)
                point.first = Clock::now();
            point.bands++;
            point.submitted += lv_area_get_size(box);
            const int width = lv_area_get_width(box);
            const auto stride = lv_draw_buf_width_to_stride(width, LV_COLOR_FORMAT_RGB565);
            for (int row = box->y1; row <= box->y2; ++row, source += stride)
                std::memcpy(s.pixels.data() + row * side + box->x1, source, width * 2);
            if (s.tracing)
                point.last = Clock::now();
            lv_display_flush_ready(d);
        });
    }
    ~Screen() { lv_display_delete(display); }
};

template <class Range> uint64_t checksum(const Range& pixels) {
    return std::accumulate(pixels.begin(), pixels.end(), 14695981039346656037ULL,
                           [](uint64_t hash, auto pixel) { return (hash ^ pixel) * 1099511628211ULL; });
}

Json readings(double level) {
    return {{"denon", {{"on", true}, {"input", "BD"}, {"db", level}, {"muted", false}}}};
}

live_room::Handset sample(std::string_view role) {
    live_room::Handset handset;
    auto& p = handset.profile;
    p.id = role == "tv" ? "lg-ai-mr26ga-us" : role == "shield" ? "shield-2019" : "denon-rc1262";
    p.revision = 1;
    p.device = role == "tv"       ? image_remote::Device::Tv
               : role == "shield" ? image_remote::Device::Shield
                                  : image_remote::Device::Receiver;
    p.image = {"test.svg", 100, 180, {}};
    p.buttons.push_back(
        {"up", "Up", {{35, 80}, {65, 80}, {65, 110}, {35, 110}}, image_remote::Action::Key, "up"});
    handset.open = [] {
        return [](lv_layer_t* layer, int x, int y, float scale) {
            puck::Paint paint{layer, 0, 0};
            paint.box(x, y, int(100 * scale), int(180 * scale), 5, 0x293744);
        };
    };
    return handset;
}

struct Replay {
    Screen surface;
    live_room::Dial dial{lv_screen_active(), sample};
    Json wheel = sim::factorySettings(), rows = Json::array();
    uint64_t tick{};
    int writes{};
    bool local{};
    explicit Replay(bool trace, bool panelOnly) : local(panelOnly) {
        surface.tracing = trace;
        wheel["volume_ceiling_db"] = -30;
        wheel["pages"]["home"]["full_remote"] = {{"action", "handset.open"}, {"role", "tv"}};
        const Json setup = {{"wheel", wheel}, {"readings", readings(-40.)}};
        if (local)
            dial.update(setup);
        else
            dial.exchange(setup);
        lv_refr_now(surface.display);
    }
    Json apply(const std::string& name, Json input, bool preview = false) {
        tick += 100;
        input["now"] = tick;
        const auto previous = surface.pixels;
        surface.event = {};
        Allocations allocations;
        const auto start = Clock::now();
        struct StopCount {
            ~StopCount() { counter = nullptr; }
        } stop;
        counter = surface.tracing ? &allocations : nullptr;
        auto result = preview ? std::make_unique<live_room::Dial::PageDraft>(dial)->evaluate(wheel, input)
                      : local ? dial.update(input)
                              : dial.exchange(input);
        const auto ready = Clock::now();
        lv_refr_now(surface.display);
        const auto end = Clock::now();
        counter = nullptr;
        unsigned changed = 0;
        for (size_t i = 0; i < previous.size(); ++i)
            changed += previous[i] != surface.pixels[i];
        auto& frame = surface.event;
        require(!changed || frame.bands, "Pixel change without a flush");
        require(!result.is_null(), "Rejected fixture");
        if (local)
            require(!dial.displayProfile().viewers && !result.contains("commands"), "Unrequested view");
        if (preview) {
            // Compare the same fixture across dates and checkouts. Verify the
            // real stamp before normalizing only that string after timing.
            size_t stamps = 0;
            for (auto& command : result.at("Network").at(0)) {
                if (command.at(0) == "text" && command.at(4) == puck::ui::buildLabel()) {
                    command.at(4) = "Build 2026-12-27  |  Git unavailable";
                    ++stamps;
                }
            }
            require(stamps == 1, "Missing or repeated Network build stamp");
        }
        std::string key;
        if (result.contains("action")) {
            key = result.at("action").at("key").get<std::string>();
            ++writes;
        }
        rows.push_back({{"case", name},
                        {"tick", tick},
                        {"page", result.value("page", "preview")},
                        {"effect", key},
                        {"reply", checksum(result.dump())},
                        {"pixels", checksum(surface.pixels)},
                        {"changed", changed},
                        {"bands", frame.bands},
                        {"submitted", frame.submitted},
                        {"invalidated", frame.invalidated},
                        {"new_calls", allocations.calls},
                        {"new_bytes", allocations.bytes},
                        {"owner_us", elapsed(start, ready)},
                        {"first_us", elapsed(start, frame.first)},
                        {"last_us", elapsed(start, frame.last)},
                        {"total_us", elapsed(start, end)}});
        return result;
    }
    Json run() {
        const auto home = readings(-40.);
        const auto low = readings(-40.5);
        apply("unchanged", {{"readings", home}});
        require(!surface.event.bands, "Unchanged Home repainted");
        apply("level", {{"readings", low}});
        apply("home", {{"readings", home}});
        auto request = apply("three detents", {{"gesture", "turn -3"}});
        require(request.at("action").at("db") == -41.5, "Burst split");
        const auto approved = readings(-41.5);
        tick += 300;
        apply("late response", {{"level_result", "sent"}, {"readings", approved}});
        apply("lost", {{"gesture", "turn 1"}});
        apply("uncertain", {{"level_result", "uncertain"}, {"readings", approved}});
        apply("no retry", {{"readings", approved}});
        require(writes == 2, "Write replay");
        apply("settings", {{"page", "settings"}});
        apply("scroll", {{"gesture", "touch 233 270 233 190"}});
        apply("reverse", {{"gesture", "touch 233 190 233 270"}});
        apply("return", {{"page", "home"}});
        const Json tap = {{"gesture", "touch 307 75 307 75"}};
        require(apply("first open", tap).at("page") == "handset", "Missing first handset");
        const Json press = {
            {"gesture", "touch 233 233 233 233"}, {"panel_role", "tv"}, {"api_keys", {{"tv", {"up"}}}}};
        require(apply("first key", press).at("action").at("key") == "up", "Wrong handset press");
        apply("feedback", {{"handset_result", "API sent"}});
        apply("back", {{"gesture", "touch 137 77 137 77"}});
        require(apply("repeat open", tap).at("page") == "handset", "Missing repeated handset");
        apply("return home", {{"page", "home"}});
        apply("editor", {{"draft", wheel.at("pages").dump()}, {"preview", true}}, true);
        require(writes == 3 && !surface.event.bands, "Preview mutated live state");
        if (local) {
            // Request one copy after the idle and active workload. A slow
            // reader may keep it without preventing the next revision.
            dial.prepareViewer();
            const auto first = dial.commands();
            const auto original = first.dump();
            const auto serial = dial.picture();
            dial.prepareViewer();
            require(dial.displayProfile().viewers == 1 && original == dial.commands().dump(),
                    "Redundant projection");
            dial.update({{"now", tick + 1}, {"page", "settings"}});
            require(dial.picture() != serial, "Unchanged serial");
            dial.prepareViewer();
            require(first != dial.commands() && first.dump() == original &&
                        dial.displayProfile().viewers == 2,
                    "Unpinned view");
        }
        return std::move(rows);
    }
};

Json signature(Json rows) {
    for (auto& row : rows)
        for (auto field : {"owner_us", "first_us", "last_us", "total_us", "new_calls", "new_bytes"})
            row.erase(field);
    return rows;
}
} // namespace

int main(int argc, char** argv) try {
    const bool panelOnly = argc == 2 && std::string_view(argv[1]) == "--local";
    require(argc == 1 || panelOnly, "Expected --local");
    puck::Power power;
    puck::Settings settings;
    power.update(settings.darkAfter, false, settings);
    require(power.screen == puck::Screen::dark && !power.accept(settings.darkAfter + 20, puck::Key::wake) &&
                power.screen == puck::Screen::awake,
            "Wake contact also selected an action");
    lv_init();
    Json output = {{"local", panelOnly},
                   {"screen", side},
                   {"lines", 32},
                   {"samples", Json::array()},
                   {"plain_us", Json::array()}};
    Json expected;
    for (int i = -1; i < 11; ++i) {
        for (int pass = 0; pass < 2; ++pass) {
            const bool trace = (i + pass) % 2 != 0;
            Replay replay(trace, panelOnly);
            auto rows = replay.run();
            if (expected.is_null())
                expected = signature(rows);
            require(expected == signature(rows), "Replay changed pixels, commands or invalidations");
            if (i < 0)
                continue;
            if (trace)
                output["samples"].push_back(std::move(rows));
            else {
                const double total =
                    std::accumulate(rows.begin(), rows.end(), 0., [](double sum, const Json& row) {
                        return sum + row.at("total_us").get<double>();
                    });
                output["plain_us"].push_back(total);
            }
        }
    }
    lv_deinit();
    std::cout << output.dump() << '\n';
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
