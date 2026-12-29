#include <dial.h>
#include <iostream>
#include <utility>
#include <vector>

// Use the live dial's normal refresh boundary. An unchanged RGB565 buffer alone
// cannot tell us whether LVGL spent time repainting the same picture.
int main() {
    using Json = nlohmann::json;
    constexpr int side = puck::ui::diameter;
    lv_init();
    auto* display = lv_display_create(side, side);
    std::vector<uint16_t> pixels(side * side);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB565);
    lv_display_set_buffers(display, pixels.data(), nullptr, side * side * 2, LV_DISPLAY_RENDER_MODE_FULL);
    int flushes = 0;
    lv_display_set_user_data(display, &flushes);
    lv_display_set_flush_cb(display, [](lv_display_t* d, const lv_area_t*, uint8_t*) {
        ++*static_cast<int*>(lv_display_get_user_data(d));
        lv_display_flush_ready(d);
    });
    int requests = 0;
    lv_display_add_event_cb(
        display, [](lv_event_t* e) { ++*static_cast<int*>(lv_event_get_user_data(e)); },
        LV_EVENT_REFR_REQUEST, &requests);

    // The normal header and one key suffice to distinguish a remote from its picker.
    live_room::Dial dial(lv_screen_active(), [](std::string_view role) {
        live_room::Handset remote;
        auto& p = remote.profile;
        p.id = role == "tv" ? "lg-ai-mr26ga-us" : role == "shield" ? "shield-2019" : "denon-rc1262";
        p.revision = 1;
        p.device = role == "tv"       ? image_remote::Device::Tv
                   : role == "shield" ? image_remote::Device::Shield
                                      : image_remote::Device::Receiver;
        remote.profile.image = {"test.svg", 100, 180, {}};
        remote.profile.buttons.push_back(
            {"ok", "OK", {{35, 80}, {65, 80}, {65, 110}, {35, 110}}, image_remote::Action::Key, "select"});
        remote.open = [] { return [](lv_layer_t*, int, int, float) {}; };
        return remote;
    });
    std::vector<uint16_t> previousPixels(pixels.size());
    Json previousCommands;
    bool ok = true;
    {
        live_room::SwitchFeedback feed;
        puck::abi::Session session;
        std::vector<switch_plan::Switch> roles{{"a", "First"}, {"b", "Second"}};
        av::State seen;
        auto sample = [&](uint64_t started) {
            feed.accept(session, roles, {{2, started, started + 10, 0, PK_POWER_ON}}, 2, started + 10);
            feed.bind(seen, roles);
        };
        sample(100);
        sample(3100);
        ok &= seen.outlet(0).at(5100) == av::Power::on;
        std::swap(roles[0], roles[1]);
        feed.bind(seen, roles);
        ok &= seen.outlet(0).at(5100) == av::Power::unknown;
        ok &= seen.outlet(1).at(5100) == av::Power::on;
        ok &= seen.outlet(1).at(8100) == av::Power::unknown;
        feed.accept(session, roles, {}, 0, 5200);
        feed.bind(seen, roles);
        ok &= seen.outlet(1).at(5200) == av::Power::unknown;
        if (!ok)
            std::cerr << "Fresh switch evidence was lost or renewed by presentation\n";
    }
    auto check = [&](const char* step, const Json& input, bool changed, bool cueOnly = false) {
        requests = flushes = 0;
        auto reply = dial.exchange(input);
        lv_refr_now(display);
        const bool pixelsChanged = pixels != previousPixels;
        const bool commandsChanged = reply.at("commands") != previousCommands;
        if (requests != int(changed) || flushes != int(changed) || pixelsChanged != changed ||
            commandsChanged != (changed && !cueOnly)) {
            std::cerr << step << " expected " << int(changed) << " redraws, got " << requests
                      << " requests and " << flushes << " flushes, pixels changed " << pixelsChanged
                      << ", Webmin changed " << commandsChanged << '\n';
            ok = false;
        }
        previousPixels = pixels;
        previousCommands = std::move(reply.at("commands"));
        return reply;
    };
    const Json poll = {{"readings", Json::object()}};
    check("Home", {{"wheel", sim::factorySettings()}, {"readings", Json::object()}}, true);
    check("same Home", poll, false);
    check("remote picker", {{"gesture", "touch 307 75 307 75"}}, true);
    check("unchanged picker", poll, false);
    check("Settings", {{"page", "settings"}}, true);
    check("unchanged poll", poll, false);
    check("at top", {{"gesture", "turn 1"}}, false);
    check("swipe", {{"gesture", "touch 233 270 233 190"}}, true);
    check("same rows", poll, false);
    check("turn back", {{"gesture", "turn 4"}}, true);
    check("timer tap", {{"gesture", "touch 233 143 233 143"}}, true);
    check("after save", poll, false);
    check("pairing", {{"page", "pairing"}}, true);
    const Json tap = {{"gesture", "touch 233 143 233 143"}};
    check("find", tap, true);
    auto results = [](const char* id) {
        Json match = {{"label", "Receiver"}, {"note", "Main zone"}, {"id", id}};
        return Json{{"pairing", {{"matches", Json::array({match})}}}};
    };
    check("first match", results("old"), true);
    // Keep a real LVGL contact down across an invisible change in row identity.
    auto* touch = lv_indev_create();
    lv_indev_set_type(touch, LV_INDEV_TYPE_POINTER);
    lv_indev_set_mode(touch, LV_INDEV_MODE_EVENT);
    lv_indev_data_t sample{};
    lv_indev_set_user_data(touch, &sample);
    lv_indev_set_read_cb(touch, [](lv_indev_t* device, lv_indev_data_t* data) {
        *data = *static_cast<lv_indev_data_t*>(lv_indev_get_user_data(device));
    });
    auto contact = [&](int x, int y, lv_indev_state_t state) {
        sample.point = {x, y};
        sample.state = state;
        lv_indev_read(touch);
    };
    // Distinguish a real held press from a down/up batch. The cue must
    // disappear even if a replacement uses exactly the same label.
    // Freeze the frame before check() replaces previousPixels on every sample.
    const std::vector<uint16_t> unpressed(pixels.begin(), pixels.end());
    contact(233, 143, LV_INDEV_STATE_PRESSED);
    check("show local contact", poll, true, true);
    check("stationary hold", poll, false);
    check("remove on rebinding", results("replacement"), true, true);
    if (pixels != unpressed) {
        std::cerr << "Rebinding left stale contact pixels\n";
        ok = false;
    }
    contact(233, 143, LV_INDEV_STATE_RELEASED);
    check("no action on replaced release", poll, false);

    contact(233, 143, LV_INDEV_STATE_PRESSED);
    check("same label, new target", results("new"), false);
    contact(233, 143, LV_INDEV_STATE_RELEASED);
    check("release on replacement", poll, false);
    check("fresh tap", tap, true);
    auto confirm = check("confirm", {{"gesture", "touch 233 203 233 203"}}, true);
    if (confirm.at("pair").at("id") != "new")
        ok = false;

    // A physical release and the next room tick are separate. Flush in between
    // so a transient picker cannot hide behind a correct final Webmin frame.
    auto transition = [&](const char* step, int x, int y, const char* destination) {
        for (auto state : {LV_INDEV_STATE_PRESSED, LV_INDEV_STATE_RELEASED}) {
            contact(x, y, state);
            lv_refr_now(display);
            if (pixels != previousPixels) {
                std::cerr << step << " painted an intermediate page before the room tick\n";
                ok = false;
            }
        }
        const auto reply = check(step, poll, true);
        if (reply.at("page") != destination || reply.contains("action")) {
            std::cerr << step << " expected " << destination << " without an equipment command\n";
            ok = false;
        }
    };
    check("return Home", {{"page", "home"}}, true);
    check("picker", {{"gesture", "touch 307 75 307 75"}}, true);
    transition("choose TV", 340, 133, "handset");
    transition("Back from TV", 137, 77, "home");

    auto direct = sim::factorySettings();
    direct["pages"]["home"]["full_remote"] = {{"action", "handset.open"}, {"role", "tv"}};
    direct["pages"]["shortcuts"] =
        Json::array({{{"mods", {"ctrl"}}, {"key", "b"}, {"bind", {{"action", "page.back"}}}}});
    check("direct Home link", {{"wheel", direct}, {"readings", Json::object()}}, true);
    transition("direct TV", 307, 75, "handset");
    const Json back = {{"shortcut", {{"usage", 5}, {"ctrl", true}, {"shift", false}}}};
    if (check("Back shortcut", back, true).at("page") != "home")
        ok = false;
    lv_indev_delete(touch);
    lv_display_delete(display);
    lv_deinit();
    return ok ? 0 : 1;
}
