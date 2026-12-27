#pragma once
#include <algorithm>
#include <array>
#include <cmath>

namespace puck::ui {
constexpr int diameter = 466, radius = diameter / 2;
constexpr int hub = 137, meterEdge = 212;
constexpr double radiansPerDegree = 3.141592653589793 / 180.0;

// Centers use signed pixel offsets from the middle of the display.
struct Circle {
    int x, y, radius;
    bool contains(int px, int py) const {
        const int dx = x - px, dy = y - py;
        return dx * dx + dy * dy <= radius * radius;
    }
};

struct Rectangle {
    int x, y, width, height;
    bool contains(int px, int py) const {
        return std::abs(px - x) < width / 2 && std::abs(py - y) < height / 2;
    }
};

inline constexpr Rectangle topBar{0, -178, 184, 54}, bottomBar{0, 178, 184, 54};

struct Point {
    int x, y;
};

// Angles start at 12 o'clock and increase clockwise. Both intervals exclude their end.
struct Sector {
    int inner, outer, start, end;
    constexpr int sweep() const { return (end - start + 360) % 360; }
    constexpr bool covers(double angle) const {
        return start <= end ? start <= angle && angle < end : start <= angle || angle < end;
    }
    constexpr bool overlaps(const Sector& other) const {
        return inner < other.outer && outer > other.inner && (covers(other.start) || other.covers(start));
    }
    constexpr int arcStart() const { return (270 + start + 1) % 360; }
    constexpr int arcEnd() const { return (270 + end - 1) % 360; }
    Point midpoint(int distance) const {
        const double mid = (start + sweep() / 2.0) * radiansPerDegree;
        return {static_cast<int>(std::lround(distance * std::sin(mid))),
                static_cast<int>(std::lround(-distance * std::cos(mid)))};
    }
    // Keep the outer meter visible. The touch target can extend all the way to the rim.
    constexpr int edge() const { return std::min(outer, meterEdge); }
    constexpr int thickness() const { return edge() - inner - 3; }
    Point label() const { return midpoint(edge() - thickness() / 2 + 2); }
    constexpr int tileEdge() const { return std::min(outer, radius - 6); }
    Point tileLabel() const { return midpoint((inner + tileEdge()) / 2 - 5); }
};

struct RingRegions {
    int center = hub;
    std::array<Sector, 4> sectors{{
        {hub, radius, 315, 45},
        {hub, radius, 45, 135},
        {hub, radius, 135, 225},
        {hub, radius, 225, 315},
    }};
};

inline constexpr std::array<const char*, 4> tileSlots{"top_left", "top_right", "bottom_left", "bottom_right"};
inline constexpr int menuHub = 76;
inline constexpr RingRegions tileRegions{menuHub,
                                         {{{menuHub, radius, 270, 0},
                                           {menuHub, radius, 0, 90},
                                           {menuHub, radius, 180, 270},
                                           {menuHub, radius, 90, 180}}}};
} // namespace puck::ui
