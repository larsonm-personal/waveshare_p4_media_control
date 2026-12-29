// Independent pixel oracle and the actual owner-side event bridge.
#include <ui/touch_surface.h>
#include <tests/tap_reference.h>
#include <iostream>
#include <stdexcept>
#include <string>
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error("gesture line " + std::to_string(__LINE__) + ": " #test);               \
    } while (false)

namespace {
using namespace puck;
using namespace puck::ui;
bool restricted(const Face& f, Key k) {
    if (k >= Key::row1 && k <= Key::row5) {
        const auto* row = f.visibleRow(int(k) - int(Key::row1));
        return !row || row->localOnly;
    }
    return k == Key::saveDisplay || k == Key::confirmDefaults || k == Key::connectRemote ||
           k == Key::useRemote || k == Key::armStep;
}

class SampleSurface final : public TouchSurface {
public:
    using TouchSurface::TouchSurface;
    void sync(const Face& f, const TapMap& t);
};
void SampleSurface::sync(const Face& f, const TapMap& t) {
    const bool list = t.layout == TapMap::Layout::list;
    Map m{};
    m.height = t.list.height;
    if (list)
        m.flags = PK_TOUCHMODE_LIST;
    if (list && f.smoothList() && f.restore != Restore::confirm)
        m.flags |= PK_TOUCHMODE_SMOOTH;
    if (f.view == View::network || f.restore == Restore::confirm)
        m.flags |= PK_TOUCHMODE_INERT;
    auto add = [&](uint32_t shape, Key k, int a, int b, int c, int d) {
        const uint32_t flags = restricted(f, k) ? PK_TOUCHFLAG_LOCAL
                               : k == Key::wake ? PK_TOUCHFLAG_IMMEDIATE
                                                : 0u;
        m.items.at(m.count++) = {shape, uint32_t(k), flags, a, b, c, d};
    };
    auto box = [&](Key k, const Rectangle& r) { add(PK_SHAPE_RECTANGLE, k, r.x, r.y, r.width, r.height); };
    if (t.shortcut != Key::none)
        box(t.shortcut, t.shortcutArea);
    if (t.layout == TapMap::Layout::whole)
        add(PK_SHAPE_DISC, t.center, 0, 0, radius, 0);
    else if (t.layout == TapMap::Layout::keypad) {
        const auto& regions = t.keypad.regions;
        for (size_t i = 0; i < t.keypad.keys.size(); ++i) {
            const auto k = t.keypad.keys[i];
            const auto& c = regions.circles[i];
            if (k != Key::none)
                add(PK_SHAPE_BUTTON, t.padEnabled(k) ? k : Key::none, c.x, c.y, c.radius, 0);
        }
        box(t.top, regions.done);
        box(t.bottom, regions.transport);
    } else if (list) {
        const auto& g = t.list;
        box(t.bottom, g.exit);
        for (size_t i = 0; i < t.rows.size(); ++i) {
            const int top = g.top() + int(i) * g.height - t.offset;
            const int start = std::max(top, g.top()), end = std::min(top + g.height, g.bottom());
            if (start < end)
                add(PK_SHAPE_ROW, t.rows[i], -g.width / 2, start, g.width / 2, end);
        }
    } else {
        const bool tiles = t.layout == TapMap::Layout::tiles;
        if (tiles) {
            box(t.top, t.upper);
            box(t.bottom, t.lower);
        }
        add(PK_SHAPE_DISC, t.center, 0, 0, t.ring.center, 0);
        const auto keys = tiles ? t.tiles : ButtonSet{t.top, t.right, t.bottom, t.left};
        for (size_t i = 0; i < keys.size(); ++i) {
            const auto& z = t.ring.sectors[i];
            if (keys[i] != Key::none)
                add(PK_SHAPE_SECTOR, keys[i], z.inner, z.outer, z.start, z.end);
        }
    }
    publish(f, m);
}

size_t compare(SampleSurface& surface) {
    Face f;
    size_t count = 0;
    auto verify = [&](const TapMap& t) {
        surface.sync(f, t);
        for (int y = -1; y <= diameter; ++y)
            for (int x = -1; x <= diameter; ++x) {
                const auto actual = surface.event(PK_EDGE_PROBE, x, y);
                const auto expected = t.at(x, y);
                if (Key(actual.key) != expected)
                    throw std::runtime_error("hit mismatch " + std::to_string(x) + "," + std::to_string(y) +
                                             " after " + std::to_string(count));
                ++count;
            }
    };
    TapMap t;
    t.top = Key::settings;
    t.bottom = Key::home;
    t.left = Key::quieter;
    t.right = Key::louder;
    t.center = Key::mute;
    verify(t);
    t.ring = {65, {{{125, 233, 271, 13}, {105, 232, 13, 111}, {65, 233, 140, 200}, {93, 215, 242, 271}}}};
    t.shortcut = Key::fullRemote;
    t.shortcutArea = {56, -152, 111, 43};
    verify(t);
    t.layout = TapMap::Layout::tiles;
    t.ring = tileRegions;
    t.tiles = {Key::scene1, Key::scene2, Key::scene3, Key::scene4};
    t.top = Key::none;
    verify(t);
    t.layout = TapMap::Layout::keypad;
    t.playerFilter.block(Key::navBack);
    t.navigation = true;
    verify(t);
    t.navigation = false;
    t.playback = true;
    verify(t);
    t = TapMap{};
    t.layout = TapMap::Layout::list;
    f.view = View::settings;
    t.list = {-8, 315, 57};
    t.bottom = Key::home;
    t.rows = {Key::row1, Key::row2, Key::none, Key::row4, Key::row5};
    for (int offset : {0, 1, 31, 56}) {
        t.offset = offset;
        verify(t);
    }
    t.layout = TapMap::Layout::whole;
    t.center = Key::wake;
    verify(t);
    return count;
}

void sequences(SampleSurface& s) {
    Face f;
    TapMap map;
    map.center = Key::play;
    f.homeScene = "first";
    s.sync(f, map);
    auto at = [&](uint32_t edge) { return Key(s.event(edge, 233, 233, 233, 233).key); };
    CHECK(at(PK_EDGE_DOWN) == Key::none);
    f.homeScene = "same label, new id";
    s.sync(f, map);
    CHECK(at(PK_EDGE_UP) == Key::none);
    at(PK_EDGE_DOWN);
    f.notice = "clock only";
    s.sync(f, map);
    CHECK(at(PK_EDGE_UP) == Key::play);
    at(PK_EDGE_DOWN);
    s.sources({1, 0, 2, 3, 4, 5});
    CHECK(at(PK_EDGE_UP) == Key::none);
    at(PK_EDGE_DOWN);
    s.event(PK_EDGE_MOVE, 249, 233);
    CHECK(at(PK_EDGE_UP) == Key::none);
    at(PK_EDGE_DOWN);
    s.event(PK_EDGE_LOST);
    CHECK(at(PK_EDGE_UP) == Key::none);
    at(PK_EDGE_DOWN);
    f.view = View::network;
    s.sync(f, map);
    f.view = View::home;
    s.sync(f, map);
    CHECK(at(PK_EDGE_UP) == Key::none);
    for (auto key :
         {Key::saveDisplay, Key::connectRemote, Key::useRemote, Key::armStep, Key::confirmDefaults}) {
        map.center = key;
        s.sync(f, map);
        CHECK(at(PK_EDGE_BROWSER) == Key::none);
        at(PK_EDGE_DOWN);
        CHECK(at(PK_EDGE_UP) == key);
    }
    f.view = View::pairing;
    f.choices.title = "Choose";
    f.choices.rows.resize(5);
    f.choices.rows[2] = {"Display", "", true, false, "one"};
    map.layout = TapMap::Layout::list;
    map.rows[2] = Key::row3;
    s.sync(f, map);
    at(PK_EDGE_DOWN);
    f.choices.rows[2].id = "another";
    s.sync(f, map);
    CHECK(at(PK_EDGE_UP) == Key::none);
    CHECK(at(PK_EDGE_BROWSER) == Key::row3);
    f.choices.rows[2].localOnly = true;
    s.sync(f, map);
    CHECK(at(PK_EDGE_BROWSER) == Key::none);
    at(PK_EDGE_DOWN);
    f.choices.rows[2].note = "Current";
    s.sync(f, map);
    CHECK(at(PK_EDGE_UP) == Key::row3);
    s.record(LV_EVENT_PRESSED, 233, 233);
    for (int i = 0; i < 18; ++i)
        s.record(LV_EVENT_PRESSING, 233 + i, 233);
    s.record(LV_EVENT_RELEASED, 233, 233);
    while (s.waiting()) {
        auto p = s.take();
        CHECK(!s.event(p.kind, p.x, p.y).key);
    }
    s.record(LV_EVENT_PRESSED, 233, 233);
    s.invalidate();
    CHECK(s.take().kind == PK_EDGE_LOST && !s.waiting());
}
} // namespace

int main() try {
    puck::abi::Session session;
    SampleSurface surface(session);
    std::cout << compare(surface) << " pixels matched\n";
    sequences(surface);
    return 0;
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
