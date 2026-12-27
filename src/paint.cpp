#include "paint.h"

namespace puck {
const lv_font_t& Paint::labelFont() const {
    switch (theme.labelSize) {
    case 16:
        return lv_font_montserrat_16;
    case 20:
        return lv_font_montserrat_20;
    default:
        return lv_font_montserrat_18;
    }
}

const lv_font_t& Paint::sceneFont() const {
    switch (theme.sceneSize) {
    case 18:
        return lv_font_montserrat_18;
    case 20:
        return lv_font_montserrat_20;
    case 24:
        return lv_font_montserrat_24;
    default:
        return lv_font_montserrat_22;
    }
}

const lv_font_t& Paint::readoutFont() const {
    return theme.readoutSize == 36 ? lv_font_montserrat_36 : lv_font_montserrat_48;
}

// Metadata arrives as UTF-8 from the JSON adapters. Preserve supported glyphs
// (including the LVGL icons), replacing each missing glyph once.
std::string fitLine(const std::string& text, int width, const lv_font_t& font, int spacing) {
    std::string line;
    for (size_t i = 0; i < text.size();) {
        const auto start = i;
        const unsigned char first = text[i++];
        if (first < 128) {
            line += first < 32 || first == 127 ? ' ' : static_cast<char>(first);
            continue;
        }
        uint32_t code = first & (first < 0xe0 ? 0x1f : first < 0xf0 ? 0x0f : 0x07);
        while (i < text.size() && (text[i] & 0xc0) == 0x80)
            code = (code << 6) | (text[i++] & 0x3f);
        lv_font_glyph_dsc_t glyph;
        if (lv_font_get_glyph_dsc(&font, &glyph, code, 0) && !glyph.is_placeholder)
            line.append(text, start, i - start);
        else
            line += '?';
    }
    auto fits = [&](const std::string& value) {
        lv_point_t size;
        lv_text_get_size(&size, value.c_str(), &font, spacing, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        return size.x <= width;
    };
    if (fits(line))
        return line;
    // Find the longest prefix that fits together with the dots.
    size_t low = 0, high = line.size();
    while (low < high) {
        const auto middle = (low + high + 1) / 2;
        size_t end = middle;
        while (end < line.size() && (line[end] & 0xc0) == 0x80)
            ++end;
        if (fits(line.substr(0, end) + "..."))
            low = end;
        else
            high = middle - 1;
    }
    if (!low && !fits("..."))
        return "";
    return line.substr(0, low) + "...";
}
} // namespace puck
