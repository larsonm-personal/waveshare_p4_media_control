#include "buttons.h"
#include "paint.h"
#include <cstring>

namespace sim {
using namespace puck;
namespace {
struct ButtonSpec {
    Tool tool = Tool::none;
    const char* label = "";
    bool enabled = true;
    bool armed = false;
};
using Buttons = std::array<ButtonSpec, 8>;

Buttons buttonsFor(const Dashboard& d) {
    if (d.face.standaloneKeypad) {
        Buttons controls{};
        if (d.tvScreen) {
            controls[4] = {Tool::input, d.tvScreen->otherInput ? "Select Shield" : "Select Blu-ray"};
            controls[5] = {Tool::loss, d.tvScreen->receiverOnline ? "Drop AVR" : "Restore AVR"};
            controls[6] = {Tool::standby, d.tvScreen->awake ? "Shield standby" : "Wake Shield"};
            controls[7] = {Tool::link, d.connected ? "Go offline" : "Reconnect"};
        }
        return controls;
    }
    if (d.face.readOnly()) {
        Buttons observer{};
        if (d.retry && d.extraRows[0].label.empty())
            observer.back() = {Tool::retry, "Retry reads"};
        return observer;
    }
    if (d.face.view == View::step) {
        Buttons controls{};
        controls[0] = {Tool::armStep, "Arm one step", d.canArm};
        controls[1] = {Tool::cancelStep, "Cancel", d.face.controls.volume, d.face.controls.volume};
        return controls;
    }
    if (d.hidDemo) {
        const auto& h = *d.hidDemo;
        if (h.requesting)
            return {{{Tool::pairRequest, "Choose puck"}, {Tool::badCode, "Wrong code"}}};
        if (h.testing)
            return {{{Tool::testPlay, "Play / Pause"},
                     {Tool::testNext, "Next"},
                     {Tool::testPrevious, "Previous"},
                     {Tool::testVolume, "Volume +"}}};
        if (d.face.view == View::browser)
            return {};
        return {{{Tool::bluetooth, "Bluetooth"},
                 {Tool::lan, h.lan ? "Drop LAN" : "Restore LAN", true, !h.lan},
                 {Tool::phone, "Phone scene", h.lan},
                 {Tool::shield, "Shield scene", h.lan},
                 {Tool::clickerTap, "Clicker tap", h.clickerOn && !h.held},
                 {Tool::holdKey, h.held ? "Release" : "Hold key", h.clickerOn, h.held},
                 {Tool::clickerLink, h.clickerOn ? "Drop clicker" : "Link clicker", h.clickerSaved},
                 {Tool::playerLink, h.playerOn ? "Drop player" : "Link player", h.playerSaved}}};
    }
    if (d.dialDemo) {
        const auto& demo = *d.dialDemo;
        return {{{Tool::input, "Input"},
                 {Tool::sound, "Sound mode"},
                 {Tool::compression, "Compression"},
                 {Tool::dynamicVolume, "Dynamic Vol"},
                 {Tool::remote, "Remote -2 dB"},
                 {Tool::loss, demo.dropNext ? "Cancel drop" : "Drop reply", true, demo.dropNext},
                 {Tool::link, d.connected ? "Go offline" : "Reconnect"},
                 {Tool::standby, demo.powered ? "Standby" : "Power on"}}};
    }
    if (d.switchPicker) {
        const auto& picker = *d.switchPicker;
        return {{{Tool::prevSwitch, LV_SYMBOL_LEFT "   Previous", picker.multiple},
                 {Tool::nextSwitch, "Next   " LV_SYMBOL_RIGHT, picker.multiple},
                 {Tool::normal, "Normal", true, picker.mode == "normal"},
                 {Tool::slow, "Slow", true, picker.mode == "slow"},
                 {Tool::lost, "Lost", true, picker.mode == "lost"},
                 {Tool::stale, "Stale", true, picker.mode == "stale"},
                 {Tool::stuck, "Stuck on", true, picker.mode == "stuck"},
                 {Tool::closePicker, "Cancel"}}};
    }
    const bool scrolling = d.face.scrolling();
    return {{scrolling ? ButtonSpec{Tool::scrollUp, LV_SYMBOL_UP "   Up", d.face.list.first > 0}
                       : ButtonSpec{Tool::quieter, LV_SYMBOL_MINUS "   0.5 dB", d.face.controls.volume},
             scrolling ? ButtonSpec{Tool::scrollDown, LV_SYMBOL_DOWN "   Down",
                                    d.face.list.first < d.face.list.last()}
                       : ButtonSpec{Tool::louder, LV_SYMBOL_PLUS "   0.5 dB", d.face.controls.volume},
             {Tool::motion, "Shake"},
             {Tool::power, LV_SYMBOL_POWER "   Wake"},
             {Tool::dark, "Screen off"},
             {Tool::advance, "+4 hours"},
             {d.plugTest.empty() ? Tool::none : Tool::plugTest, "Switch test", true, d.fault},
             {Tool::retry, "Retry scene", d.retry && d.face.screen != Screen::asleep}}};
}

constexpr int buttonX(int i) {
    return 634 + 156 * (i % 2);
}
constexpr int buttonY(int i) {
    return 404 + 54 * (i / 2);
}
constexpr int bw = 144, bh = 42;

void styleButton(lv_obj_t* button) {
    lv_obj_remove_style_all(button);
    lv_obj_set_size(button, bw, bh);
    lv_obj_set_style_radius(button, 9, 0);
    lv_obj_set_style_bg_opa(button, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(button, lv_color_hex(0x222e3a), 0);
    lv_obj_set_style_bg_color(button, lv_color_hex(0x364659), LV_STATE_HOVERED);
    lv_obj_set_style_bg_color(button, lv_color_hex(0x222e3a), LV_STATE_DISABLED);
    lv_obj_set_style_border_width(button, 1, 0);
    lv_obj_set_style_border_color(button, lv_color_hex(0x344452), 0);
    lv_obj_set_style_border_color(button, lv_color_hex(mint), LV_STATE_HOVERED);
    lv_obj_set_style_border_color(button, lv_color_hex(0x344452), LV_STATE_DISABLED);
    lv_obj_set_style_border_color(button, lv_color_hex(mint), LV_STATE_CHECKED);
    lv_obj_set_style_border_color(button, lv_color_hex(coral), LV_STATE_USER_1);
    lv_obj_set_style_text_font(button, &lv_font_montserrat_16, 0);
    lv_obj_set_style_text_color(button, lv_color_hex(white), 0);
    lv_obj_set_style_text_color(button, lv_color_hex(soft), LV_STATE_DISABLED);
    lv_obj_set_style_text_color(button, lv_color_hex(coral), LV_STATE_USER_1);
}

void press(lv_event_t* event) {
    auto& pressed = *static_cast<Tool*>(lv_event_get_user_data(event));
    pressed = *static_cast<Tool*>(lv_obj_get_user_data(lv_event_get_target_obj(event)));
}
} // namespace

PanelButtons::PanelButtons(lv_obj_t* screen, Tool& pressed) {
    for (int i = 0; i < static_cast<int>(slots.size()); ++i) {
        auto& slot = slots[i];
        slot.button = lv_button_create(screen);
        styleButton(slot.button);
        lv_obj_set_pos(slot.button, buttonX(i), buttonY(i));
        lv_obj_set_user_data(slot.button, &slot.action);
        lv_obj_add_event_cb(slot.button, press, LV_EVENT_PRESSED, &pressed);

        slot.label = lv_label_create(slot.button);
        lv_obj_remove_style_all(slot.label);
        lv_obj_set_style_text_align(slot.label, LV_TEXT_ALIGN_CENTER, 0);
        lv_obj_set_size(slot.label, 132, lv_font_montserrat_16.line_height);
        lv_obj_center(slot.label);
    }
}

void PanelButtons::show(const Dashboard& dashboard) {
    const auto tools = buttonsFor(dashboard);
    for (size_t i = 0; i < slots.size(); ++i) {
        const auto& spec = tools[i];
        auto& slot = slots[i];
        slot.action = spec.tool;
        lv_obj_set_flag(slot.button, LV_OBJ_FLAG_HIDDEN, spec.tool == Tool::none);
        if (spec.tool == Tool::none)
            continue;

        lv_obj_set_state(slot.button, LV_STATE_DISABLED, !spec.enabled);
        const bool selected = dashboard.switchPicker ? spec.armed : spec.tool == Tool::retry && spec.enabled;
        lv_obj_set_state(slot.button, LV_STATE_CHECKED, selected);
        lv_obj_set_state(slot.button, LV_STATE_USER_1, !dashboard.switchPicker && spec.armed);
        if (std::strcmp(lv_label_get_text(slot.label), spec.label))
            lv_label_set_text(slot.label, spec.label);
    }
}
} // namespace sim
