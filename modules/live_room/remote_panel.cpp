#include "remote_panel.h"
#include <nlohmann/json.hpp>
#include <algorithm>
#include <cmath>
#include <utility>
#include <cstring>
#include <cstdio>

namespace live_room {
using namespace puck;
using namespace puck::ui;
using Json = nlohmann::json;

RemotePanel::RemotePanel(const Face& draft) : available(draft.handsets) {
    setLayout(draft.pages);
}

void RemotePanel::setLayout(const PageBindings& pages) {
    legend = pages.content().handsets;
    viewer = pages.content().handset;
    controls = pages.handset;
}

void RemotePanel::configure(const Json& choices, int buttonPixels, const PageBindings& pages,
                            abi::Session& session) {
    if (viewing())
        throw std::logic_error("Close handset before reconfiguration");
    if (config == UINT32_MAX)
        throw std::runtime_error("Handset configuration exhausted");
    ++config;
    const auto serial = ++attempt;
    catalog = {};
    setLayout(pages);
    minButtonPx = buttonPixels;
    for (size_t i = 0; i < available.size(); ++i) {
        const auto role = handsetRoles[i];
        available[i] = load && choices.contains(role);
        if (!available[i])
            continue;
        try {
            const auto& choice = choices.at(role);
            const auto expected = choice.at("profile").get<std::string>();
            const auto revision = choice.at("revision").get<int>();
            if (choice.at("revision") != revision)
                continue;
            auto record = load(role);
            if (attempt != serial)
                return;
            if (!record.valid())
                continue;
            abi::reviewBindings(session, role, expected, revision, record.profile);
            abi::PreparedRegions regions(session, record.profile);
            if (!record.valid())
                continue;
            catalog[i] = std::make_shared<InstalledMap>(InstalledMap{std::move(record), std::move(regions)});
        } catch (const std::exception&) {
            // One missing layout must not disable the other roles.
        }
    }
}
const InstalledMap* RemotePanel::installedMap(std::string_view role) const {
    for (size_t i = 0; i < catalog.size(); ++i) {
        const auto& map = catalog[i];
        if (handsetRoles[i] == role && map && map->record.valid())
            return map.get();
    }
    return nullptr;
}

void RemotePanel::request(Key key) {
    const auto role = handsetSlot(key);
    if (key == Key::pageBack || key == Key::fullRemote || (role < available.size() && available[role]))
        requested = key;
}

void RemotePanel::close(Face& face, puck::abi::Session& session) {
    if (viewing()) {
        PkViewer input{};
        input.kind = PK_VIEWER_CLOSE;
        apply(session, input);
    }
    ++attempt;
    face.overlay = nullptr;
    down = viewChanged = false;
    selected = -1;
    requested = Key::none;
    highlight = nullptr;
    tap.reset();
    lastFrame.reset();
    drawImage = {};
    queued = 0;
    outline.clear();
    notice.clear();
}

bool RemotePanel::pick(int index, puck::abi::Session& session) {
    const auto serial = ++attempt;
    try {
        if (generation == UINT32_MAX)
            throw std::runtime_error("Handset identity exhausted");
        // Pin the map and its opener even if preparation is cancelled.
        const auto item = catalog.at(index);
        if (!item || !item->record.valid() || !item->record.open)
            throw std::runtime_error("Missing handset");
        auto prepared = item->record.open();
        if (serial != attempt)
            return false;
        if (!prepared || !item->record.valid())
            throw std::runtime_error("Stale handset");
        drawImage = std::move(prepared);
        selected = index;
        ++generation;
        const auto rect = [](const Rectangle& b) { return PkRect{b.x, b.y, b.width, b.height}; };
        const bool backLeft = controls.left == Key::pageBack;
        const auto& image = profile().image;
        const PkLens lens{geometry().area(),
                          image.width,
                          image.height,
                          minButtonPx,
                          viewer.headerHeight,
                          viewer.track.x < 0 ? -viewer.trackEdge() : viewer.trackEdge(),
                          rect(backLeft ? viewer.left : viewer.right),
                          rect(backLeft ? viewer.right : viewer.left),
                          rect(viewer.feedback)};
        PkViewer input{};
        input.kind = PK_VIEWER_OPEN;
        input.spec = abi::borrowed(lens);
        apply(session, input);
        viewChanged = false;
    } catch (const std::exception&) {
        if (serial != attempt)
            return false;
        selected = -1;
        drawImage = {};
        notice = "Layout unavailable";
    }
    return true;
}

// A stationary handset only needs the previous and new outlines and the toast.
// Keep drawing the whole view on first open, a change of layout, a pan or a zoom.
void RemotePanel::invalidate(lv_obj_t* widget) {
    // The callback only queued input. The owner will publish the new view.
    if (queued)
        return;
    if (!viewing()) {
        lv_obj_invalidate(widget);
        return;
    }
    const auto& pos = view;
    if (!lastFrame || lastFrame->view.left != pos.left || lastFrame->view.top != pos.top ||
        lastFrame->view.scale != pos.scale) {
        lv_obj_invalidate(widget);
        lastFrame = Frame{pos, highlight, notice, damage};
        return;
    }
    if (lastFrame->outline == highlight && lastFrame->feedback == notice)
        return;

    lv_area_t area;
    lv_obj_get_coords(widget, &area);
    if (lastFrame->outline != highlight) {
        const auto damageOutline = [&](lv_area_t box) {
            lv_area_move(&box, area.x1, area.y1);
            lv_area_increase(&box, 4, 4); // Round line ends and antialiasing.
            lv_obj_invalidate_area(widget, &box);
        };
        if (lastFrame->outline)
            damageOutline(lastFrame->damage);
        if (highlight)
            damageOutline(damage);
        lastFrame->damage = damage;
        lastFrame->outline = highlight;
    }
    if (lastFrame->feedback != notice) {
        const auto& toast = viewer.feedback;
        const int x = area.x1 + radius + toast.x - toast.width / 2;
        const int y = area.y1 + radius + toast.y - toast.height / 2;
        const lv_area_t box{x, y, x + toast.width - 1, y + toast.height - 1};
        lv_obj_invalidate_area(widget, &box);
        lastFrame->feedback = notice;
    }
}

namespace {
template <class To, class From> To bits(From value) {
    static_assert(sizeof(To) == sizeof(From));
    To out;
    std::memcpy(&out, &value, sizeof(out));
    return out;
}
} // namespace

double RemotePanel::zoomLevel() const {
    return bits<double>(view.scale);
}

void RemotePanel::apply(abi::Session& session, PkViewer input) {
    input.config = config;
    input.asset = generation;
    input.role = uint32_t(selected + 1);
    input.notice = !notice.empty();
    if (input.kind == PK_VIEWER_DOWN || input.kind == PK_VIEWER_UP) {
        const auto map = geometry().borrow();
        input.points = map.points;
        input.regions = map.regions;
    }
    PkView next{};
    if (session.exchange(PK_EVENT_VIEWER, 0, input, next) != PK_STATUS_OK)
        throw std::invalid_argument("Handset view changed");
    view = next;
    viewChanged |= (view.flags & PK_VFLAG_CHANGED) != 0;
    down = (view.flags & PK_VFLAG_HELD) != 0;
    if (view.flags & PK_VFLAG_DISMISS)
        notice.clear();
    if (view.flags & PK_VFLAG_BACK)
        request(Key::pageBack);
    const auto* button = view.highlight ? &profile().buttons.at(view.highlight - 1) : nullptr;
    if (button != highlight)
        mark(session, button);
    if (view.button && view.button == view.highlight && highlight)
        tap = {{bits<double>(view.x), bits<double>(view.y)}};
    if (input.kind == PK_VIEWER_LOST || input.kind == PK_VIEWER_RESTORE || input.kind == PK_VIEWER_TURN)
        tap.reset();
}

void RemotePanel::restore(const Json& saved, abi::Session& session) {
    PkViewer input{};
    input.kind = PK_VIEWER_RESTORE;
    input.scale = bits<uint64_t>(std::clamp(saved.at("scale").get<double>(), 1., 2.));
    input.cx = bits<uint64_t>(saved.at("x").get<double>());
    input.cy = bits<uint64_t>(saved.at("y").get<double>());
    apply(session, input);
    viewChanged = false;
}

void RemotePanel::turn(int steps, abi::Session& session) {
    if (!viewing())
        return;
    PkViewer input{};
    input.kind = PK_VIEWER_TURN;
    input.steps = steps;
    apply(session, input);
}

void RemotePanel::mark(puck::abi::Session& session, const image_remote::Button* button) {
    highlight = nullptr;
    outline.clear();
    if (!button)
        return;
    const auto slot = uint32_t(button - profile().buttons.data() + 1);
    const auto& pos = view;
    std::array<PkPoint, puck::abi::PreparedRegions::maxVertices> points;
    const auto count =
        geometry().project(session, slot, {pos.left, pos.top}, profile().image.width, pos.width, points);
    if (!count)
        return;
    damage = {points[0].x, points[0].y, points[0].x, points[0].y};
    outline.reserve(count);
    for (size_t i = 0; i < count; ++i) {
        const auto p = points[i];
        outline.push_back({p.x, p.y});
        damage.x1 = std::min(damage.x1, p.x);
        damage.y1 = std::min(damage.y1, p.y);
        damage.x2 = std::max(damage.x2, p.x);
        damage.y2 = std::max(damage.y2, p.y);
    }
    highlight = button;
}

void RemotePanel::pointer(lv_event_code_t code, int x, int y) {
    // The LVGL callback owns no Rust state and must not re-enter the room.
    if (code == LV_EVENT_PRESS_LOST || queued == contacts.size()) {
        contacts[0] = {LV_EVENT_PRESS_LOST, 0, 0};
        queued = 1;
        return;
    }
    if (queued && code == LV_EVENT_PRESSING && contacts[queued - 1].code == code &&
        contacts[queued - 1].x == x && contacts[queued - 1].y == y)
        return;
    contacts[queued++] = {code, x, y};
}

void RemotePanel::process(puck::abi::Session& session) {
    const auto count = std::exchange(queued, size_t{});
    for (size_t i = 0; i < count; ++i)
        contact(session, contacts[i]);
}

void RemotePanel::contact(puck::abi::Session& session, const Contact& item) {
    if (!viewing())
        return;
    const auto [code, x, y] = item;
    PkViewer input{};
    input.kind = code == LV_EVENT_PRESSED      ? PK_VIEWER_DOWN
                 : code == LV_EVENT_RELEASED   ? PK_VIEWER_UP
                 : code == LV_EVENT_PRESS_LOST ? PK_VIEWER_LOST
                                               : PK_VIEWER_MOVE;
    input.x = x;
    input.y = y;
    apply(session, input);
}

// LVGL can draw between a physical release and the next room tick. Switch the
// overlay and its contents together here, under the same display lock.
void RemotePanel::updateView(Face& face, const Json& data, puck::abi::Session& session) {
    if (viewing() && !catalog[selected]->record.valid()) {
        close(face, session);
        return;
    }
    if (requested != Key::none) {
        const auto target = requested;
        close(face, session);
        if (target == Key::pageBack)
            return;
        if (target != Key::fullRemote && !pick(static_cast<int>(handsetSlot(target)), session))
            return;
        face.overlay = this;
    }
    if (viewing() && data.contains("remote_views")) {
        const auto& views = data.at("remote_views");
        const auto* role = handsetRoles[selected];
        if (views.contains(role))
            restore(views.at(role), session);
    }
}

std::optional<Json> RemotePanel::takePress(const Json& data) {
    if (!tap)
        return {};
    const auto [x, y] = *tap;
    tap.reset();
    const auto* role = handsetRoles[selected];
    if (!installedMap(role) || data.value("panel_role", "") != role || !data.contains("api_keys")) {
        feedback("Room busy");
        return {};
    }
    return Json{{"handset", role}, {"x", x}, {"y", y}, {"api_keys", data.at("api_keys")}};
}

void RemotePanel::feedback(const std::string& message) {
    notice = message;
    if (message.empty() && !down)
        highlight = nullptr;
}

void RemotePanel::previewControls() {
    previewViewer = true;
    notice = "Feedback";
}

OverlayFacts RemotePanel::facts() const {
    OverlayFacts data{};
    data.feedback = notice;
    data.installed = available;
    if (viewing()) {
        data.view = view;
        data.slot = uint32_t(selected + 1);
        data.serial = imageSerial();
        if (markedKey())
            data.outline = &outline;
        data.title = legend.roles[selected].label;
        std::snprintf(data.scale, sizeof(data.scale), "%.2gx", zoomLevel());
    } else if (previewViewer) {
        data.view.top = data.view.max_y = viewer.windowHeight();
        data.title = "Remote";
        std::snprintf(data.scale, sizeof(data.scale), "1x");
    }
    return data;
}

void RemotePanel::describe(Json& result) {
    result["page"] = viewing() ? "handset" : "handsets";
    if (!viewing())
        return;
    result["panel_role"] = handsetRoles[selected];
    if (std::exchange(viewChanged, false)) {
        result["remote_view"] = {
            {"scale", zoomLevel()}, {"x", bits<double>(view.cx)}, {"y", bits<double>(view.cy)}};
    }
}
} // namespace live_room
