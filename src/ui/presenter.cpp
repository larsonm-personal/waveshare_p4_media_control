#include "presenter.h"
#include "picture.h"
#include <algorithm>
#include <array>
#include <iterator>
#include <utility>

namespace puck::ui {
using namespace picture;

namespace {
constexpr int edge = ui::diameter - 1;
constexpr lv_area_t screen{0, 0, edge, edge};
bool overlaps(const lv_area_t& a, const lv_area_t& b) {
    return a.x1 <= b.x2 && b.x1 <= a.x2 && a.y1 <= b.y2 && b.y1 <= a.y2;
}

lv_area_t bounds(const PkOp& op) {
    lv_area_t area{};
    switch (op.kind) {
    case PK_OP_ARC:
        lv_draw_arc_get_area(op.x, op.y, uint16_t(op.w), op.a, op.b, op.h, false, &area);
        lv_area_increase(&area, 3, 3);
        return area;
    case PK_OP_TEXT: {
        const int h = make::font(op.a >> 16).line_height;
        const int x = op.x - op.w / 2, y = op.y - h / 2;
        area = {x, y, x + op.w - 1, y + h - 1};
        lv_area_increase(&area, 3, 3);
        return area;
    }
    case PK_OP_LIST:
        // The native list clips vertically only. A moving row or a
        // replacement clip may expose any part of the layer underneath.
        return {0, op.y, edge, op.y + op.h - 1};
    case PK_OP_IMAGE:
        return screen;
    default:
        return {op.x, op.y, op.x + op.w - 1, op.y + op.h - 1};
    }
}

int spacingOf(uint32_t b) {
    const int byte = (b >> 8) & 255;
    return byte < 128 ? byte : byte - 256;
}

struct Frame : Storage {
    std::vector<lv_area_t> extents;
    std::string lines;
    size_t capacityBytes() const {
        return reserved() + extents.capacity() * sizeof(lv_area_t) + lines.capacity();
    }
    std::string raw(const PkOp& op) const {
        const auto n = op.a & 65535;
        if (!n)
            return {};
        return {reinterpret_cast<const char*>(text.data() + op.h), n};
    }
    const char* fitted(const PkOp& op) const { return lines.data() + op.h; }
    // Resolve relative locations against the raw numeric label. Walking
    // backwards keeps each earlier byte offset available until last use.
    unsigned resolve(bool panel, const Frame* previous = nullptr) {
        for (auto it = ops.rbegin(); it != ops.rend(); ++it) {
            if (it->kind != PK_OP_TEXT || (it->b >> 16) == 65535)
                continue;
            const auto& base = ops[it->b >> 16];
            const auto& font = make::font(base.a >> 16);
            lv_point_t size{};
            lv_text_get_size(&size, raw(base).c_str(), &font, spacingOf(base.b), 0, LV_COORD_MAX,
                             LV_TEXT_FLAG_NONE);
            it->x += size.x / 2;
        }
        extents.clear();
        if (panel)
            extents.reserve(ops.size());
        lines.clear();
        unsigned fits = 0;
        size_t previousByte = 0;
        for (size_t i = 0; i < ops.size(); ++i) {
            auto& op = ops[i];
            const auto* old = previous && i < previous->ops.size() && previous->ops[i].kind == PK_OP_TEXT
                                  ? &previous->ops[i]
                                  : nullptr;
            if (op.kind == PK_OP_TEXT) {
                const auto offset = int(lines.size());
                const auto n = op.a & 65535;
                if (old && old->w == op.w && old->a == op.a && spacingOf(old->b) == spacingOf(op.b) &&
                    (!n || !std::memcmp(previous->text.data() + previousByte, text.data() + op.h, n))) {
                    lines.append(previous->fitted(*old));
                } else if (n) {
                    lines += fitLine(raw(op), op.w, make::font(op.a >> 16), spacingOf(op.b));
                    ++fits;
                }
                lines.push_back('\0');
                op.h = offset;
            }
            if (old)
                previousByte += old->a & 65535;
            if (panel)
                extents.push_back(bounds(op));
        }
        return fits;
    }
    bool sameAt(const Frame& other, size_t i) const {
        const auto& a = ops[i];
        const auto& b = other.ops[i];
        if (a.kind != b.kind)
            return false;
        if (a.kind == PK_OP_TEXT)
            return a.x == b.x && a.y == b.y && a.w == b.w && a.paint == b.paint &&
                   (a.a >> 16) == (b.a >> 16) && (a.b & 65535) == (b.b & 65535) &&
                   !std::strcmp(fitted(a), other.fitted(b));
        return a.kind != PK_OP_IMAGE && std::memcmp(&a, &b, sizeof(PkOp)) == 0;
    }
};

struct Damage {
    std::array<lv_area_t, 12> boxes{};
    unsigned count = 0;
    void full() {
        boxes[0] = screen;
        count = 1;
    }
    void add(lv_area_t a) {
        if (!overlaps(screen, a))
            return;
        a.x1 = std::max<int>(a.x1, 0);
        a.y1 = std::max<int>(a.y1, 0);
        a.x2 = std::min<int>(a.x2, edge);
        a.y2 = std::min<int>(a.y2, edge);
        for (unsigned i = 0; i < count;) {
            const auto& b = boxes[i];
            if (!overlaps(a, b)) {
                ++i;
                continue;
            }
            a = {std::min(a.x1, b.x1), std::min(a.y1, b.y1), std::max(a.x2, b.x2), std::max(a.y2, b.y2)};
            boxes[i] = boxes[--count];
            i = 0;
        }
        if (count == boxes.size())
            full();
        else
            boxes[count++] = a;
    }
    void between(const Frame& before, const Frame& after) {
        count = 0;
        if (before.ops.empty())
            return full();
        for (size_t i = 0; i < std::max(before.ops.size(), after.ops.size()); ++i) {
            if (i < before.ops.size() && i < after.ops.size() && before.sameAt(after, i))
                continue;
            if (i < before.ops.size())
                add(before.extents[i]);
            if (i < after.ops.size())
                add(after.extents[i]);
        }
    }
};

struct Asset {
    std::function<void(lv_layer_t*, int, int, float)> draw;
    int width{};
    uint32_t revision{};
};

struct Replay {
    Replay(const Frame& picture, const Asset& source, Paint target, lv_area_t clip = {})
        : frame(picture), imageSource(source), paint(target), parent(clip) {}
    const Frame& frame;
    const Asset& imageSource;
    const Paint paint;
    lv_area_t parent{};
    size_t end{}, current{};
    // Restore even at the end of a list or if a native draw throws.
    ~Replay() {
        if (paint.layer)
            paint.layer->_clip_area = parent;
    }
    void box(int x, int y, int w, int h, uint32_t fill, uint32_t edgeColor, uint32_t cornerRadius) const {
        paint.box(x, y, w, h, int(cornerRadius), fill,
                  edgeColor == UINT32_MAX ? std::optional<Ink>{} : std::optional<Ink>{edgeColor});
    }
    void arc(int x, int y, int r, int thickness, uint32_t color, uint32_t start, uint32_t stop) const {
        paint.arc(x, y, r, thickness, int(start), int(stop), color);
    }
    void text(int x, int y, int w, int offset, uint32_t color, uint32_t format, uint32_t location) {
        const auto* line = frame.lines.c_str() + offset;
        if (!*line)
            return;
        static constexpr lv_text_align_t alignments[] = {LV_TEXT_ALIGN_LEFT, LV_TEXT_ALIGN_CENTER,
                                                         LV_TEXT_ALIGN_RIGHT};
        const auto& font = make::font(format >> 16);
        const auto align = alignments[location & 255];
        const int spacing = spacingOf(location);
        if (paint.drawing)
            paint.drawing->text(x, y, w, line, font.line_height, color, align, spacing);
        else
            paint.fitted(x, y, w, line, font, color, align, spacing, false);
    }
    void image(int x, int y, int w, int h, uint32_t color, uint32_t slot, uint32_t info) {
        const auto& data = frame.info[info];
        if (paint.drawing) {
            std::vector<ui::Point> points;
            points.reserve(data.count);
            std::transform(frame.points.begin(), frame.points.end(), std::back_inserter(points),
                           [](const auto& pt) { return ui::Point{pt.x, pt.y}; });
            paint.drawing->handset(x, y, w, h, handsetRoles[slot - 1], points, color,
                                   {data.min_x, data.max_x, data.min_y, data.max_y, data.step});
            return;
        }
        if (data.revision != imageSource.revision || !imageSource.draw)
            return;
        imageSource.draw(paint.layer, x + paint.x, y + paint.y, float(double(w) / imageSource.width));
        if (!data.count)
            return;
        lv_draw_line_dsc_t line;
        lv_draw_line_dsc_init(&line);
        line.color = lv_color_hex(color);
        line.width = 4;
        line.round_start = line.round_end = 1;
        for (size_t i = 0; i < data.count; ++i) {
            const auto a = frame.points[i], b = frame.points[(i + 1) % data.count];
            line.p1.x = a.x + paint.x;
            line.p1.y = a.y + paint.y;
            line.p2.x = b.x + paint.x;
            line.p2.y = b.y + paint.y;
            lv_draw_line(paint.layer, &line);
        }
    }
    void thumb(int x, int y, int w, int h, uint32_t fill, uint32_t travel, uint32_t cornerRadius) {
        if (paint.drawing)
            paint.drawing->thumb(x, y, w, h, int(travel), fill);
        else
            paint.box(x, y, w, h, int(cornerRadius), fill);
    }
    void list(int x, int y, int w, int h, uint32_t children, uint32_t position, uint32_t limit) {
        if (paint.drawing) {
            paint.drawing->list(x, y, w, h, int(position), int(limit));
            return;
        }
        end = current + 1 + children;
        auto& clip = paint.layer->_clip_area;
        clip.y1 = std::max<int>(parent.y1, paint.y + y);
        clip.y2 = std::min<int>(parent.y2, paint.y + y + h - 1);
        if (clip.y1 > clip.y2)
            current = end - 1;
    }
    void run(bool cull, Presenter::Profile* counter) {
        for (current = 0; current < frame.ops.size(); ++current) {
            if (paint.layer && current == end)
                paint.layer->_clip_area = parent;
            if (counter)
                ++counter->visits;
            const auto& op = frame.ops[current];
            if (cull && op.kind != PK_OP_LIST) {
                auto area = frame.extents[current];
                lv_area_move(&area, paint.x, paint.y);
                if (!overlaps(area, paint.layer->_clip_area))
                    continue;
            }
            if (counter)
                ++counter->painted;
            make::dispatch(*this, op);
        }
    }
};
} // namespace

struct Presenter::Impl {
    explicit Impl(abi::Session& owner) : session(owner) {}
    abi::Session& session;
    Storage snapshot, scratch;
    Frame active, staging, web;
    const Frame& viewer() const {
        if (!committed.serial || webSerial != committed.serial)
            throw std::logic_error("Stale viewer");
        return committed.shared ? active : web;
    }
    PkStamp committed{};
    uint64_t webSerial{};
    Asset asset;
    Damage damage;
    Profile stats;
    bool cull = true, profile = false;
};

Presenter::Presenter(abi::Session& owner) : state(std::make_unique<Impl>(owner)) {}
Presenter::~Presenter() = default;
uint64_t Presenter::serial() const {
    return state->committed.serial;
}

void Presenter::controls(const Face& face, TouchSurface& surface) {
    picture::plan(state->session, face, nullptr, &surface);
}

bool Presenter::record(const Face& face, TouchSurface* surface) {
    auto& s = *state;
    picture::plan(s.session, face, &s.scratch, surface);
    if (serial() && s.snapshot.same(s.scratch))
        return false;
    auto request = s.scratch.request(0, 0);
    PkStamp stamp{};
    if (s.session.exchange(PK_EVENT_SNAPSHOT, 0, request, stamp) != PK_STATUS_OK)
        throw std::invalid_argument("Unsupported display plan");
    request.serial = stamp.serial;
    request.surface = PK_SURFACE_PANEL;
    s.staging.project(s.session, request);
    s.stats.fits += s.staging.resolve(true, &s.active);
    s.damage.between(s.active, s.staging);
    // The old callback keeps its SVG reader and strip cache alive through
    // the last draw. Retire it only when the entire new plan is ready.
    if (stamp.revision != s.asset.revision) {
        if (stamp.revision)
            s.asset = {face.overlay->drawing(), face.overlay->imageWidth(), stamp.revision};
        else
            s.asset = {};
    }
    std::swap(s.active, s.staging);
    std::swap(s.snapshot, s.scratch);
    s.committed = stamp;
    ++s.stats.panels;
    return true;
}
void Presenter::invalidate(FaceView& view) const {
    const auto& d = state->damage;
    if (d.count && view.fullRefresh())
        return view.invalidate();
    for (unsigned i = 0; i < d.count; ++i)
        view.invalidate(d.boxes[i]);
}

void Presenter::draw(lv_layer_t* layer, int left, int top) const {
    auto& s = *state;
    Replay painter{s.active, s.asset, {layer, left, top}, layer->_clip_area};
    painter.run(s.cull, s.profile ? &s.stats : nullptr);
}

#ifndef ESP_PLATFORM
void Presenter::drawViewer(lv_layer_t* layer, int left, int top) const {
    const auto& s = *state;
    Replay painter{s.viewer(), s.asset, {layer, left, top}, layer->_clip_area};
    painter.run(false, nullptr);
}
#endif

bool Presenter::reuseViewer() const {
    auto& s = *state;
    if (s.webSerial == serial())
        return true;
    if (!s.committed.shared)
        return false;
    s.webSerial = serial();
    ++s.stats.viewers;
    return true;
}
void Presenter::prepareViewer() const {
    if (reuseViewer())
        return;
    auto& s = *state;
    s.web.project(s.session, s.snapshot.request(serial(), PK_SURFACE_WEB));
    s.web.resolve(false);
    s.webSerial = serial();
    ++s.stats.viewers;
}
void Presenter::replay(Drawing& drawing) const {
    const auto& s = *state;
    Replay painter{s.viewer(), s.asset, {nullptr, 0, 0, defaultTheme, &drawing}};
    painter.run(false, nullptr);
}

Presenter::Profile Presenter::usage() const {
    const auto& s = *state;
    auto result = s.stats;
    result.source = s.snapshot.used();
    result.panel = s.active.used();
    result.web = s.webSerial && s.webSerial == serial() ? s.viewer().used() : 0;
    result.bounds = s.active.extents.size() * sizeof(lv_area_t);
    result.fitted = s.active.lines.size();
    result.reserved = sizeof(Impl) + s.snapshot.reserved() + s.scratch.reserved() + s.active.capacityBytes() +
                      s.staging.capacityBytes() + s.web.capacityBytes();
    return result;
}
void Presenter::instrument(bool cull) {
    state->cull = cull;
    state->profile = true;
}
} // namespace puck::ui
