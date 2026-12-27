#include "update_view.h"
#include <paint.h>
#include <algorithm>
#include <cstdio>
#include <cstring>

namespace update_view {
puck::AdminTheme style;
namespace {
const puck::Paint fonts{nullptr, 0, 0, style.dial};
lv_obj_t* panel;
lv_event_cb_t pressed;
const setup_layout::Layout* active;
} // namespace

const lv_font_t* labelFont() {
    return &fonts.labelFont();
}
const lv_font_t* titleFont() {
    return &fonts.sceneFont();
}
const lv_font_t* readoutFont() {
    return &fonts.readoutFont();
}

void mount(lv_obj_t* parent, lv_event_cb_t onPress, const puck::Theme& theme,
           const setup_layout::Layout& pages) {
    active = &pages;
    style = puck::AdminTheme{theme};
    panel = parent;
    lv_obj_set_style_bg_color(panel, lv_color_hex(style.background), 0);
    pressed = onPress;
}

lv_obj_t* label(lv_obj_t* parent, const char* value, int x, int y, const lv_font_t* font, unsigned color) {
    auto* obj = lv_label_create(parent);
    lv_label_set_text(obj, value);
    lv_obj_set_style_text_font(obj, font, 0);
    lv_obj_set_style_text_color(obj, lv_color_hex(color), 0);
    lv_obj_align(obj, LV_ALIGN_CENTER, x, y);
    return obj;
}
lv_obj_t* line(const char* value, int y, const lv_font_t* font, unsigned color, int x) {
    return label(panel, value, x, y - 233, font, color);
}
void button(const Button& item) {
    auto* b = lv_button_create(panel);
    lv_obj_remove_style_all(b);
    lv_obj_set_size(b, item.width, item.height);
    lv_obj_align(b, LV_ALIGN_CENTER, item.x, item.y);
    lv_obj_set_style_radius(b, fonts.corner(25), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    const bool primary = item.action == Approve;
    lv_obj_set_style_bg_color(b, lv_color_hex(primary ? style.dial.accent : style.button), 0);
    if (!primary)
        lv_obj_set_style_bg_color(b, lv_color_hex(style.highlight), LV_STATE_PRESSED);
    label(b, item.label, 0, 0, labelFont(), primary ? style.onAccent : style.dial.text);
    lv_obj_add_event_cb(b, pressed, LV_EVENT_CLICKED, reinterpret_cast<void*>(uintptr_t(item.action)));
}

const setup_layout::Page& controls(layout page) {
    return (*active)[static_cast<size_t>(page)];
}

void buttons(layout page) {
    for (const auto& item : controls(page))
        button(item);
}

namespace {
void summary(const char* note, int y, int height, const lv_font_t* font) {
    auto* summary = line(*note ? note : "No change summary", y, font);
    lv_obj_set_size(summary, 394, height);
    lv_obj_set_style_text_align(summary, LV_TEXT_ALIGN_CENTER, 0);
    lv_label_set_long_mode(summary, LV_LABEL_LONG_MODE_DOTS);
}

void details(const firmware::Review& offer) {
    const auto& file = offer.file.image;
    const auto& r = file.record;
    char buf[100];
    line("Build details", 45, titleFont());
    std::snprintf(buf, sizeof(buf), "%s   /   %s", r.profile, r.channel);
    line(buf, 79, labelFont(), style.dial.accent);
    std::snprintf(buf, sizeof(buf), "IDF %s", file.sdk);
    line(buf, 104, &lv_font_montserrat_16);
    std::snprintf(buf, sizeof(buf), "Layout %u     Settings %u - %u", r.layout, r.firstSettings,
                  r.lastSettings);
    line(buf, 128, &lv_font_montserrat_16);
    std::snprintf(buf, sizeof(buf), "%u bytes    /    SHA-256", unsigned(offer.file.length));
    line(buf, 165, &lv_font_montserrat_16, style.dial.secondary);
    const auto digest = offer.sha256();
    for (int i = 0; i < 2; ++i)
        line(digest.substr(i * 32, 32).c_str(), 189 + i * 21, &lv_font_montserrat_16);
    summary(r.summary, 268, 62, &lv_font_montserrat_14);
    line("Signature check pending", 311, &lv_font_montserrat_16, style.dial.warning);
    buttons(layout::details);
}
} // namespace

lv_obj_t* certificate(const std::string& endpoint, const std::string& fingerprint) {
    line("Certificate", 48, titleFont());
    line(("https://" + endpoint).c_str(), 80, &lv_font_montserrat_16, style.dial.secondary);
    line("SHA-256", 115, &lv_font_montserrat_18, style.dial.accent);
    // Four matching rows on the dial and virtual PC. Keep columns aligned
    // even though Montserrat digits and letters have different widths.
    for (int i = 0; i < 16; ++i)
        line(fingerprint.substr(i * 4, 4).c_str(), 150 + i / 4 * 32, &lv_font_montserrat_24, style.dial.text,
             (i % 4) * 90 - 135);
    buttons(layout::certificate);
    return line("", 407, &lv_font_montserrat_18, style.dial.accent);
}

void review(const firmware::Review& offer, bool showDetails) {
    if (showDetails)
        return details(offer);
    const auto& current = offer.current;
    const auto& file = offer.file.image;
    const auto& r = file.record;
    char buf[80];
    line(offer.file.kind, 45, &lv_font_montserrat_28);
    std::snprintf(buf, sizeof(buf), "%s   /   %s", offer.product, r.board);
    line(buf, 79, &lv_font_montserrat_16);
    std::snprintf(buf, sizeof(buf), "%s   /   %s", firmware::name(offer.source), r.channel);
    line(buf, 103, &lv_font_montserrat_16, style.dial.secondary);
    line("Current", 137, labelFont(), style.dial.secondary, -95);
    line("Proposed", 137, labelFont(), style.dial.secondary, 95);
    const auto longest = std::max(std::strlen(current.version), std::strlen(file.version));
    const auto* font = longest <= 7    ? &lv_font_montserrat_32
                       : longest <= 10 ? &lv_font_montserrat_22
                                       : &lv_font_montserrat_18;
    line(current.version, 169, font, style.dial.text, -95);
    line(file.version, 169, font, style.dial.accent, 95);
    line(current.build, 199, &lv_font_montserrat_16, style.dial.secondary, -95);
    line(file.build, 199, &lv_font_montserrat_16, style.dial.accent, 95);
    line(r.built, 226, &lv_font_montserrat_16, style.dial.secondary);
    summary(r.summary, 266, 44, &lv_font_montserrat_16);
    line("Signature check pending", 297, &lv_font_montserrat_16, style.dial.warning);
    buttons(layout::review);
}
} // namespace update_view
