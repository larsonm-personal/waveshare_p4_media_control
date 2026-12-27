#pragma once
#include <lvgl.h>
#include <setup_layout.h>
#include <review.h>
#include <display/admin_theme.h>

// Shared LVGL widgets for the updater. The caller owns the session and
// handles button actions. There are no file, network or flash operations here.
namespace update_view {
using setup_layout::Action;
using enum setup_layout::Action;
using setup_layout::Button;
using layout = setup_layout::Id;
extern puck::AdminTheme style;
const lv_font_t* labelFont();
const lv_font_t* titleFont();
const lv_font_t* readoutFont();

void mount(lv_obj_t* parent, lv_event_cb_t onPress, const puck::Theme& theme,
           const setup_layout::Layout& pages);
lv_obj_t* line(const char* value, int y, const lv_font_t* font = labelFont(),
               unsigned color = style.dial.text, int x = 0);
const setup_layout::Page& controls(layout page);
void button(const Button& item);
void buttons(layout page);
// Returns the countdown label, updated by the same timer as the sign-in page.
lv_obj_t* certificate(const std::string& endpoint, const std::string& fingerprint);
void review(const firmware::Review& offer, bool showDetails);
} // namespace update_view
