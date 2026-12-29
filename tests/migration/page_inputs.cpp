#include <ui/picture.h>
#include <puck_pages.inc>
#include <puck_menu.inc>
#include <iostream>
#include <stdexcept>
#include <string>
#include <cstring>

namespace {
using namespace puck;
using namespace puck::ui;

#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error("page line " + std::to_string(__LINE__) + ": " #test);                  \
    } while (false)

void limits(abi::Session& owner) {
    Face f;
    f.volume = "12.5";
    picture::PageFields fields;
    PkPage request{};
    request.kind = PK_PAGE_HOME;
    fields.read(request, f, nullptr);
    PkPlanned required{};
    auto send = [&] { return owner.exchange(PK_EVENT_PLAN, 0, request, required); };
    CHECK(send() == PK_STATUS_CAPACITY);
    CHECK(required.ops > 1 && required.targets > 0 && required.text > 1);
    std::vector<PkOp> ops(required.ops);
    std::vector<PkHotspot> targets(required.targets);
    std::vector<uint8_t> text(required.text);
    request.ops = {reinterpret_cast<uint8_t*>(ops.data()), ops.size() * sizeof(PkOp)};
    request.targets = {reinterpret_cast<uint8_t*>(targets.data()), targets.size() * sizeof(PkHotspot)};
    request.text = {text.data(), text.size() - 1};
    ops.front().kind = 91;
    targets.front().shape = 27;
    text.front() = 123;
    CHECK(send() == PK_STATUS_CAPACITY);
    CHECK(required.text == text.size() && ops.front().kind == 91 && targets.front().shape == 27 &&
          text.front() == 123);
    ++request.text.bytes;
    const auto valid = request;
    request.text = {request.ops.data, 4};
    CHECK(send() == PK_STATUS_INVALID);
    request = valid;
    request.text = {reinterpret_cast<uint8_t*>(fields.words), 4};
    CHECK(send() == PK_STATUS_INVALID);
    request = valid;
    --request.numbers.bytes;
    CHECK(send() == PK_STATUS_INVALID);
    request = valid;
    request.controls_only = 2;
    CHECK(send() == PK_STATUS_INVALID);
    request = valid;
    const auto original = fields.labels[0];
    fields.labels[0] = abi::token("\xff");
    CHECK(send() == PK_STATUS_INVALID);
    fields.labels[0] = {request.targets.data, 2};
    CHECK(send() == PK_STATUS_INVALID);
    fields.labels[0] = original;
    CHECK(ops.front().kind == 91 && targets.front().shape == 27 && text.front() == 123);
    CHECK(send() == PK_STATUS_OK && ops.front().kind == PK_OP_BOX && targets.front().shape == PK_SHAPE_DISC);
    request.controls_only = 1;
    request.ops = {};
    request.text = {};
    CHECK(send() == PK_STATUS_OK && required.ops == 0 && required.text == 0 &&
          required.targets == targets.size());
}

void edits(abi::Session& owner) {
    uint64_t edits = 14695981039346656037ull;
    const auto remember = [&](const Face& f, bool consumed) {
        const auto mix = [&](uint64_t n) { edits = (edits ^ n) * 1099511628211ull; };
        mix(consumed);
        mix(uint32_t(f.view));
        mix(f.list.position());
        mix(f.settings.darkAfter);
        mix(f.settings.sleepAfter);
        mix(f.settings.elapsed);
        mix(f.settings.volumeRing);
        mix(f.settings.showAudio);
        mix(f.settings.showVideo);
        mix(uint32_t(f.displaySave));
    };
    Face b;
    b.settings.darkAfter = 75000;
    b.settings.sleepAfter = 210000;
    b.displaySave = DisplaySave::saved;
    b.restore = Restore::ready;
    b.network = NetworkInfo{};
    b.controls.navigation = true;
    b.syncSettings();
    auto press = [&](Key k) {
        auto reply = abi::navigate(owner, b, PK_MENU_PRESS, k);
        CHECK(!reply.reset);
        remember(b, reply.consumed);
    };
    for (auto k : {Key::settings, Key::networkInfo, Key::pageBack, Key::scenes, Key::favorites,
                   Key::playerKeypad, Key::settings, Key::pageBack, Key::settings, Key::volumeTicks,
                   Key::audioInfo, Key::videoInfo, Key::timeDisplay})
        press(k);
    for (int i = 0; i < 32; ++i) {
        press(Key::screenTimeout);
        if (i % 3 == 0)
            press(Key::sleepTimeout);
        press(Key::scrollDown);
    }
    for (int d : {-986, 13, 14, -3, 53, 17, 500, -27}) {
        abi::navigate(owner, b, PK_MENU_SCROLL, Key::none, View::home, d);
        remember(b, true);
    }
    for (auto k : {Key::pageBack, Key::playerKeypad, Key::settings})
        press(k);
    b.controls.navigation = false;
    press(Key::pageBack);
    CHECK(b.view == View::home);
    // Frozen on the last native timer, scroll and history implementation.
    CHECK(edits == 9153413418749825349ull);
    press(Key::settings);
    CHECK(!abi::navigate(owner, b, PK_MENU_PRESS, Key::restoreDefaults).reset);
    CHECK(b.restore == Restore::confirm);
    CHECK(!abi::navigate(owner, b, PK_MENU_PRESS, Key::home).reset);
    CHECK(b.view == View::settings);
    CHECK(!abi::navigate(owner, b, PK_MENU_PRESS, Key::cancelDefaults).reset);
    CHECK(b.restore == Restore::ready);
    abi::navigate(owner, b, PK_MENU_PRESS, Key::restoreDefaults);
    CHECK(abi::navigate(owner, b, PK_MENU_PRESS, Key::confirmDefaults).reset);
    CHECK(!abi::navigate(owner, b, PK_MENU_PRESS, Key::confirmDefaults).reset);
    abi::navigate(owner, b, PK_MENU_RESET);
}
struct Compare {
    abi::Session owner;
    TouchSurface touch{owner};
    size_t cases = 0, hits = 0;
    // Baselines taken from the last independent page implementation.
    // Use explicit bytes so neither standard library nor pointer width enters them.
    uint64_t plans = 14695981039346656037ull, targets = 14695981039346656037ull;
    void remember(const Face& f, const picture::Storage& raw) {
        auto mix = [&](uint32_t word) { plans = (plans ^ word) * 1099511628211ull; };
        mix(uint32_t(raw.ops.size()));
        for (auto op : raw.ops) {
            mix(op.kind);
            mix(op.x);
            mix(op.y);
            mix(op.w);
            mix(op.paint);
            mix(op.b);
            if ((op.kind & 65535u) == PK_OP_TEXT) {
                const auto len = op.a & 65535u;
                CHECK(op.h >= 0 && size_t(op.h) + len <= raw.text.size());
                const auto line =
                    std::string_view(reinterpret_cast<const char*>(raw.text.data()) + op.h, len);
                mix(op.a >> 16);
                if (f.view == View::network && line == ui::buildLabel()) {
                    // The build date and source revision are deliberately variable.
                    mix(0xffff'ffffu);
                } else {
                    mix(len);
                    for (unsigned char c : line)
                        mix(c);
                }
            } else {
                mix(op.h);
                mix(op.a);
            }
        }
    }
    void check(const Face& f, int stride = 0) {
        picture::Storage after;
        picture::plan(owner, f, &after, &touch);
        remember(f, after);
        ++cases;
        if (stride == 0)
            return;
        const PageProbe controls(f);
        for (int y = 0; y < diameter; y += stride)
            for (int x = 0; x < diameter; x += stride) {
                if (Key(touch.event(PK_EDGE_PROBE, x, y).key) != controls.at(x, y))
                    throw std::runtime_error("target mismatch, case " + std::to_string(cases - 1) + " at " +
                                             std::to_string(x) + "," + std::to_string(y));
                targets = (targets ^ uint32_t(controls.at(x, y))) * 1099511628211ull;
                ++hits;
            }
    }
    void otherPages(Face f) {
        f.restore = Restore::hidden;
        f.network = NetworkInfo{"SSID", "192.0.2.3", "https://puck.local", "Open from phone", 3};
        f.controls = {true, true, true};
        f.playerFilter.block(Key::next);
        f.playerFilter.block(Key::navBack);
        f.sceneTiles[0] = {"Movie", Scene::shield, true};
        f.sceneTiles[1] = {"Radio", Scene::phone};
        f.sceneTiles[2] = {"Disc", Scene::disc};
        f.sceneTiles[3] = {"TV", Scene::roku};
        f.pages.scenes.tiles = {Key::scene3, Key::scene1, Key::scene4, Key::scene2};
        f.active = Scene::disc;
        f.pages.favorites.labels = {"Power", "Disc", "Sound", "TV"};
        f.pages.favorites.ring = {Key::irTop, Key::equipmentRight, Key::play, Key::previous};
        for (int j = 0; j < 8; ++j) {
            const auto stride = j ? 11 : 1;
            f.controls = {j % 2 == 0, j % 4 < 2, j < 5};
            f.notice = j % 2 ? "Issue" : "";
            f.progress = j < 4 ? j * 33 : -1;
            f.warning = j % 3 == 0;
            f.muted = j % 2 == 1;
            f.mediaFormat = j % 3 ? "Atmos" : "";
            f.remote = RemoteState(j % 4);
            f.stepAction = j % 3 == 0 ? Key::armStep : j % 3 == 1 ? Key::cancelStep : Key::none;
            f.observerSettings = j % 2;
            f.standaloneKeypad = j > 3;
            f.highlight = j % 2 ? Key::navLeft : Key::play;
            f.pages.keypad.transport = j < 4    ? Key::play
                                       : j == 4 ? Key::pauseOnly
                                       : j == 5 ? Key::none
                                                : Key::playOnly;
            f.canTurnOff = j % 2;
            f.canRetryOff = j > 4;
            f.scenePending = j == 3;
            if (j == 5) {
                f.sceneTiles[2].label.clear();
                f.pages.keypad.regions.done.y = 0;
                f.pages.scenes.bottomBar.y = 30;
                f.pages.remote.active = Key::none;
            }
            f.view = View::home;
            f.volumeOnly = true;
            check(f, stride);
            f.volumeOnly = false;
            f.observer = "Dining room";
            check(f, stride);
            f.view = View::playback;
            check(f, stride);
            f.observer.clear();
            for (View v :
                 {View::favorites, View::step, View::scenes, View::keypad, View::remote, View::network}) {
                f.view = v;
                check(f, stride);
            }
        }
        f.menu.title = "Devices";
        f.choices.title = "Controls";
        for (int i = 0; i < 12; ++i) {
            MenuRow r{"Action " + std::to_string(i), i % 3 ? "Note" : "", i % 2 != 0, i == 3};
            if (i < 4)
                f.menu.rows[i] = r;
            f.choices.rows.push_back(r);
        }
        f.choices.cursor = 4;
        f.choices.current = 3;
        for (View v : {View::choices, View::shortcuts, View::pairing, View::browser, View::switches}) {
            f.view = v;
            for (int j = 0; j < 4; ++j) {
                f.list = {j, 12, f.choiceList() ? j * 13 : 0};
                auto& menu = f.pages.menus[static_cast<size_t>(f.menuSource())];
                menu.select = j != 2;
                menu.back = j % 2 ? Key::closeMenu : Key::back;
                check(f, j ? 7 : 1);
            }
        }
        for (Screen s : {Screen::dark, Screen::asleep}) {
            f.screen = s;
            f.observer.clear();
            check(f, 1);
            f.observer = "Guest";
            f.observerSettings = false;
            check(f, 3);
            f.observerSettings = true;
            check(f, 3);
        }
    }
    void run() {
        limits(owner);
        edits(owner);
        Face f;
        f.source = "Receiver";
        f.volume = "18.0";
        f.units = "dB";
        check(f, 1);
        f.handsets[1] = true;
        f.sceneTiles[1].label = "Disc";
        f.sceneTiles[3].label = "Games";
        f.pages.home.labels = {"One", "Two", "Three", "Four"};
        f.equipmentBlock = {"Busy", nullptr, "Unsupported", nullptr};
        f.audio = "Audio";
        f.video = "Video";
        f.preset = "Preset";
        f.time = "1:03";
        f.notice = "Observe";
        f.detail = "Two lines";
        f.settings.theme.background = 0x123456;
        f.settings.theme.highlight = 0x230011;
        f.settings.theme.track = 0xba1234;
        f.settings.theme.onAccent = 0xffee00;
        f.settings.theme.border = 0xaa5500;
        f.settings.theme.button = 0x113322;
        f.settings.theme.buttonRadius = 2;
        f.pages.home.regions = {
            93, {{{112, 224, 327, 57}, {114, 228, 59, 137}, {144, 233, 149, 187}, {134, 224, 189, 302}}}};
        for (int i = 0; i <= int(Key::favorites); ++i) {
            auto& h = f.pages.home;
            h.ring.fill(Key(i));
            h.fullRemote = i % 2 ? Key::tvHandset : Key::discHandset;
            for (int j = 0; j < 4; ++j) {
                f.controls = {j != 0, j % 2 != 0, j >= 2};
                f.playbackKnown = j >= 2;
                f.playing = j % 2 != 0;
                f.progress = j * 32;
                f.level = i;
                f.muted = j == 1;
                f.settings.showAudio = j % 2 != 0;
                f.settings.showVideo = j < 2;
                check(f, i % 13 == 0 && !j ? 13 : 0);
            }
        }
        f.view = View::settings;
        f.hasPairing = f.hasSwitches = f.hasShortcuts = f.hasRemotes = true;
        f.network = NetworkInfo{};
        f.displaySave = DisplaySave::ready;
        f.restore = Restore::ready;
        f.syncSettings();
        for (int i = 0; i <= f.list.limit(); i += 3) {
            f.list.scrollPixels(i - f.list.position());
            f.restore = Restore::ready;
            check(f, i == 21 ? 1 : 17);
            f.restore = Restore::confirm;
            check(f, 29);
        }
        f.restore = Restore::failed;
        f.displaySave = DisplaySave::failed;
        f.pages.settings.bottom = Key::pageBack;
        f.settings.elapsed = true;
        f.settings.darkAfter = 45000;
        f.settings.sleepAfter = 1800000;
        check(f, 9);
        f.displaySave = DisplaySave::saved;
        check(f, 13);
        otherPages(f);
        CHECK(plans == 4168497413921359093ull);
        CHECK(targets == 7260930802949066209ull);
        std::cout << cases << " raw plans and " << hits << " input pixels matched\n";
    }
};
} // namespace
int main() try { Compare().run(); } catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
