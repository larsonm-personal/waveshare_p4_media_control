#pragma once
#include "ui/theme.h"
#include "ui/radial.h"
#include "ui/content.h"
#include <lvgl.h>
#include <string>
#include <vector>

namespace puck {
// The desktop tools outside the dial use the original palette.
constexpr Ink white = defaultTheme.text, mint = defaultTheme.accent;
constexpr Ink soft = defaultTheme.secondary, coral = defaultTheme.warning;

std::string fitLine(const std::string& text, int width, const lv_font_t& font, int spacing = 0);

// Allowed picture origins and vertical pixels per clockwise detent.
struct PanRange {
    int minLeft, maxLeft, minTop, maxTop, step;
};

// Optional alternative to a live LVGL layer. Coordinates and text are already fitted.
struct Drawing {
    virtual void box(int x, int y, int w, int h, int radius, Ink fill, std::optional<Ink> edge) = 0;
    virtual void arc(int x, int y, int radius, int width, int start, int end, Ink color) = 0;
    virtual void text(int x, int y, int width, const std::string&, int height, Ink, lv_text_align_t,
                      int spacing) = 0;
    virtual void handset(int x, int y, int width, int height, const std::string& role,
                         const std::vector<ui::Point>& outline, Ink color, PanRange pan) = 0;
    // A vector client can move these rows and the thumb during a drag.
    virtual void thumb(int x, int y, int w, int h, int travel, Ink fill) = 0;
    virtual void list(int x, int y, int w, int h, int position, int limit) = 0;

protected:
    ~Drawing() = default;
};

struct Paint {
    lv_layer_t* layer{};
    int x = 0, y = 0;
    const Theme& theme = defaultTheme;
    Drawing* drawing = nullptr;

    const lv_font_t& labelFont() const;
    const lv_font_t& sceneFont() const;
    const lv_font_t& readoutFont() const;
    int corner(int limit) const { return theme.buttonRadius < limit ? theme.buttonRadius : limit; }

    void box(int left, int top, int w, int h, int r, Ink color, std::optional<Ink> edge = {}) const {
        if (drawing)
            return drawing->box(x + left, y + top, w, h, r, color, edge);
        lv_area_t area{x + left, y + top, x + left + w - 1, y + top + h - 1};
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.bg_color = lv_color_hex(color);
        d.bg_opa = LV_OPA_COVER;
        d.radius = r;
        if (edge) {
            d.border_width = 1;
            d.border_color = lv_color_hex(*edge);
        }
        lv_draw_rect(layer, &d, &area);
    }

    void circle(int cx, int cy, int r, Ink color, std::optional<Ink> edge = {}) const {
        box(cx - r, cy - r, r * 2, r * 2, r, color, edge);
    }

    void arc(int cx, int cy, int r, int thickness, int start, int end, Ink color) const {
        if (drawing)
            return drawing->arc(x + cx, y + cy, r, thickness, start, end, color);
        lv_draw_arc_dsc_t d;
        lv_draw_arc_dsc_init(&d);
        d.center = {x + cx, y + cy};
        d.radius = static_cast<uint16_t>(r);
        d.width = thickness;
        d.start_angle = start;
        d.end_angle = end;
        d.color = lv_color_hex(color);
        lv_draw_arc(layer, &d);
    }

    void text(const ui::Readout& slot, const std::string& value, const lv_font_t& font, Ink color,
              lv_text_align_t align = LV_TEXT_ALIGN_CENTER, int spacing = 0) const {
        if (slot.width)
            text(slot.x, slot.y, slot.width, value, font, color, align, spacing);
    }

    void text(int cx, int cy, int width, const std::string& content, const lv_font_t& font, Ink color,
              lv_text_align_t align = LV_TEXT_ALIGN_CENTER, int spacing = 0) const {
        const auto s = fitLine(content, width, font, spacing);
        if (s.empty())
            return;
        if (drawing)
            return drawing->text(x + cx, y + cy, width, s, font.line_height, color, align, spacing);
        fitted(cx, cy, width, s.c_str(), font, color, align, spacing, true);
    }
    // Owned labels stay valid through draw completion. Temporary labels
    // request a separate LVGL-owned copy when the draw task is made.
    void fitted(int cx, int cy, int width, const char* line, const lv_font_t& font, Ink color,
                lv_text_align_t align, int spacing, bool copy) const {
        lv_draw_label_dsc_t d;
        lv_draw_label_dsc_init(&d);
        d.font = &font;
        d.text = line;
        d.text_local = copy;
        d.color = lv_color_hex(color);
        d.letter_space = spacing;
        d.align = align;
        const int left = x + cx - width / 2, top = y + cy - font.line_height / 2;
        lv_area_t area{left, top, left + width - 1, top + font.line_height - 1};
        lv_draw_label(layer, &d, &area);
    }
};
} // namespace puck
