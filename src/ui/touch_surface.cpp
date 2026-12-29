#include "touch_surface.h"
#include <algorithm>
#include <cstring>
#include <stdexcept>

namespace puck::ui {
namespace {
bool same(const std::optional<MenuRow>& previous, const MenuRow* row) {
    if (!row || !previous)
        return !previous && !row;
    if (row->opens != previous->opens || row->localOnly != previous->localOnly)
        return false;
    if (!row->id.empty() || !previous->id.empty())
        return row->id == previous->id;
    return row->title == previous->title && row->note == previous->note;
}
} // namespace

void TouchSurface::invalidate() {
    ++page;
    ++binding;
    record(LV_EVENT_PRESS_LOST, 0, 0);
}

bool TouchSurface::sources(const PkEpoch& next) {
    if (std::memcmp(&pins, &next, sizeof(pins)) != 0) {
        pins = next;
        ++binding;
        return true;
    }
    return false;
}

void TouchSurface::publish(const Face& f, const Map& m) {
    const bool list = m.flags & PK_TOUCHMODE_LIST;
    const auto& heading = f.choiceList() ? f.choices.title : f.menu.title;
    if (view != f.view || screen != f.screen || overlay != f.overlay || restore != f.restore ||
        (list && (menu != f.menu.source || title != heading || revision != f.listRevision))) {
        ++page;
        ++binding;
        view = f.view;
        screen = f.screen;
        overlay = f.overlay;
        restore = f.restore;
        menu = f.menu.source;
        title = heading;
        revision = f.listRevision;
    }
    if (scene != f.homeScene || active != f.active || (list && position != f.list.position())) {
        ++binding;
        scene = f.homeScene;
        active = f.active;
        position = f.list.position();
    }
    if (list)
        for (size_t i = 0; i < rows.size(); ++i) {
            const auto* next = f.visibleRow(int(i));
            if (!same(rows[i], next)) {
                if (next)
                    rows[i] = *next;
                else
                    rows[i].reset();
                ++binding;
            }
        }
    if (m.flags != map.flags || m.height != map.height || m.count != map.count ||
        std::memcmp(m.items.data(), map.items.data(), m.count * sizeof(PkHotspot)) != 0) {
        ++binding;
        map = m;
    }
}

void TouchSurface::record(lv_event_code_t code, int x, int y) {
    const bool cancel = code == LV_EVENT_PRESS_LOST || count == queue.size() || x < -8192 || x > 8192 ||
                        y < -8192 || y > 8192;
    if (cancel) {
        first = 0;
        count = 1;
        queue[0] = {PK_EDGE_LOST, 0, 0, binding};
        return;
    }
    const auto kind = code == LV_EVENT_PRESSED    ? PK_EDGE_DOWN
                      : code == LV_EVENT_RELEASED ? PK_EDGE_UP
                                                  : PK_EDGE_MOVE;
    queue[(first + count++) % queue.size()] = {kind, x, y, binding};
}

TouchSurface::Sample TouchSurface::take() {
    const auto sample = queue[first];
    first = (first + 1) % queue.size();
    --count;
    if (sample.kind == PK_EDGE_DOWN && sample.binding != binding)
        return {PK_EDGE_LOST};
    return sample;
}

PkMotion TouchSurface::event(uint32_t kind, int x, int y, int endX, int endY, int steps) {
    // A row-only demo consumes the same hit map. It must not mutate that
    // snapshot or the next identical redraw would cancel a held press.
    const auto flags = smooth ? map.flags : (map.flags & ~PK_TOUCHMODE_SMOOTH);
    const PkTouch input{page, binding, abi::bytes(map.items.data(), map.count * sizeof(PkHotspot)),
                        kind, flags,   map.height,
                        x,    y,       endX,
                        endY, steps};
    PkMotion result{};
    if (session.exchange(PK_EVENT_TOUCH, 0, input, result) != PK_STATUS_OK)
        throw std::invalid_argument("Invalid touch input");
    return result;
}
} // namespace puck::ui
