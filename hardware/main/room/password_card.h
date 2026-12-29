#pragma once
#include "private_store.h"
#include "wake.h"
#include <ui/content.h>
#include <lvgl.h>
#include <optional>

namespace live_room {
// This LVGL target sits above the shared face. Webmin gestures go to the
// face only. Never put a credential in a drawing command or event.
class PasswordCard {
public:
    void attach(lv_display_t* display) {
        auto* layer = lv_display_get_layer_top(display);
        tap = lv_obj_create(layer);
        lv_obj_remove_style_all(tap);
        lv_obj_remove_flag(tap, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_add_flag(tap, LV_OBJ_FLAG_HIDDEN);
        lv_obj_add_event_cb(
            tap,
            [](lv_event_t* e) {
                static_cast<PasswordCard*>(lv_event_get_user_data(e))->pressed = true;
                wake::fromDisplay();
            },
            LV_EVENT_CLICKED, this);
    }

    uint64_t wakeAt() const { return label ? deadline : 0; }
    bool due(uint64_t now) const { return pressed || (label && now >= deadline); }
    void update(std::optional<puck::ui::Readout> slot, const PrivateStore& store, uint64_t now) {
        if (!slot || !slot->width) {
            hide();
            lv_obj_add_flag(tap, LV_OBJ_FLAG_HIDDEN);
            return;
        }
        lv_obj_remove_flag(tap, LV_OBJ_FLAG_HIDDEN);
        if (label && (pressed || now >= deadline))
            hide();
        if (pressed) {
            pressed = false;
            const auto code = store.devicePassword();
            if (code.empty())
                return;
            deadline = now + 30000;
            lv_obj_set_size(tap, 428, 200);
            lv_obj_center(tap);
            lv_obj_set_style_bg_color(tap, lv_color_hex(0x10232c), 0);
            lv_obj_set_style_bg_opa(tap, LV_OPA_COVER, 0);
            lv_obj_set_style_radius(tap, 26, 0);
            label = lv_label_create(tap);
            lv_obj_set_style_text_font(label, &lv_font_montserrat_20, 0);
            lv_obj_set_style_text_color(label, lv_color_hex(0x83f4d7), 0);
            lv_obj_set_style_text_align(label, LV_TEXT_ALIGN_CENTER, 0);
            lv_label_set_text_fmt(label, "Webmin password\n\n%s\n\nTap to hide", code.c_str());
            lv_obj_center(label);
        }
        if (!label) {
            lv_obj_set_size(tap, slot->width, 44);
            lv_obj_align(tap, LV_ALIGN_CENTER, slot->x, slot->y);
        }
    }

private:
    lv_obj_t* tap{};
    lv_obj_t* label{};
    uint64_t deadline{};
    bool pressed{};
    void hide() {
        pressed = false;
        if (!label)
            return;
        lv_obj_delete(label);
        label = nullptr;
        lv_obj_set_style_bg_opa(tap, LV_OPA_TRANSP, 0);
    }
};
} // namespace live_room
