#include "geometry.h"
#include <algorithm>
#include <stdexcept>

namespace image_remote {
namespace {

// Coordinates are limited to 8192, so products of differences fit in int.
struct Edge {
    Point a;
    Point b;
    int side(Point p) const { return (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x); }
    bool spans(double y) const { return (a.y > y) != (b.y > y); }
    double crossing(double y) const { return (a.x * (b.y - y) + b.x * (y - a.y)) / (b.y - a.y); }
    bool contains(double x, double y) const {
        return x >= std::min(a.x, b.x) && x <= std::max(a.x, b.x) && y >= std::min(a.y, b.y) &&
               y <= std::max(a.y, b.y) && (b.x - a.x) * (y - a.y) == (b.y - a.y) * (x - a.x);
    }
    bool separates(Edge other) const {
        const int first = side(other.a), last = side(other.b);
        return (first > 0 && last < 0) || (first < 0 && last > 0);
    }
};

Edge edge(const Polygon& p, size_t i) {
    return {p[i], p[(i + 1) % p.size()]};
}

bool inside(const Polygon& p, double x, double y) {
    bool odd = false;
    for (size_t i = 0; i < p.size(); ++i) {
        const auto e = edge(p, i);
        if (e.contains(x, y))
            return false;
        if (e.spans(y) && x < e.crossing(y))
            odd = !odd;
    }
    return odd;
}

bool simple(const Polygon& p) {
    for (size_t i = 0; i < p.size(); ++i) {
        const auto a = edge(p, i);
        if (a.a.x == a.b.x && a.a.y == a.b.y)
            return false;
        for (size_t j = 0; j < p.size(); ++j) {
            if (i == j || (i + 1) % p.size() == j)
                continue;
            const auto b = edge(p, j);
            if (a.contains(b.a.x, b.a.y) || (a.separates(b) && b.separates(a)))
                return false;
        }
    }
    return true;
}

struct Bounds {
    int left, right, top, bottom;
    explicit Bounds(const Polygon& p) : left(p[0].x), right(left), top(p[0].y), bottom(top) {
        for (const auto& v : p) {
            left = std::min(left, v.x);
            right = std::max(right, v.x);
            top = std::min(top, v.y);
            bottom = std::max(bottom, v.y);
        }
    }
};

// Sorted pairs of intersections give the open intervals inside a simple polygon.
std::vector<double> slice(const Polygon& p, double y) {
    std::vector<double> xs;
    for (size_t i = 0; i < p.size(); ++i) {
        const auto e = edge(p, i);
        if (e.spans(y))
            xs.push_back(e.crossing(y));
    }
    std::sort(xs.begin(), xs.end());
    return xs;
}

bool overlap(const Polygon& a, const Polygon& b) {
    const Bounds first(a), second(b);
    if (first.right <= second.left || second.right <= first.left || first.bottom <= second.top ||
        second.bottom <= first.top)
        return false;

    for (size_t i = 0; i < a.size(); ++i)
        for (size_t j = 0; j < b.size(); ++j) {
            const auto one = edge(a, i), two = edge(b, j);
            if (one.separates(two) && two.separates(one))
                return true;
        }

    // Without a proper crossing, edge order can only change at a vertex.
    // Sample between vertex heights. This also catches coincident outlines
    // and containment with every corner on a boundary.
    const auto sharedSlice = [&](Point vertex) {
        const double y = vertex.y + 0.5;
        const auto left = slice(a, y), right = slice(b, y);
        for (size_t i = 1; i < left.size(); i += 2)
            for (size_t j = 1; j < right.size(); j += 2)
                if (left[i - 1] < right[j] && right[j - 1] < left[i])
                    return true;
        return false;
    };
    return std::any_of(a.begin(), a.end(), sharedSlice) || std::any_of(b.begin(), b.end(), sharedSlice);
}
} // namespace

void validatePolygons(const std::vector<Button>& buttons) {
    for (auto current = buttons.begin(); current != buttons.end(); ++current) {
        if (!simple(current->polygon))
            throw std::runtime_error("Invalid polygon for " + current->id);
        const auto other = std::find_if(
            buttons.begin(), current, [&](const Button& b) { return overlap(current->polygon, b.polygon); });
        if (other != current)
            throw std::runtime_error("Overlapping buttons: " + current->id + " and " + other->id);
    }
}

ButtonArea Profile::buttonArea() const {
    ButtonArea area{image.width, image.height, 0, 0, image.width};
    for (const auto& button : buttons) {
        const Bounds box(button.polygon);
        area.left = std::min(area.left, box.left);
        area.right = std::max(area.right, box.right);
        area.top = std::min(area.top, box.top);
        area.bottom = std::max(area.bottom, box.bottom);
        area.smallestSpan = std::min({area.smallestSpan, box.right - box.left, box.bottom - box.top});
    }
    return area;
}

const Button* Profile::hit(double x, double y) const {
    const auto match = std::find_if(buttons.begin(), buttons.end(),
                                    [=](const Button& b) { return inside(b.polygon, x, y); });
    return match == buttons.end() ? nullptr : &*match;
}
} // namespace image_remote
