#include "face.h"
#include "ui/presenter.h"
#include "ui/touch_surface.h"
#include "puck_build_info.h"
#include <utility>
#include <cstdlib>

namespace puck {
const char* ui::buildLabel() {
    return buildSummary;
}
FaceView::FaceView(lv_obj_t* parent, int x, int y, OnPress callback)
    : widget(lv_obj_create(parent)), onPress(std::move(callback)) {
    lv_obj_remove_style_all(widget);
    lv_obj_set_pos(widget, x, y);
    lv_obj_set_size(widget, ui::diameter, ui::diameter);
    lv_obj_remove_flag(widget, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_add_event_cb(widget, handle, LV_EVENT_PRESSED, this);
    lv_obj_add_event_cb(widget, handle, LV_EVENT_PRESSING, this);
    lv_obj_add_event_cb(widget, handle, LV_EVENT_RELEASED, this);
    lv_obj_add_event_cb(widget, handle, LV_EVENT_PRESS_LOST, this);
    lv_obj_add_event_cb(widget, handle, LV_EVENT_DRAW_MAIN, this);
}

// The firmware supplies its own session and callbacks. A demo or headless
// surface allocates this owner only on the first show().
struct FaceView::Standalone {
    abi::Session session;
    ui::TouchSurface surface{session};
    ui::Presenter presenter{session};
};

FaceView::~FaceView() = default;

void FaceView::show(const Face& face) {
    sync(face);
    redraw();
}

void FaceView::sync(const Face& face) {
    overlay = face.overlay;
    if (recorded)
        return;
    if (!standalone)
        standalone = std::make_unique<Standalone>();
    auto& engine = *standalone;
    engine.presenter.record(face, &engine.surface);
    engine.surface.smoothScroll(bool(scrollSettings));
}

void FaceView::invalidate(lv_area_t local) {
    lv_area_t area;
    lv_obj_get_coords(widget, &area);
    lv_area_move(&local, area.x1, area.y1);
    lv_obj_invalidate_area(widget, &local);
}

void FaceView::redraw() {
    if (overlay)
        overlay->invalidate(widget);
    else
        lv_obj_invalidate(widget);
}

void FaceView::cancelTouch() {
    if (sample)
        sample(LV_EVENT_PRESS_LOST, 0, 0);
    else
        pointer(LV_EVENT_PRESS_LOST, 0, 0);
    contact = false;
}

void FaceView::deliver(const PkMotion& motion) {
    if (motion.key)
        onPress(Key(motion.key));
    if (motion.pixels && scrollSettings)
        scrollSettings(motion.pixels);
    for (int i = 0; i < std::abs(motion.rows); ++i)
        onPress(motion.rows > 0 ? Key::scrollUp : Key::scrollDown);
}

void FaceView::pointer(lv_event_code_t code, int x, int y) {
    if (overlay) {
        overlay->pointer(code, x, y);
        redraw();
    } else if (standalone) {
        auto& surface = standalone->surface;
        surface.record(code, x, y);
        const auto edge = surface.take();
        deliver(surface.event(edge.kind, edge.x, edge.y));
    }
}

bool FaceView::gesture(int x, int y, int endX, int endY) {
    if (contact || !standalone || !ui::insideDial(x, y))
        return false;
    if (overlay) {
        pointer(LV_EVENT_PRESSED, x, y);
        pointer(LV_EVENT_RELEASED, endX, endY);
        return true;
    }
    if (x < -8192 || x > 8192 || y < -8192 || y > 8192 || endX < -8192 || endX > 8192 || endY < -8192 ||
        endY > 8192)
        return false;
    const auto motion = standalone->surface.event(PK_EDGE_BROWSER, x, y, endX, endY);
    deliver(motion);
    return motion.accepted != 0;
}

void FaceView::handle(lv_event_t* event) {
    auto& view = *static_cast<FaceView*>(lv_event_get_user_data(event));
    lv_area_t area;
    lv_obj_get_coords(view.widget, &area);
    switch (lv_event_get_code(event)) {
    case LV_EVENT_PRESSED:
    case LV_EVENT_PRESSING:
    case LV_EVENT_RELEASED: {
        // The release callback is still part of this physical touch.
        lv_point_t point;
        lv_indev_get_point(lv_event_get_indev(event), &point);
        // LVGL repeats PRESSING even while the finger is stationary.
        // A threshold, direction change, release or lost edge must pass.
        if (lv_event_get_code(event) == LV_EVENT_PRESSING && view.contact && point.x == view.lastContact.x &&
            point.y == view.lastContact.y)
            break;
        view.lastContact = point;
        view.changed = true;
        view.contact = true;
        if (view.sample)
            view.sample(lv_event_get_code(event), point.x - area.x1, point.y - area.y1);
        else
            view.pointer(lv_event_get_code(event), point.x - area.x1, point.y - area.y1);
        view.contact = lv_event_get_code(event) != LV_EVENT_RELEASED;
        if (view.notify)
            view.notify(lv_event_get_code(event));
        break;
    }
    case LV_EVENT_PRESS_LOST:
        view.changed = true;
        view.cancelTouch();
        if (view.notify)
            view.notify(LV_EVENT_PRESS_LOST);
        break;
    case LV_EVENT_DRAW_MAIN: {
        if (view.recorded) {
            view.recorded(lv_event_get_layer(event), area.x1, area.y1);
            break;
        }
        if (view.standalone)
            view.standalone->presenter.draw(lv_event_get_layer(event), area.x1, area.y1);
        break;
    }
    default:
        break;
    }
}
} // namespace puck
