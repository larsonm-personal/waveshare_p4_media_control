#pragma once
#include "ui/pages.h"
#include <functional>
#include <utility>

namespace puck {
// The LVGL parent owns the widget. Keep this binding alive until the parent is deleted.
class FaceView {
public:
    using OnPress = std::function<void(Key)>;
    FaceView(lv_obj_t* parent, int x, int y, OnPress callback);
    FaceView(const FaceView&) = delete;
    FaceView& operator=(const FaceView&) = delete;

    void show(const Face& face);
    // Update tap targets and held contacts without requesting a repaint.
    void sync(const Face& face);
    // Hosts with continuous Settings scrolling apply the pixel delta and show the new face.
    void onSettingsScroll(std::function<void(int)> scroll) { scrollSettings = std::move(scroll); }
    bool touching() const { return contact; }
    bool hasInput() const { return changed; }
    void acknowledgeInput() { changed = false; }
    // Replay a completed gesture only when no physical touch is in progress.
    bool gesture(int x, int y, int endX, int endY);
    // Discard a pending gesture before releasing a canceled LVGL pointer.
    void cancelTouch() {
        if (current.overlay)
            pointer(LV_EVENT_PRESS_LOST, 0, 0);
        contact = listContact = false;
        pending = Key::none;
    }

private:
    lv_obj_t* widget;
    OnPress onPress;
    bool changed = false;
    std::function<void(int)> scrollSettings;
    Face current;
    ui::Page page;
    bool contact = false, listContact = false, dragging = false;
    Key pending = Key::none;
    int startX = 0, anchorY = 0, dragRemainder = 0;
    void redraw();
    void pointer(lv_event_code_t code, int x, int y);

    static void handle(lv_event_t* event);
};
} // namespace puck
