#include "picture.h"
#include <algorithm>
#include <puck_pages.inc>

namespace puck::ui::picture {
namespace {
template <class T> bool equalBytes(const std::vector<T>& a, const std::vector<T>& b) {
    static_assert(std::has_unique_object_representations_v<T>);
    return a.size() == b.size() && (a.empty() || !std::memcmp(a.data(), b.data(), a.size() * sizeof(T)));
}
template <class T> PkBytes read(const std::vector<T>& data) {
    return abi::bytes(data.data(), data.size() * sizeof(T));
}
template <class T> PkBuffer room(std::vector<T>& data, size_t size) {
    data.resize(size);
    return {size ? reinterpret_cast<uint8_t*>(data.data()) : nullptr, size * sizeof(T)};
}
void require(bool ok) {
    if (!ok)
        throw std::length_error("Invalid or oversized drawing plan");
}
} // namespace

bool Storage::same(const Storage& other) const {
    return equalBytes(ops, other.ops) && equalBytes(text, other.text) && equalBytes(points, other.points) &&
           equalBytes(info, other.info);
}
size_t Storage::used() const {
    return sizeof(PkDisplay) + ops.size() * sizeof(PkOp) + text.size() + points.size() * sizeof(PkPoint) +
           info.size() * sizeof(PkInfo);
}
size_t Storage::reserved() const {
    return ops.capacity() * sizeof(PkOp) + text.capacity() + points.capacity() * sizeof(PkPoint) +
           info.capacity() * sizeof(PkInfo);
}
PkProjection Storage::request(uint64_t serial, uint32_t surface) const {
    return {serial,
            {read(ops), read(text), read(points), read(info)},
            surface,
            info.empty() ? 0 : info.front().revision};
}

void Storage::project(abi::Session& session, const PkProjection& source) {
    // Grow only for a validated read-only retry. Room for common pages is
    // reused. No resize to an attacker-supplied length before validation.
    PkCounts count{96, 512, 64, 1};
    if (ops.capacity() > count.ops)
        count.ops = uint32_t(std::min<size_t>(ops.capacity(), PK_MAX_OPS));
    if (text.capacity() > count.text)
        count.text = uint32_t(std::min<size_t>(text.capacity(), PK_MAX_TEXT));
    for (int attempt = 0; attempt < 2; ++attempt) {
        PkDisplay output{room(ops, count.ops),
                         room(text, count.text),
                         room(points, count.points),
                         room(info, count.info),
                         {}};
        const auto rc = session.frame(source, output);
        const auto needed = output.required;
        require(needed.ops <= PK_MAX_OPS && needed.text <= PK_MAX_TEXT && needed.points <= PK_MAX_POINTS &&
                needed.info <= PK_MAX_INFO);
        if (rc == PK_STATUS_CAPACITY && !attempt) {
            count = needed;
            continue;
        }
        require(rc == PK_STATUS_OK && needed.ops <= count.ops && needed.text <= count.text &&
                needed.points <= count.points && needed.info <= count.info);
        ops.resize(needed.ops);
        text.resize(needed.text);
        points.resize(needed.points);
        info.resize(needed.info);
        return;
    }
    throw std::runtime_error("Drawing projection failed");
}

namespace {
uint32_t which(const Face& face, const OverlayFacts& overlay) {
    if (face.screen != Screen::awake)
        return PK_PAGE_BLANK;
    if (face.overlay)
        return overlay.title.empty() && !overlay.slot ? PK_PAGE_PICKER : PK_PAGE_HANDSET;
    if (face.view == View::network && face.network)
        return PK_PAGE_NETWORK;
    if (face.choiceList())
        return PK_PAGE_CHOICES;
    if (!face.readOnly() && (face.view == View::browser || face.view == View::switches))
        return PK_PAGE_BROWSER;
    if (face.view == View::settings && (!face.readOnly() || face.observerSettings))
        return PK_PAGE_SETTINGS;
    if (face.readOnly())
        return face.view == View::playback ? PK_PAGE_PLAYBACK : PK_PAGE_OBSERVER;
    switch (face.view) {
    case View::favorites:
        return PK_PAGE_FAVORITES;
    case View::scenes:
        return PK_PAGE_SCENES;
    case View::step:
        return PK_PAGE_STEP;
    case View::remote:
        return PK_PAGE_REMOTE;
    case View::keypad:
        return PK_PAGE_KEYPAD;
    default:
        return face.volumeOnly ? PK_PAGE_RECEIVER : PK_PAGE_HOME;
    }
}
} // namespace

void plan(abi::Session& session, const Face& face, Storage* slot, TouchSurface* surface) {
    const auto* panel = face.screen == Screen::awake ? face.overlay : nullptr;
    const auto overlay = panel ? panel->facts() : OverlayFacts{};
    PkPage page{};
    page.kind = which(face, overlay);
    PageFields fields;
    fields.read(page, face, &overlay);
    page.controls_only = !slot;
    TouchSurface::Map map{};
    page.targets = abi::writable(map.items);
    PkPlanned count{};
    if (slot) {
        slot->points.clear();
        slot->info.clear();
        page.ops = room(slot->ops, std::clamp<size_t>(slot->ops.capacity(), 96, PK_MAX_OPS));
        page.text = room(slot->text, std::clamp<size_t>(slot->text.capacity(), 512, PK_MAX_TEXT));
    }
    auto rc = session.exchange(PK_EVENT_PLAN, 0, page, count);
    if (slot && rc == PK_STATUS_CAPACITY && count.ops <= PK_MAX_OPS && count.text <= PK_MAX_TEXT) {
        page.ops = room(slot->ops, count.ops);
        page.text = room(slot->text, count.text);
        rc = session.exchange(PK_EVENT_PLAN, 0, page, count);
    }
    require(rc == PK_STATUS_OK && count.targets <= map.items.size());
    map.count = count.targets;
    map.height = count.height;
    map.flags = count.flags;
    if (slot) {
        require(count.ops <= slot->ops.size() && count.text <= slot->text.size());
        slot->ops.resize(count.ops);
        slot->text.resize(count.text);
        if (overlay.slot) {
            require(panel && overlay.serial && panel->drawing() &&
                    (!overlay.outline || overlay.outline->size() <= PK_MAX_POINTS));
            if (overlay.outline)
                for (const auto& point : *overlay.outline)
                    slot->points.push_back({point.x, point.y});
            const auto& v = overlay.view;
            slot->info.push_back({overlay.serial, 0, uint32_t(slot->points.size()), v.min_x, v.max_x, v.min_y,
                                  v.max_y, v.step});
        }
    }
    if (surface)
        surface->publish(face, map);
}

} // namespace puck::ui::picture

namespace puck::ui {
struct PageProbe::State {
    abi::Session session;
    TouchSurface surface{session};
};
PageProbe::PageProbe(const Face& f) : state(std::make_unique<State>()) {
    picture::plan(state->session, f, nullptr, &state->surface);
}
PageProbe::~PageProbe() = default;
Key PageProbe::at(int x, int y) const {
    return Key(state->surface.event(PK_EDGE_PROBE, x, y).key);
}
} // namespace puck::ui
