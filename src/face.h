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
    ~FaceView();
    FaceView(const FaceView&) = delete;
    FaceView& operator=(const FaceView&) = delete;

    void show(const Face& face);
    // Update tap targets and held contacts without requesting a repaint.
    void sync(const Face& face);
    using Draw = std::function<void(lv_layer_t*, int, int)>;
    void onDraw(Draw callback) { recorded = std::move(callback); }
    bool fullRefresh() const {
        return lv_display_get_render_mode(lv_obj_get_display(widget)) == LV_DISPLAY_RENDER_MODE_FULL;
    }
    void invalidate(lv_area_t local);
    void invalidate() { redraw(); }
    // Hosts with continuous Settings scrolling apply the pixel delta and show the new face.
    void onSettingsScroll(std::function<void(int)> scroll) { scrollSettings = std::move(scroll); }
    // The firmware consumes samples on its room task. Standalone views
    // can still handle their own input synchronously.
    using OnSample = std::function<void(lv_event_code_t, int, int)>;
    void onSample(OnSample callback) { sample = std::move(callback); }
    void onOverlay(ui::Overlay* value) { overlay = value; }
    using OnContact = void (*)(lv_event_code_t);
    void onContact(OnContact callback) { notify = callback; }
    bool touching() const { return contact; }
    bool hasInput() const { return changed; }
    void acknowledgeInput() { changed = false; }
    // Replay a completed gesture only when no physical touch is in progress.
    bool gesture(int x, int y, int endX, int endY);
    // Discard a pending gesture before releasing a canceled LVGL pointer.
    void cancelTouch();

private:
    lv_obj_t* widget;
    OnPress onPress;
    OnContact notify{};
    OnSample sample;
    Draw recorded;
    bool changed = false;
    std::function<void(int)> scrollSettings;
    struct Standalone;
    std::unique_ptr<Standalone> standalone;
    ui::Overlay* overlay{};
    bool contact = false;
    void deliver(const PkMotion& motion);
    lv_point_t lastContact{};
    void redraw();
    void pointer(lv_event_code_t code, int x, int y);

    static void handle(lv_event_t* event);
};
} // namespace puck
