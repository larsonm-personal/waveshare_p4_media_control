#include "remote_panel.h"
#include <nlohmann/json.hpp>
#include <algorithm>
#include <cmath>
#include <utility>

namespace live_room {
using namespace puck;
using namespace puck::ui;
using Json = nlohmann::json;

RemotePanel::RemotePanel(const Face& draft) : available(draft.handsets) {
    setLayout(draft.pages);
}

void RemotePanel::setLayout(const PageBindings& pages) {
    legend = pages.content().handsets;
    viewer = pages.content().handset;
    controls = pages.handset;
    picker.layout = TapMap::Layout::tiles;
    picker.upper = picker.lower = {}; // The picker has no navigation bars over its sectors.
    picker.ring = pages.handsets.regions;
    picker.tiles = pages.handsets.tiles;
    picker.center = pages.handsets.center;
}

void RemotePanel::configure(const Json& choices, int buttonPixels, const PageBindings& pages) {
    setLayout(pages);
    minButtonPx = buttonPixels;
    positions = {};
    for (size_t i = 0; i < available.size(); ++i)
        available[i] = load && choices.contains(handsetRoles[i]);
}

void RemotePanel::request(Key key) {
    const auto role = handsetSlot(key);
    if (key == Key::pageBack || key == Key::fullRemote || (role < available.size() && available[role]))
        requested = key;
}

void RemotePanel::close(Face& face) {
    face.overlay = nullptr;
    down = viewChanged = false;
    selected = -1;
    requested = Key::none;
    highlight = nullptr;
    tap.reset();
    lastFrame.reset();
    handset = {};
    notice.clear();
}

void RemotePanel::pick(int index) {
    try {
        handset = load(handsetRoles[index]);
        selected = index;
        // Shrink only when even the smallest key exceeds the target at full width.
        keys = profile().buttonArea();
        const int span = keys.smallestSpan;
        const int width = std::min(diameter, (minButtonPx * profile().image.width + span - 1) / span);
        auto& p = position();
        if (p.baseWidth != width) {
            p = {(diameter - width) / 2, 0, width};
            p.top = panRange().maxTop;
        }
        move(p.left, p.top);
        viewChanged = false;
    } catch (const std::exception&) {
        notice = "Layout unavailable";
    }
}

// A stationary handset only needs the previous and new outlines and the toast.
// Keep drawing the whole view on first open, a change of layout, a pan or a zoom.
void RemotePanel::invalidate(lv_obj_t* widget) {
    if (!viewing()) {
        lv_obj_invalidate(widget);
        return;
    }
    const auto& pos = position();
    if (!lastFrame || lastFrame->view.left != pos.left || lastFrame->view.top != pos.top ||
        lastFrame->view.zoom != pos.zoom) {
        lv_obj_invalidate(widget);
        lastFrame = Frame{pos, highlight, notice};
        return;
    }
    if (lastFrame->outline == highlight && lastFrame->feedback == notice)
        return;

    lv_area_t area;
    lv_obj_get_coords(widget, &area);
    if (lastFrame->outline != highlight) {
        const auto ratio = scale();
        for (const auto* button : {lastFrame->outline, highlight}) {
            if (!button)
                continue;
            lv_area_t box{area.x2, area.y2, area.x1, area.y1};
            for (const auto& point : button->polygon) {
                const auto x = area.x1 + pos.left + int(std::lround(point.x * ratio));
                const auto y = area.y1 + pos.top + int(std::lround(point.y * ratio));
                box.x1 = std::min(box.x1, x);
                box.y1 = std::min(box.y1, y);
                box.x2 = std::max(box.x2, x);
                box.y2 = std::max(box.y2, y);
            }
            lv_area_increase(&box, 4, 4); // Include round line ends and antialiasing.
            lv_obj_invalidate_area(widget, &box);
        }
        lastFrame->outline = highlight;
    }
    if (lastFrame->feedback != notice) {
        const auto& toast = viewer.feedback;
        const int x = area.x1 + radius + toast.x - toast.width / 2;
        const int y = area.y1 + radius + toast.y - toast.height / 2;
        const lv_area_t box{x, y, x + toast.width - 1, y + toast.height - 1};
        lv_obj_invalidate_area(widget, &box);
        lastFrame->feedback = notice;
    }
}

int RemotePanel::height() const {
    return std::max(1, int(std::lround(profile().image.height * scale())));
}

PanRange RemotePanel::panRange() const {
    constexpr int gap = 12;
    const int side = radius - viewer.trackEdge() + gap;
    const auto pixel = [ratio = scale()](int value) { return int(std::lround(value * ratio)); };
    const int left = pixel(keys.left), right = pixel(keys.right);
    // Keep the outside keys clear of the bezel and the thumb. Lock the
    // horizontal axis when they all fit, centering the handset where possible.
    int minX = diameter - side - right, maxX = side - left;
    if (minX > maxX)
        minX = maxX = std::clamp((diameter - position().width()) / 2, maxX, minX);

    // Round each end of the visible chord separately. A shorter header
    // must still leave the first row clear of the curved bezel.
    const int reach = std::max(radius - (maxX + left), minX + right - radius);
    const double halfHeight = std::sqrt(radius * radius - reach * reach);
    const int top = std::max(viewer.headerHeight, int(radius - halfHeight));
    const int bottom = int(radius + halfHeight);
    int minY = bottom - gap - pixel(keys.bottom);
    int maxY = top + gap - pixel(keys.top);
    if (minY > maxY)
        minY = maxY = std::clamp(radius - (pixel(keys.top) + pixel(keys.bottom)) / 2, maxY, minY);
    return {minX, maxX, minY, maxY, 48};
}

void RemotePanel::move(int x, int y) {
    auto& p = position();
    const auto range = panRange();
    x = std::clamp(x, range.minLeft, range.maxLeft);
    y = std::clamp(y, range.minTop, range.maxTop);
    viewChanged |= x != p.left || y != p.top;
    p.left = x;
    p.top = y;
    highlight = nullptr;
    notice.clear();
}

void RemotePanel::zoom() {
    auto& p = position();
    const int oldWidth = p.width();
    p.zoom = p.zoom < 1.5 ? 1.5 : p.zoom < 2 ? 2 : 1;
    viewChanged = true;
    // Keep the same point under the dial center. Recenter horizontally at 1x.
    const double factor = double(p.width()) / oldWidth;
    move(p.zoom == 1 ? (diameter - p.width()) / 2 : radius - int(std::lround((radius - p.left) * factor)),
         radius - int(std::lround((radius - p.top) * factor)));
}

// The dialog and the circular panel have different sizes and pan limits.
// Restore the same point on the artwork without publishing a clamped copy back.
void RemotePanel::restore(const Json& view) {
    down = false;
    tap.reset();
    auto& p = position();
    p.zoom = std::clamp(view.at("scale").get<double>(), 1.0, 2.0);
    move(radius - int(std::lround(view.at("x").get<double>() * p.width())),
         radius - int(std::lround(view.at("y").get<double>() * height())));
    viewChanged = false;
}

void RemotePanel::turn(int steps) {
    down = false;
    if (viewing())
        move(position().left, position().top - steps * panRange().step);
}

const image_remote::Button* RemotePanel::hit(int x, int y) const {
    const int edge = viewer.track.x < 0 ? radius - x : x - radius;
    if (!insideDial(x, y) || y < viewer.headerHeight || edge >= viewer.trackEdge())
        return nullptr;
    const auto& box = viewer.feedback;
    if (!notice.empty() && std::abs(x - radius - box.x) <= box.width / 2 &&
        std::abs(y - radius - box.y) <= box.height / 2)
        return nullptr;
    return profile().hit((x - position().left) / scale(), (y - position().top) / scale());
}

void RemotePanel::pointer(lv_event_code_t code, int x, int y) {
    if (code == LV_EVENT_PRESS_LOST) {
        down = false;
        highlight = nullptr;
        return;
    }
    if (code == LV_EVENT_PRESSED) {
        down = insideDial(x, y);
        drag = false;
        startX = x;
        startY = y;
        if (viewing()) {
            origin = position();
            highlight = hit(x, y);
        }
        return;
    }
    if (!down)
        return;
    const int dx = x - startX, dy = y - startY;
    if (std::abs(dx) > 10 || std::abs(dy) > 10)
        drag = true;
    if (code == LV_EVENT_RELEASED)
        down = false;
    if (drag) {
        if (viewing())
            move(origin.left + dx, origin.top + dy);
        return;
    }
    if (down)
        return;
    if (!viewing()) {
        const auto key = picker.at(x, y);
        if (key == Key::none || key != picker.at(startX, startY))
            return;
        request(key);
        return;
    }
    auto both = [&](const Rectangle& button) {
        return button.contains(startX - radius, startY - radius) && button.contains(x - radius, y - radius);
    };
    const auto action = both(viewer.left) ? controls.left : both(viewer.right) ? controls.right : Key::none;
    if (action == Key::pageBack) {
        request(action);
        return;
    }
    if (action == Key::handsetZoom)
        zoom();
    else if (highlight && hit(x, y) == highlight)
        tap = {{(x - position().left) / scale(), (y - position().top) / scale()}};
    else
        highlight = nullptr;
    // Keep the banner in the hit test until both ends of the tap are checked.
    notice.clear();
}

// LVGL can draw between a physical release and the next room tick. Switch the
// overlay and its contents together here, under the same display lock.
void RemotePanel::updateView(Face& face, const Json& data) {
    if (requested != Key::none) {
        const auto target = requested;
        close(face);
        if (target == Key::pageBack)
            return;
        if (target != Key::fullRemote)
            pick(static_cast<int>(handsetSlot(target)));
        face.overlay = this;
    }
    if (viewing() && data.contains("remote_views")) {
        const auto& views = data.at("remote_views");
        const auto* role = handsetRoles[selected];
        if (views.contains(role))
            restore(views.at(role));
    }
}

std::optional<Json> RemotePanel::takePress(const Json& data) {
    if (!tap)
        return {};
    const auto [x, y] = *tap;
    tap.reset();
    const auto* role = handsetRoles[selected];
    if (data.value("panel_role", "") != role || !data.contains("api_keys")) {
        feedback("Room busy");
        return {};
    }
    return Json{{"handset", role}, {"x", x}, {"y", y}, {"api_keys", data.at("api_keys")}};
}

void RemotePanel::feedback(const std::string& message) {
    notice = message;
    if (message.empty() && !down)
        highlight = nullptr;
}

void RemotePanel::describe(Json& result) {
    result["page"] = viewing() ? "handset" : "handsets";
    if (!viewing())
        return;
    result["panel_role"] = handsetRoles[selected];
    if (std::exchange(viewChanged, false)) {
        const auto& p = position();
        result["remote_view"] = {{"scale", p.zoom},
                                 {"x", double(radius - p.left) / p.width()},
                                 {"y", double(radius - p.top) / height()}};
    }
}
} // namespace live_room
