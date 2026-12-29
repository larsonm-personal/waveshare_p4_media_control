// Physical touch edges are queued while LVGL owns the panel. No Rust call
// or equipment command is allowed until the room processes that batch.
#include <remote_panel.h>
#include <scene_config.h>
#include <iostream>
#include <stdexcept>

namespace {
using Json = nlohmann::json;
using namespace live_room;

void require(bool valid, const char* why) {
    if (!valid)
        throw std::runtime_error(why);
}

Handset load(std::string_view) {
    Handset h;
    h.profile.device = image_remote::Device::Tv;
    h.profile.id = "sample";
    h.profile.revision = 1;
    h.open = [] { return [](lv_layer_t*, int, int, float) {}; };
    h.profile.image = {"test.svg", 100, 180, {}};
    h.profile.buttons.push_back(
        {"ok", "OK", {{35, 80}, {65, 80}, {65, 110}, {35, 110}}, image_remote::Action::Key, "select"});
    return h;
}
} // namespace

int main() try {
    puck::abi::Session session;
    const auto config = sim::parseWheel(sim::factorySettings());
    puck::Face face;
    face.pages = config.pages.bindings;
    RemotePanel panel(load);
    const Json chosen = {{"tv", {{"profile", "sample"}, {"revision", 1}}}};
    panel.configure(chosen, 48, face.pages, session);
    const Json client{{"panel_role", "tv"}, {"api_keys", Json::object()}};
    auto open = [&] {
        panel.request(puck::Key::tvHandset);
        panel.updateView(face, {}, session);
        require(panel.viewing("tv"), "Did not open synthetic handset");
    };
    open();
    auto down = [&] { panel.pointer(LV_EVENT_PRESSED, 233, 233); };
    auto up = [&] { panel.pointer(LV_EVENT_RELEASED, 233, 233); };
    auto accept = [&] {
        panel.process(session);
        auto tap = panel.takePress(client);
        require(!panel.takePress(client), "Repeated release");
        return bool(tap);
    };
    down();
    up();
    require(!panel.takePress(client), "LVGL dispatched before owner");
    require(accept(), "A quick complete tap was lost");
    down();
    require(!accept(), "Down dispatched");
    panel.pointer(LV_EVENT_PRESS_LOST, 0, 0);
    up();
    require(!accept(), "Lost contact dispatched");
    down();
    panel.pointer(LV_EVENT_PRESSING, 233, 249);
    panel.pointer(LV_EVENT_PRESSING, 233, 233);
    up();
    require(!accept(), "Reversal lost threshold crossing");
    down();
    for (int i = 0; i < 100; ++i)
        panel.pointer(LV_EVENT_PRESSING, 230 + i % 3, 233);
    up();
    require(!accept(), "Overflow dispatched a partial gesture");
    down();
    up();
    require(accept(), "Input failed to recover");
    down();
    up();
    panel.close(face, session);
    open();
    require(!accept(), "Reopened profile accepted old gesture");
    down();
    up();
    panel.process(session);
    require(!panel.takePress({{"panel_role", "disc"}, {"api_keys", Json::object()}}), "Wrong role");
    require(!panel.takePress(client), "Rejected gesture retried");
    panel.feedback("");
    down();
    panel.process(session);
    panel.turn(1, session);
    up();
    require(!accept(), "Turn retained a held target");
    panel.close(face, session);
    puck::abi::Session another;
    // A configuration owns its maps. The picture can be cold, evicted or
    // cancelled without repeating a lookup or keeping a render target alive.
    int loads = 0, opens = 0, epoch = 1, revision = 1;
    bool missing = false, cancel = false, revoke = false, duplicate = false, bad = false;
    std::weak_ptr<int> image;
    std::function<void()> onClose;
    RemotePanel check([&](std::string_view role) {
        ++loads;
        auto h = load(role);
        h.profile.revision = revision;
        if (duplicate)
            h.profile.buttons.push_back(h.profile.buttons.front());
        if (bad)
            h.profile.buttons[0].value = "invalid";
        h.current = [&, pin = epoch] { return epoch == pin; };
        h.open = [&]() -> DrawHandset {
            ++opens;
            if (missing)
                return {};
            auto ptr = std::make_shared<int>(opens);
            image = ptr;
            if (cancel)
                onClose();
            if (revoke)
                ++epoch;
            return [ptr](lv_layer_t*, int, int, float) {};
        };
        return h;
    });
    onClose = [&] { check.close(face, another); };
    auto configure = [&](const Json& choice) { check.configure(choice, 48, face.pages, another); };
    auto pick = [&] {
        check.request(puck::Key::tvHandset);
        check.updateView(face, {}, another);
    };
    auto close = [&] { check.close(face, another); };
    configure(chosen);
    auto* cached = check.installedMap("tv");
    require(cached && loads == 1 && !opens && !check.installedMap("other"), "Map-only lookup");
    require(cached->regions.hit(another, 50, 95) == 1 && !opens, "Key needed a picture");
    pick();
    require(check.viewing() && !image.expired() && opens == 1, "Cold open");
    const auto first = check.imageSerial();
    close();
    require(image.expired(), "Image leaked after close");
    pick();
    require(check.viewing() && opens == 2 && check.imageSerial() != first &&
                cached == check.installedMap("tv") && loads == 1,
            "Warm open reparsed or reused picture");
    check.pointer(LV_EVENT_PRESSED, 233, 233);
    check.pointer(LV_EVENT_RELEASED, 233, 233);
    check.process(another);
    ++epoch;
    require(!check.takePress(client) && !check.installedMap("tv"), "Revoked gesture accepted");
    check.updateView(face, {}, another);
    require(!check.viewing() && image.expired(), "Revoked artwork held");
    configure(chosen);
    missing = true;
    pick();
    require(!check.viewing() && check.installedMap("tv"), "Missing art disabled map");
    missing = false;
    cancel = true;
    pick();
    require(!face.overlay && !check.viewing() && image.expired(), "Late picture after close");
    cancel = false;
    revoke = true;
    pick();
    require(!check.viewing() && !check.installedMap("tv") && image.expired(),
            "Late picture after replacement");
    close();
    revoke = false;
    revision = 2;
    configure(chosen);
    require(!check.installedMap("tv"), "Stale public revision");
    auto changed = chosen;
    changed["tv"]["revision"] = 2;
    duplicate = true;
    configure(changed);
    require(!check.installedMap("tv"), "Duplicate action ID");
    duplicate = false;
    bad = true;
    configure(changed);
    require(!check.installedMap("tv"), "Unknown key");
    bad = false;
    configure(changed);
    pick();
    require(check.viewing() && check.profile().revision == 2, "Updated map was lost");
    close();
    std::cout << "Independent handset contact, cancellation, reversal, overflow and revision checks passed\n";
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
