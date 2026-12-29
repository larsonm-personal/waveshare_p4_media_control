#include <lvgl.h>
#include <puck_session.hpp>
#include <puck_paint.inc>
#include <array>
#include <iostream>

namespace {
using namespace puck::abi;
namespace make = puck::abi::paint;
void check(bool ok, int line) {
    if (!ok)
        throw std::runtime_error("Frame contract at " + std::to_string(line));
}
#define CHECK(condition) check(condition, __LINE__)

constexpr unsigned label = (18u << 16) | 2, center = (65535u << 16) | 1;
struct Output {
    PkOp ops[7]{};
    unsigned char text[4]{};
    PkPoint points[3]{};
    PkInfo info{};
    PkDisplay output() { return {writable(ops), writable(text), writable(points), writable(info), {}}; }
};
struct Stream {
    PkOp ops[7]{
        make::box(0, 0, 466, 466, 0, UINT32_MAX, 233),  make::arc(233, 233, 227, 11, 1, 357, 0),
        make::text(200, 140, 110, 0, 2, label, center), make::text(244, 140, 50, 2, 2, label, 2u << 16),
        make::thumb(175, 23, 5, 44, 3, 180, 2),         make::list(80, 130, 306, 240, 0, 0, 0),
        make::image(10, -44, 400, 774, 5, 2, 0)};
    char text[4]{'-', '5', 'd', 'B'};
    PkPoint points[3]{{10, 0}, {44, 42}, {33, 100}};
    PkInfo info{7, 0, 3, -22, 22, -50, 0, 40};
    PkProjection input() const {
        return {0, {borrowed(ops), borrowed(text), borrowed(points), borrowed(info)}, 0, 7};
    }
};

void capacity(Session& session, PkProjection request) {
    Output out{};
    auto test = [&](auto change) {
        auto view = out.output();
        change(view);
        CHECK(session.frame(request, view) == PK_STATUS_CAPACITY);
        CHECK(!out.ops[0].kind && !out.text[0] && !out.points[0].x && !out.info.revision);
        auto n = view.required;
        CHECK(n.ops == 7 && n.text == 4 && n.points == 3 && n.info == 1);
    };
    test([](auto& b) { b.ops.bytes -= sizeof(PkOp); });
    test([](auto& b) { b.text.bytes -= 1; });
    test([](auto& b) { b.points.bytes -= sizeof(PkPoint); });
    test([](auto& b) { b.info = {}; });
    test([](auto& b) { b = {}; });
    auto view = out.output();
    CHECK(session.frame(request, view) == PK_STATUS_OK);
    CHECK(out.ops[0].kind == PK_OP_BOX && out.ops[3].b == 2u << 16 && out.text[3] == 'B' &&
          out.points[0].x == 10 && out.info.revision == 7);
}

void invalid(Session& session, Stream& source, PkProjection req) {
    Output out;
    auto fail = [&](auto change) {
        auto before = source;
        auto copy = req;
        auto view = out.output();
        view.required.ops = 55;
        change(source, copy, view);
        CHECK(session.frame(copy, view) == PK_STATUS_INVALID);
        CHECK(view.required.ops == 55 && !out.ops[0].kind && !out.points[0].x);
        source = before;
    };
    fail([](auto&, auto& r, auto&) { r.data.ops.data++; });
    fail([](auto&, auto& r, auto&) { r.data.ops.bytes++; });
    fail([](auto&, auto& r, auto&) { r.data.ops.data = nullptr; });
    fail([](auto&, auto& r, auto&) { r.data.ops.bytes = SIZE_MAX; });
    fail([](auto&, auto& r, auto&) { r.data.ops.bytes = 0; });
    fail([](auto&, auto& r, auto&) { r.data.ops.data = reinterpret_cast<const uint8_t*>(UINTPTR_MAX - 3); });
    fail([](auto&, auto& r, auto&) { r.data.text.data = r.data.ops.data; });
    fail([](auto&, auto& r, auto&) { r.surface = 99; });
    fail([](auto&, auto& r, auto& b) { b.ops = writable(r); });
    fail([](auto&, auto&, auto& b) { b.points.data = b.ops.data; });
    fail([](auto&, auto&, auto& b) { b.points.data++; });
    fail([](auto&, auto&, auto& b) { b.info.data = nullptr; });
    fail([](auto&, auto&, auto& b) { b.info.data = b.text.data; });
    fail([](auto& s, auto&, auto& b) { b.text = writable(s.text); });
    fail([](auto&, auto&, auto& b) { b.text = writable(b.required); });
    fail([](auto& s, auto&, auto&) { s.text[2] = 0; });
    fail([](auto& s, auto&, auto&) { s.text[0] = static_cast<char>(0xc1); });
    fail([](auto& s, auto&, auto&) { s.info.revision++; });
    fail([](auto& s, auto&, auto&) { s.info.step = 0; });
    fail([](auto& s, auto&, auto&) { s.info.max_x = -34; });
    fail([](auto& s, auto&, auto&) { s.info.min_y = 1; });
    fail([](auto& s, auto&, auto&) { s.info.first = UINT32_MAX; });
    fail([](auto& s, auto&, auto&) { s.info.count = 2; });
    fail([](auto& s, auto&, auto&) { s.info.count = 65; });
    fail([](auto& s, auto&, auto&) { s.points[0].y = INT32_MAX; });
    for (int i = 0; i < 7; ++i) {
        auto op = [&](auto change) { fail([&](auto& s, auto&, auto&) { change(s.ops[i]); }); };
        op([](auto& o) { o.kind = 0; });
        op([](auto& o) { o.kind = 65535; });
        op([](auto& o) { o.kind += 65536; });
        op([](auto& o) { o.x = INT32_MIN; });
        op([](auto& o) { o.y = INT32_MAX; });
        op([](auto& o) { o.w = -1; });
        op([](auto& o) { o.h = -1; });
        op([](auto& o) { o.paint = 0xff000000; });
        switch (i) {
        case 0:
            op([](auto& o) { o.a = 0xff000000; });
            op([](auto& o) { o.b = UINT32_MAX; });
            break;
        case 1:
            op([](auto& o) { o.h = o.w + 1; });
            op([](auto& o) { o.a = 361; });
            op([](auto& o) { o.b = 361; });
            break;
        case 2:
        case 3:
            op([](auto& o) { o.a = 2; });
            op([](auto& o) { o.a += 1; });
            op([](auto& o) { o.h = INT32_MAX; });
            op([](auto& o) { o.b = 0; });
            op([](auto& o) { o.b = center + 3; });
            for (unsigned j = 3; j < 260; ++j)
                op([j](auto& o) { o.b = j << 16; });
            break;
        case 4:
            op([](auto& o) { o.a = UINT32_MAX; });
            break;
        case 5:
            op([](auto& o) { o.paint = 2; });
            op([](auto& o) { o.a = 1; });
            op([](auto& o) { o.b = 11; });
            op([](auto& o) { o.h = 101; });
            break;
        case 6:
            op([](auto& o) { o.a = 0; });
            op([](auto& o) { o.b = 1; });
            break;
        }
    }
    auto view = out.output();
    req.revision++;
    CHECK(session.frame(req, view) == PK_STATUS_MISMATCH);
    req.revision--;
    CHECK(session.frame(req, view) == PK_STATUS_OK);
}

void edges() {
    Session session;
    Stream input;
    PkPoint polygon[64]{};
    for (unsigned i = 0; i < 64; ++i)
        polygon[i] = {int(21 + i), int(100 + i)};
    input.info.count = 64;
    auto req = input.input();
    req.data.points = borrowed(polygon);
    PkStamp stamp{};
    CHECK(session.exchange(PK_EVENT_SNAPSHOT, 0, req, stamp) == PK_STATUS_OK);
    CHECK(stamp.shared && stamp.revision == 7);
    req.serial = stamp.serial;
    req.surface = PK_SURFACE_PANEL;
    PkPoint vertices[64]{};
    Output out;
    auto dest = out.output();
    dest.points = writable(vertices);
    CHECK(session.frame(req, dest) == PK_STATUS_OK && dest.required.points == 64 && vertices[63].x == 84);
    // A scrolled list drops the first row, remaps an earlier label and
    // restores all children in the full web representation.
    PkOp list[] = {make::list(80, 100, 300, 240, 3, 60, 60), make::text(150, 67, 150, 0, 0, label, center),
                   make::text(150, 129, 150, 2, 0, label, center),
                   make::text(175, 129, 50, 4, 0, label, 2u << 16), make::box(21, 200, 24, 40, 5, 17, 3)};
    list[1].kind |= 1u << 16;
    list[2].kind |= 2u << 16;
    list[3].kind |= 2u << 16;
    const char text[] = "00-6dB";
    req = {0, {borrowed(list), bytes(text, 6), {}, {}}, 0, 0};
    CHECK(session.exchange(PK_EVENT_SNAPSHOT, 0, req, stamp) == PK_STATUS_OK);
    CHECK(!stamp.shared && !stamp.revision);
    req.serial = stamp.serial;
    req.surface = PK_SURFACE_PANEL;
    dest = out.output();
    CHECK(session.frame(req, dest) == PK_STATUS_OK && dest.required.ops == 4 && dest.required.text == 4);
    CHECK(out.ops[0].paint == 2 && (out.ops[2].b >> 16) == 1 && out.ops[3].kind == PK_OP_BOX);
    CHECK(!std::memcmp(out.text, "-6dB", 4));
    req.surface = PK_SURFACE_WEB;
    CHECK(session.frame(req, dest) == PK_STATUS_CAPACITY && dest.required.text == 6 &&
          dest.required.ops == 5);
    uint8_t all[6]{};
    dest.text = writable(all);
    CHECK(session.frame(req, dest) == PK_STATUS_OK && (out.ops[3].b >> 16) == 2 && out.ops[0].paint == 3);
    const auto correct = list[3];
    list[3].b = 1u << 16; // Crosses a row.
    req.data.ops = borrowed(list);
    CHECK(session.frame(req, dest) == PK_STATUS_INVALID);
    list[3] = correct;
    CHECK(session.frame(req, dest) == PK_STATUS_OK);
    list[1] = list[0];
    list[1].kind |= 1u << 16;
    CHECK(session.frame(req, dest) == PK_STATUS_INVALID);
}

void lifetime() {
    alignas(8) uint8_t state[PK_STATE_BYTES]{};
    PkDisplay display{};
    PkProjection request{};
    auto render = [&] { return pk_frame(state, &request, &display); };
    CHECK(render() == PK_STATUS_CLOSED);
    CHECK(pk_init(state, sizeof state, PK_MODE_DEVICE) == PK_STATUS_OK);
    CHECK(render() == PK_STATUS_MISMATCH);
    CHECK(pk_frame(nullptr, &request, &display) == PK_STATUS_INVALID);
    CHECK(pk_frame(state, nullptr, &display) == PK_STATUS_INVALID);
    CHECK(pk_frame(state, &request, nullptr) == PK_STATUS_INVALID);
    CHECK(pk_frame(state, &request, reinterpret_cast<PkDisplay*>(state)) == PK_STATUS_INVALID);
    CHECK(pk_frame(state, &request, reinterpret_cast<PkDisplay*>(&request)) == PK_STATUS_INVALID);
    CHECK(pk_drop(state) == PK_STATUS_OK);
    CHECK(render() == PK_STATUS_CLOSED);
}
} // namespace

int main() try {
    lifetime();
    edges();
    Session session;
    Stream source;
    PkStamp stamp{};
    auto commit = [&](const PkProjection& req) { return session.exchange(PK_EVENT_SNAPSHOT, 0, req, stamp); };
    auto req = source.input();
    CHECK(commit(req) == PK_STATUS_OK && stamp.serial != 0);
    req.serial = stamp.serial;
    req.surface = PK_SURFACE_PANEL;
    capacity(session, req);
    req.surface = PK_SURFACE_WEB;
    capacity(session, req);
    invalid(session, source, req);
    const auto previous = stamp.serial;
    auto broken = source.input();
    broken.data.text.bytes--;
    CHECK(commit(broken) == PK_STATUS_INVALID && stamp.serial == previous && stamp.shared &&
          stamp.revision == 7);
    capacity(session, req);
    CHECK(commit(PkProjection{}) == PK_STATUS_OK && stamp.serial != previous);
    PkDisplay out{};
    CHECK(session.frame(req, out) == PK_STATUS_MISMATCH);
    req = {stamp.serial, {}, PK_SURFACE_PANEL, 0};
    CHECK(session.frame(req, out) == PK_STATUS_OK && !out.required.ops);
    std::cout << "Stale, malformed, capacity, overlap, retry and close checks passed\n";
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
