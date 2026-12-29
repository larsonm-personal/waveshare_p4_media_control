// Full refresh versus partial and viewer projections, with frozen C++ checksums.
// Each flush rebuilds the actual panel buffer including its stride and clip.
#include <ui/presenter.h>
#include <remote_panel.h>
#include <ui/picture.h>
#include <display/dial_vectors.h>
#include <iostream>
#include <algorithm>
#include <numeric>
#include <chrono>
#include <stdexcept>
#include <vector>

namespace {
using namespace puck;
using namespace puck::ui;
using namespace live_room;
using Clock = std::chrono::steady_clock;
using Json = nlohmann::json;
void require(bool ok, const std::string& why) {
    if (!ok)
        throw std::runtime_error(why);
}
static Face sample() {
    Face f{};
    f.controls = {true, true, true};
    f.showDb(-43.5);
    f.source = "Media Player";
    f.audio = "Dolby Digital +";
    f.detail = "5.1   48 kHz";
    f.video = "4K   60 Hz";
    f.notice.clear();
    f.time = "01:32";
    f.progress = 43;
    f.playing = true;
    f.playbackKnown = true;
    f.hasShortcuts = f.hasPairing = f.hasSwitches = f.hasRemotes = true;
    f.network = NetworkInfo{"Laboratory", "192.0.2.17", "lab.invalid", "Connected", 3};
    f.restore = Restore::ready;
    f.displaySave = DisplaySave::ready;
    f.remote = RemoteState::active;
    f.active = Scene::shield;
    f.sceneTiles = {{{"Player", Scene::shield, true},
                     {"Disc", Scene::disc},
                     {"TV", Scene::roku},
                     {"Phone", Scene::phone}}};
    f.menu.title = "Actions";
    int n = 0;
    std::generate(f.menu.rows.begin(), f.menu.rows.end(),
                  [&] { return MenuRow{"Action " + std::to_string(++n), "Press to select", true}; });
    f.handsets.fill(true);
    f.syncSettings();
    return f;
}
static void populate(Face& f, int count) {
    f.choices.title = "Choose a source";
    f.choices.rows.clear();
    f.choices.current = 2;
    f.choices.cursor = 4;
    for (int i = 0; i < count; i++)
        f.choices.rows.push_back({"Source " + std::to_string(i + 1), "Ready for pairing"});
    f.list = {1, count, 20};
}
static void synthetic(lv_layer_t* layer, int left, int top, float scale) {
    Paint paint{layer, 0, 0};
    paint.box(left, top, int(std::lround(466 * scale)), int(std::lround(1110 * scale)), 3, 0x385b36);
}

static live_room::Handset load(std::string_view role) {
    live_room::Handset hs{};
    hs.profile.name = "Test receiver";
    hs.profile.id = "test";
    hs.profile.revision = 1;
    hs.profile.device = role == "tv" ? image_remote::Device::Tv : image_remote::Device::Receiver;
    hs.profile.image.width = 466;
    hs.profile.image.height = 1110;
    for (int top = 40; top < 1060; top += 100) {
        hs.profile.buttons.push_back({"test" + std::to_string(top),
                                      "Key",
                                      {{199, top}, {267, top}, {267, top + 58}, {199, top + 58}},
                                      image_remote::Action::Key,
                                      "up"});
    }
    hs.open = [] { return synthetic; };
    return hs;
}
struct Screen {
    std::vector<uint16_t> pixels = std::vector<uint16_t>(diameter * diameter);
    std::vector<uint16_t> buffer;
    lv_display_t* display = lv_display_create(diameter, diameter);
    unsigned bands{}, pixelsSent{};
    FaceView view;
    explicit Screen(int lines)
        : buffer(diameter * lines), view(lv_display_get_screen_active(display), 0, 0, [](Key) {}) {
        lv_display_set_user_data(display, this);
        lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB565);
        lv_display_set_buffers(display, buffer.data(), nullptr, uint32_t(buffer.size() * 2),
                               LV_DISPLAY_RENDER_MODE_PARTIAL);
        lv_display_set_flush_cb(display, [](lv_display_t* d, const lv_area_t* region, uint8_t* bytes) {
            auto& target = *static_cast<Screen*>(lv_display_get_user_data(d));
            const unsigned w = lv_area_get_width(region);
            const unsigned stride = lv_draw_buf_width_to_stride(w, LV_COLOR_FORMAT_RGB565);
            ++target.bands;
            target.pixelsSent += lv_area_get_size(region);
            for (int y = region->y1; y <= region->y2; ++y, bytes += stride)
                std::memcpy(target.pixels.data() + y * diameter + region->x1, bytes, w * 2);
            lv_display_flush_ready(d);
        });
    }
    ~Screen() { lv_display_delete(display); }
    double refresh(bool full = false) {
        if (full)
            lv_obj_invalidate(lv_display_get_screen_active(display));
        bands = pixelsSent = 0;
        const auto start = Clock::now();
        lv_refr_now(display);
        return std::chrono::duration<double, std::micro>(Clock::now() - start).count();
    }
};

struct Compare {
    int lines;
    abi::Session owner;
    Presenter presenter{owner};
    Screen plain, known, live;
    bool viewer = false;
    unsigned checks{};
    uint64_t pixels = 14695981039346656037ull, commandsRef = 14695981039346656037ull;
    explicit Compare(int count) : lines(count), plain(diameter), known(lines), live(lines) {
        live.view.onDraw([&](lv_layer_t* layer, int x, int y) {
            const auto saved = layer->_clip_area;
            if (viewer)
                presenter.drawViewer(layer, x, y);
            else
                presenter.draw(layer, x, y);
            require(!std::memcmp(&saved, &layer->_clip_area, sizeof saved), "Parent clip changed");
        });
        presenter.instrument(true);
    }
    void exact(const std::string& name, const char* projection) {
        const auto diff = std::mismatch(live.pixels.begin(), live.pixels.end(), plain.pixels.begin());
        if (diff.first == live.pixels.end())
            return;
        const auto at = diff.first - live.pixels.begin();
        size_t changed = 0;
        for (size_t i = 0; i < live.pixels.size(); ++i)
            changed += live.pixels[i] != plain.pixels[i];
        throw std::runtime_error(name + " " + projection + " at " + std::to_string(lines) + " rows differs " +
                                 std::to_string(changed) + " pixels, first " + std::to_string(at % diameter) +
                                 "," + std::to_string(at / diameter) + " got " + std::to_string(*diff.first) +
                                 " expected " + std::to_string(*diff.second));
    }
    bool publish(const Face& f) {
        const auto changed = presenter.record(f);
        live.view.sync(f);
        if (changed) {
            if (f.overlay)
                live.view.invalidate();
            else
                presenter.invalidate(live.view);
        }
        return changed;
    }
    // Control for the best single known native rectangle. Derive it
    // offline from the completed image. Exclude the oracle's scan time.
    double knownRectangle(const Face& f) {
        lv_area_t area{diameter, diameter, -1, -1};
        for (int y = 0; y < diameter; ++y) {
            for (int x = 0; x < diameter; ++x) {
                const auto i = y * diameter + x;
                if (plain.pixels[i] == known.pixels[i])
                    continue;
                area.x1 = std::min<int>(area.x1, x);
                area.x2 = std::max<int>(area.x2, x);
                area.y1 = std::min<int>(area.y1, y);
                area.y2 = std::max<int>(area.y2, y);
            }
        }
        known.view.sync(f);
        if (area.x2 >= 0)
            known.view.invalidate(area);
        const auto elapsed = known.refresh();
        require(known.pixels == plain.pixels, "Known native rectangle differs");
        return elapsed;
    }
    void capture(const std::string& name, const Face& f, bool all = true) {
        plain.view.sync(f);
        const auto original = plain.refresh(true);
        if (f.view != View::network)
            pixels = std::accumulate(plain.pixels.begin(), plain.pixels.end(), pixels,
                                     [](uint64_t sum, auto px) { return (sum ^ px) * 1099511628211ull; });
        const auto rectangle = all ? knownRectangle(f) : 0;
        const auto start = presenter.usage();
        const bool changed = publish(f);
        const auto local = live.refresh();
        const auto sent = live.pixelsSent;
        exact(name, "panel");
        if (!changed)
            require(!sent, "Unchanged picture flushed");
        const auto stats = presenter.usage();
        require(stats.viewers == start.viewers, "Local work prepared a web projection");
        if (all) {
            if (changed) {
                bool stale = false;
                try {
                    drawCommands(presenter);
                } catch (const std::logic_error&) {
                    stale = true;
                }
                require(stale, "Published stale web view");
            }
            const bool reused = presenter.reuseViewer();
            if (changed && !f.choiceList() && f.view == View::home)
                require(reused, "Home waited for a second display measurement");
            if (!reused)
                presenter.prepareViewer();
            const auto expected = liveVectors(f);
            if (f.view != View::network)
                commandsRef = std::accumulate(
                    expected.begin(), expected.end(), commandsRef,
                    [](uint64_t sum, unsigned char c) { return (sum ^ c) * 1099511628211ull; });
            auto commands = drawCommands(presenter);
            require(commands.dump(-1, ' ', true) == expected, name + " changed public commands");
            presenter.prepareViewer();
            const auto result = presenter.usage();
            require(result.viewers == start.viewers + unsigned(changed), "Repeated projection");
            if (changed && result.web > result.panel)
                require(!reused, "Lost off-screen Webmin rows");
            viewer = true;
            live.refresh(true);
            exact(name, "web");
            viewer = false;
            presenter.instrument(false);
            const auto unculled = live.refresh(true);
            exact(name, "unculled");
            presenter.instrument(true);
            const auto culled = live.refresh(true);
            exact(name, "culled");
            if (lines == 50)
                std::cout << name << ": bytes " << stats.panel - 32 << "/" << result.web - 32 << " + bounds "
                          << stats.bounds << " fitted " << stats.fitted << " reserved " << result.reserved
                          << ", fit " << stats.fits - start.fits << " sent " << sent << " dispatched "
                          << stats.painted - start.painted << "/" << stats.visits - start.visits
                          << " operations, us " << original << "/" << rectangle << "/" << unculled << "/"
                          << culled << "/" << local << '\n';
        }
        ++checks;
    }
    void fixtures() {
        for (auto pair : std::vector<std::pair<const char*, View>>{{"Home", View::home},
                                                                   {"Favorites", View::favorites},
                                                                   {"Scenes", View::scenes},
                                                                   {"Settings", View::settings},
                                                                   {"Network", View::network},
                                                                   {"Remote", View::remote},
                                                                   {"Keypad", View::keypad},
                                                                   {"Browser", View::browser},
                                                                   {"Step", View::step}}) {
            auto f = sample();
            f.view = pair.second;
            if (f.view == View::browser)
                f.list = {0, 12, 0};
            capture(pair.first, f);
        }
        Face f = sample();
        f.volumeOnly = true;
        capture("Denon", f);
        f = sample();
        f.observer = "Observer";
        f.mediaFormat = "5.1";
        capture("Observer", f);
        f.view = View::playback;
        capture("Playback", f);
        f = sample();
        f.view = View::choices;
        populate(f, 8);
        capture("Choices", f);
        f.view = View::pairing;
        capture("Pairing", f);
        f = sample();
        f.view = View::settings;
        f.list.scrollPixels(89);
        capture("Settings mid-drag", f);
        f.list.scrollPixels(1 << 16);
        capture("Settings end", f);
        f = sample();
        f.muted = true;
        f.notice = "Audio off";
        capture("Home muted", f);
        f = sample();
        f.settings.theme.readoutSize = 36;
        f.settings.theme.labelSize = 20;
        f.source = "Large \xc3\xa9"
                   "cran \xf0\x9f\x94\x88 - a source longer than a line";
        f.detail = "Line\r\n break";
        capture("Home long UTF-8", f);
        f = sample();

        std::weak_ptr<int> lastRaster;
        RemotePanel picker([&](std::string_view role) {
            auto source = load(role);
            source.open = [&] {
                auto pin = std::make_shared<int>(0);
                lastRaster = pin;
                return [pin](lv_layer_t* layer, int left, int top, float scale) {
                    synthetic(layer, left, top, scale);
                };
            };
            return source;
        });
        const Json chosen{{"profile", "test"}, {"revision", 1}};
        picker.configure(Json{{"receiver", chosen}, {"tv", chosen}}, 58, f.pages, owner);
        auto open = [&](Key key) {
            picker.request(key);
            picker.updateView(f, Json::object(), owner);
        };
        open(Key::fullRemote);
        capture("Picker", f);
        open(Key::receiverHandset);
        require(picker.viewing(), "Missing handset");
        capture("Handset", f);
        bool found = false;
        for (int y = 110; y < 310 && !found; y += 10) {
            picker.pointer(LV_EVENT_PRESSED, 233, y);
            picker.process(owner);
            picture::Storage storage;
            picture::plan(owner, f, &storage, nullptr);
            found = !storage.points.empty();
            if (!found) {
                picker.pointer(LV_EVENT_PRESS_LOST, 0, 0);
                picker.process(owner);
            }
        }
        require(found, "No highlighted key");
        capture("Handset press", f);
        picker.pointer(LV_EVENT_PRESS_LOST, 0, 0);
        picker.process(owner);
        picker.turn(3, owner);
        picker.feedback("Sent");
        capture("Handset scrolled", f);
        const auto old = picker.imageSerial();
        const auto previous = lastRaster;
        open(Key::receiverHandset);
        require(old != picker.imageSerial(), "Stale raster serial");
        require(!previous.expired(), "Freed before replacing the frame");
        capture("Replaced handset", f);
        require(previous.expired(), "Retained an obsolete frame");
        picker.close(f, owner);
        require(!lastRaster.expired(), "Close freed a displayed drawing");
        RemotePanel preview(f);
        preview.previewControls();
        f.overlay = &preview;
        capture("Editor viewer", f);
        require(lastRaster.expired(), "Editor kept previous strips pinned");
        f = sample();
        f.view = View::pairing;
        populate(f, 128);
        capture("Stress 128 rows", f);
        f.list.scrollPixels(1 << 16);
        capture("Stress last row", f);
        f = sample();
        f.screen = puck::Screen::dark;
        capture("Dark", f);
        f.screen = puck::Screen::asleep;
        capture("Asleep", f);
        f = sample();
        capture("Wake", f);
        f.showDb(-44);
        capture("Half dB", f);
        f.showDb(-41);
        capture("Three dB", f);
        f.time = "01:33";
        capture("Clock", f);
        f.view = View::settings;
        capture("Before scroll", f);
        f.list.scrollPixels(23);
        capture("Scroll 23", f);
        f.list.scrollPixels(-23);
        capture("Reverse 23", f);
        f.restore = Restore::confirm;
        capture("Confirmation", f);
        f = sample();
        capture("Restore", f);
        f.settings.theme.text = 0xb4d312;
        f.settings.theme.accent = 0x3d7281;
        f.settings.theme.readoutSize = 36;
        f.settings.theme.labelSize = 16;
        capture("Theme", f);
        f.progress = -1;
        capture("No progress", f);
        f.settings.volumeRing = false;
        capture("No meter", f);
        f.notice = "Temporary";
        capture("Notice", f);
        f.notice.clear();
        capture("Expired", f);
        f = sample();
        f.showDb(-38);
        publish(f);
        f.view = View::settings;
        publish(f);
        f = sample();
        f.showDb(-55);
        capture("Skipped paints", f);
        f = sample();
        // Exercise each illuminated meter boundary, including wrapped angles.
        for (int i = -160; i <= 36; ++i) {
            f.showDb(i * 0.5);
            capture("level " + std::to_string(i), f, false);
        }
        for (int i = 36; i >= -160; i -= 3) {
            f.showDb(i * 0.5);
            capture("reverse " + std::to_string(i), f, false);
        }
        f = sample();
        f.view = View::settings;
        for (int step : {3, 13, 29, 44, 119, 96, -57, -131, -1, -93, -122}) {
            f.list.scrollPixels(step);
            capture("step " + std::to_string(step), f, false);
        }
        // Compare against the retired renderer. Network includes the build stamp.
        require(pixels == 6948574954282898676ull, "Full surface baseline changed");
        require(commandsRef == 1378365937365792932ull, "Viewer baseline changed");
        std::cout << checks << " frames at " << lines << " rows matched the full native surface\n";
    }
};
} // namespace

int main() try {
    lv_init();
    for (int lines : {50, 96, 128, 466})
        Compare(lines).fixtures();
    lv_deinit();
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
