#include "face.h"
#include <utility>
#include <cstdlib>

namespace puck {
ui::Page ui::pageFor(const Face& face) {
    if (face.screen == Screen::asleep)
        return {};
    if (face.screen == Screen::dark) {
        TapMap wake;
        wake.layout = TapMap::Layout::whole;
        if (!face.readOnly() || face.observerSettings)
            wake.center = Key::wake;
        return {nullptr, wake};
    }
    if (face.overlay)
        return {[](const Paint& p, const Face& f, const TapMap&) { f.overlay->draw(p); }, {}};
    if (face.view == View::network && face.network)
        return networkPage(face);
    if (face.choiceList())
        return choicesPage(face);
    if (face.readOnly()) {
        if (face.view == View::settings && face.observerSettings)
            return settingsPage(face);
        return face.view == View::playback ? playbackPage() : observerPage(face);
    }
    if (face.view == View::favorites)
        return favoritesPage(face);
    if (face.view == View::scenes)
        return scenesPage(face);
    if (face.view == View::settings)
        return settingsPage(face);
    if (face.view == View::browser || face.view == View::switches)
        return browserPage(face);
    if (face.view == View::step)
        return stepPage(face);
    if (face.view == View::remote)
        return remotePage(face);
    if (face.view == View::keypad)
        return keypadPage(face);
    if (face.volumeOnly)
        return denonPage(face);
    return playerPage(face);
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

namespace {
bool sameItem(const Face& before, const Face& after, Key key) {
    if (key < Key::row1 || key > Key::row5)
        return true;
    const int slot = int(key) - int(Key::row1);
    const auto* a = before.visibleRow(slot);
    const auto* b = after.visibleRow(slot);
    if (!a || !b || a->opens != b->opens || a->localOnly != b->localOnly)
        return false;
    if (!a->id.empty() || !b->id.empty())
        return a->id == b->id;
    return a->title == b->title && a->note == b->note;
}
} // namespace

void FaceView::show(const Face& face) {
    sync(face);
    redraw();
}

void FaceView::sync(const Face& face) {
    // A timed menu can close while the finger is down. Never activate the
    // row that replaced it just because it has the same screen coordinates.
    if (listContact && (current.view != face.view || current.menu.source != face.menu.source ||
                        current.menu.title != face.menu.title ||
                        current.choices.title != face.choices.title || current.restore != face.restore ||
                        current.listRevision != face.listRevision || !sameItem(current, face, pending)))
        listContact = false;
    // An equipment slot can keep its key while its target changes.
    if (homeContact && (current.homeScene != face.homeScene || face.view != View::home || face.overlay ||
                        face.screen != Screen::awake))
        homeContact = false;
    if (!homeContact && (!listContact || current.list.position() != face.list.position()))
        pending = Key::none;
    current = face;
    page = ui::pageFor(current);
    if (page.taps.layout != ui::TapMap::Layout::list)
        listContact = false;
}

void FaceView::redraw() {
    if (current.overlay)
        current.overlay->invalidate(widget);
    else
        lv_obj_invalidate(widget);
}

void FaceView::pointer(lv_event_code_t code, int x, int y) {
    if (current.overlay) {
        current.overlay->pointer(code, x, y);
        redraw();
        return;
    }
    const Key key = page.taps.at(x, y);
    if (code == LV_EVENT_PRESSED) {
        listContact = page.taps.layout == ui::TapMap::Layout::list && ui::insideDial(x, y);
        homeContact = current.homeScene && current.view == View::home && current.screen == Screen::awake &&
                      !listContact;
        if (homeContact) {
            pending = key;
            return;
        }
        if (!listContact) {
            if (key != Key::none)
                onPress(key);
            return;
        }
        dragging = false;
        startX = x;
        dragRemainder = 0;
        anchorY = y;
        pending = key;
        return;
    }
    if (homeContact) {
        if (code == LV_EVENT_RELEASED) {
            homeContact = false;
            if (key == pending && key != Key::none)
                onPress(key);
        }
        return;
    }
    if (!listContact)
        return;
    if (code == LV_EVENT_RELEASED)
        listContact = false;
    const int dy = y - anchorY;
    if (std::abs(x - startX) > 10 || std::abs(dy) > 10)
        pending = Key::none;
    if (scrollSettings && current.smoothList() && current.restore != Restore::confirm) {
        if (std::abs(dy) > 10)
            dragging = true;
        if (dragging) {
            anchorY = y;
            // Keep the fractional part when the page uses shorter or taller rows.
            const int height = page.taps.list.height;
            const int delta = dragRemainder - dy * ListWindow::rowHeight;
            dragRemainder = delta % height;
            if (delta / height)
                scrollSettings(delta / height);
        } else if (code == LV_EVENT_RELEASED && pending != Key::none && key == pending) {
            onPress(key);
        }
        return;
    }
    const int step = page.taps.list.height * 2 / 3;
    // Fast drags can cross several rows between reports. Keep the fractional
    // distance for the next move, including when the finger reverses.
    const int rows = dy / step;
    if (rows) {
        anchorY += rows * step;
        for (int i = 0; i < std::abs(rows); ++i)
            onPress(rows > 0 ? Key::scrollUp : Key::scrollDown);
    } else if (code == LV_EVENT_RELEASED && pending != Key::none && key == pending) {
        onPress(key);
    }
}

bool FaceView::gesture(int x, int y, int endX, int endY) {
    if (contact || !ui::insideDial(x, y))
        return false;
    if (current.overlay) {
        pointer(LV_EVENT_PRESSED, x, y);
        pointer(LV_EVENT_RELEASED, endX, endY);
        return true;
    }
    const bool drag = std::abs(x - endX) > 10 || std::abs(y - endY) > 10;
    if (drag && page.taps.layout != ui::TapMap::Layout::list)
        return false;
    if (!drag) {
        const auto key = page.taps.at(x, y);
        if (key == Key::none || page.taps.at(endX, endY) != key)
            return false;
        switch (key) {
        case Key::confirmDefaults:
        case Key::saveDisplay:
        case Key::connectRemote:
        case Key::useRemote:
        case Key::armStep:
            return false;
        case Key::row1:
        case Key::row2:
        case Key::row3:
        case Key::row4:
        case Key::row5: {
            const auto* row = current.visibleRow(int(key) - int(Key::row1));
            if (!row || row->localOnly)
                return false;
            break;
        }
        default:
            break;
        }
    }
    pointer(LV_EVENT_PRESSED, x, y);
    pointer(LV_EVENT_RELEASED, endX, endY);
    return true;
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
        view.contact = true;
        lv_point_t point;
        lv_indev_get_point(lv_event_get_indev(event), &point);
        view.pointer(lv_event_get_code(event), point.x - area.x1, point.y - area.y1);
        view.contact = lv_event_get_code(event) != LV_EVENT_RELEASED;
        break;
    }
    case LV_EVENT_PRESS_LOST:
        view.cancelTouch();
        break;
    case LV_EVENT_DRAW_MAIN: {
        const Paint p{lv_event_get_layer(event), area.x1 + ui::radius, area.y1 + ui::radius,
                      view.current.settings.theme};
        p.circle(0, 0, ui::radius, 0x000000);
        if (view.page.draw)
            view.page.draw(p, view.current, view.page.taps);
        break;
    }
    default:
        break;
    }
}
} // namespace puck
