#pragma once
#include <lvgl.h>
#include <string>

namespace puck {
using Ink = unsigned;
constexpr Ink white = 0xf0f5f9, mint = 0x77f2ce, soft = 0x9baeba, coral = 0xff937c;

std::string fitLine(const std::string& text, int width, const lv_font_t& font, int spacing = 0);

struct Paint {
    lv_layer_t* layer;
    int x = 0, y = 0;

    void box(int left, int top, int w, int h, int r, Ink color, Ink edge = 0) const {
        lv_area_t area{x+left, y+top, x+left+w-1, y+top+h-1};
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.bg_color = lv_color_hex(color);
        d.bg_opa = LV_OPA_COVER;
        d.radius = r;
        if (edge) {
            d.border_width = 1;
            d.border_color = lv_color_hex(edge);
        }
        lv_draw_rect(layer, &d, &area);
    }

    void circle(int cx, int cy, int r, Ink color, Ink edge = 0) const {
        box(cx-r, cy-r, r*2, r*2, r, color, edge);
    }

    void arc(int cx, int cy, int r, int thickness, int start, int end, Ink color) const {
        lv_draw_arc_dsc_t d;
        lv_draw_arc_dsc_init(&d);
        d.center = {x+cx,y+cy};
        d.radius = static_cast<uint16_t>(r);
        d.width = thickness;
        d.start_angle = start;
        d.end_angle = end;
        d.color = lv_color_hex(color);
        lv_draw_arc(layer, &d);
    }

    void text(int cx, int cy, int width, const std::string& text, const lv_font_t& font, Ink color,
              lv_text_align_t align = LV_TEXT_ALIGN_CENTER, int spacing = 0) const {
        const auto s = fitLine(text, width, font, spacing);
        if (s.empty()) return;
        lv_draw_label_dsc_t d;
        lv_draw_label_dsc_init(&d);
        d.font = &font;
        d.text = s.c_str();
        d.text_local = 1;
        d.color = lv_color_hex(color);
        d.letter_space = spacing;
        d.align = align;
        const int left = x+cx-width/2, top = y+cy-font.line_height/2;
        lv_area_t area{left, top, left+width-1, top+font.line_height-1};
        lv_draw_label(layer, &d, &area);
    }
};
} // namespace puck
