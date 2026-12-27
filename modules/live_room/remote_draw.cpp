#include "remote_panel.h"
#include <algorithm>
#include <cmath>
#include <cstdio>

namespace live_room {
using namespace puck;
using namespace puck::ui;

namespace {
const char* symbol(const std::string& icon) {
    if (icon == "volume")
        return LV_SYMBOL_VOLUME_MAX;
    if (icon == "image")
        return LV_SYMBOL_IMAGE;
    if (icon == "video")
        return LV_SYMBOL_VIDEO;
    return LV_SYMBOL_PLAY;
}
} // namespace

void RemotePanel::drawPicker(const Paint& p) const {
    for (size_t i = 0; i < picker.tiles.size(); ++i) {
        if (picker.tiles[i] == Key::none)
            continue;
        const auto role = handsetSlot(picker.tiles[i]);
        const auto& target = legend.roles[role];
        const auto& region = picker.ring.sectors[i];
        const auto [x, y] = region.tileLabel();
        const int edge = region.tileEdge();
        const auto assigned = available[role];
        const Ink fill = assigned ? p.theme.button.value_or(0x18232d) : 0x10171d;
        const Ink color = assigned ? p.theme.accent : 0x53636e;
        p.arc(0, 0, edge, edge - region.inner - 4, region.arcStart(), region.arcEnd(), fill);
        p.arc(0, 0, edge, 4, region.arcStart(), region.arcEnd(), color);
        p.text(x, y - 20, 90, assigned ? symbol(target.icon) : legend.missing,
               assigned ? lv_font_montserrat_32 : lv_font_montserrat_16, color);
        p.text(x, y + 24, 134, target.label, p.sceneFont(), assigned ? p.theme.text : color);
    }
    p.circle(0, 0, picker.ring.center, p.theme.highlight.value_or(0x143c38), p.theme.accent);
    p.text(0, -14, 70, LV_SYMBOL_LEFT, lv_font_montserrat_22, p.theme.accent);
    p.text(0, 15, 126, legend.back, p.labelFont(), p.theme.text);
}

void RemotePanel::drawHandset(const Paint& p) const {
    const auto& pos = position();
    const auto range = panRange();
    const int left = p.x - radius + pos.left, top = p.y - radius + pos.top;
    std::vector<Point> outline;
    if (highlight) {
        const auto& points = highlight->polygon;
        const auto ratio = scale();
        outline.resize(points.size());
        std::transform(points.begin(), points.end(), outline.begin(), [&](const auto& point) {
            return Point{left + int(std::lround(point.x * ratio)), top + int(std::lround(point.y * ratio))};
        });
    }
    if (p.drawing) {
        p.drawing->handset(left, top, pos.width(), height(), handsetRoles[selected], outline, p.theme.accent,
                           range);
    } else {
        handset.draw(p.layer, left, top, float(scale()));
        lv_draw_line_dsc_t line;
        lv_draw_line_dsc_init(&line);
        line.color = lv_color_hex(p.theme.accent);
        line.width = 4;
        line.round_start = line.round_end = 1;
        for (size_t i = 0; i < outline.size(); ++i) {
            auto a = outline[i], b = outline[(i + 1) % outline.size()];
            line.p1.x = a.x;
            line.p1.y = a.y;
            line.p2.x = b.x;
            line.p2.y = b.y;
            lv_draw_line(p.layer, &line);
        }
    }
    drawControls(p, legend.roles[selected].label, pos.zoom, range.maxTop - range.minTop,
                 range.maxTop - pos.top);
}

void RemotePanel::drawControls(const Paint& p, const std::string& title, double zoomLevel, int distance,
                               int offset) const {
    if (distance > 0) {
        const auto& t = viewer.track;
        const int window = viewer.windowHeight();
        const int length = t.height - 2;
        const int h = std::clamp(length * window / (distance + window), 14, length);
        const int travel = length - h;
        const int x = t.x - t.width / 2;
        const int y = t.y - t.height / 2;
        const int thumbY = y + 1 + offset * travel / distance;
        p.box(x, y, t.width, t.height, t.width / 2, 0x071119);
        if (p.drawing)
            p.drawing->thumb(p.x + x + 1, p.y + thumbY, t.width - 2, h, travel, p.theme.accent);
        else
            p.box(x + 1, thumbY, t.width - 2, h, (t.width - 2) / 2, p.theme.accent);
    }

    // The solid header keeps moving keys out of the controls' tap area.
    p.box(-radius, -radius, diameter, viewer.headerHeight, 0, p.theme.background.value_or(0x0b1117));
    char zoomLabel[16];
    std::snprintf(zoomLabel, sizeof zoomLabel, "%.2gx", zoomLevel);
    auto control = [&](const Rectangle& r, Key key) {
        p.box(r.x - r.width / 2, r.y - r.height / 2, r.width, r.height, p.corner(20),
              p.theme.button.value_or(0x152530), p.theme.accent);
        const std::string caption = key == Key::pageBack ? LV_SYMBOL_LEFT " " + viewer.back : zoomLabel;
        p.text(r.x, r.y, r.width - 8, caption, p.labelFont(), p.theme.accent);
    };
    control(viewer.left, controls.left);
    control(viewer.right, controls.right);
    p.text(viewer.title, title, lv_font_montserrat_16, p.theme.text);
}

// A draft illustrates the movable controls without loading a profile or claiming a delivery.
void RemotePanel::previewControls() {
    previewViewer = true;
    notice = "Feedback";
}

void RemotePanel::draw(const Paint& p) const {
    if (previewViewer)
        drawControls(p, "Remote", 1, viewer.windowHeight(), 0);
    else if (viewing())
        drawHandset(p);
    else
        drawPicker(p);
    if (!notice.empty()) {
        const auto& toast = viewer.feedback;
        p.box(toast.x - toast.width / 2, toast.y - toast.height / 2, toast.width, toast.height, p.corner(18),
              p.theme.background.value_or(0x0b1117), p.theme.accent);
        p.text(toast.x, toast.y, toast.width - 16, notice, p.labelFont(), p.theme.text);
    }
}
} // namespace live_room
