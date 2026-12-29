#pragma once
#include <face.h>
#include <puck_transport.hpp>
#include <array>
#include <optional>

namespace puck::ui {
// The display owner publishes the bindings and runs the session. LVGL
// can only append samples under the same lock.
class TouchSurface {
public:
    explicit TouchSurface(puck::abi::Session& s) : session(s) {}
    struct Map {
        std::array<PkHotspot, 16> items{};
        uint32_t flags{};
        int height{};
        size_t count{};
    };
    void publish(const puck::Face& face, const Map& controls);
    void invalidate();
    void smoothScroll(bool enabled) { smooth = enabled; }
    bool sources(const PkEpoch& next);
    void record(lv_event_code_t code, int x, int y);
    struct Sample {
        uint32_t kind{};
        int x{}, y{};
        uint32_t binding{};
    };
    bool waiting() const { return count != 0; }
    Sample take();
    bool current(const Sample& point) const { return point.binding == binding; }
    PkMotion event(uint32_t kind, int x = 0, int y = 0, int endX = 0, int endY = 0, int steps = 0);

private:
    puck::abi::Session& session;
    std::array<Sample, 16> queue{};
    size_t first{}, count{};
    Map map;
    bool smooth = true;
    PkEpoch pins{};
    uint32_t page = 1, binding = 1;
    puck::View view{};
    puck::Screen screen{};
    puck::Scene active{};
    std::optional<std::string> scene;
    puck::Restore restore{};
    puck::MenuSource menu{};
    std::string title;
    uint32_t revision{};
    const puck::ui::Overlay* overlay{};
    int position{};
    std::array<std::optional<puck::MenuRow>, 5> rows{};
};
} // namespace puck::ui
