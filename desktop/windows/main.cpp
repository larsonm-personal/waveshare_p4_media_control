#include "denon/denon_demo.h"
#include "denon/denon_trace.h"
#include "denon/denon_trial.h"
#include "denon/denon_view.h"
#include "hid/hid_demo.h"
#include "home_assistant/observe.h"
#include "ir/picker_menu.h"
#include "startup.h"
#include "output_pane.h"
#include "panel/display.h"
#include "players/room_view.h"
#include "players/shield_remote.h"
#include "players/tv_view.h"
#include "simulator/room.h"
#include <denon/windows.h>
#include <ui/navigation.h>
#include <windows.h>
#include <windowsx.h>
#include <algorithm>
#include <future>
#include <memory>
#include <optional>
#include <nlohmann/json.hpp>

namespace {
using namespace sim;
using namespace puck;
using namespace std::chrono_literals;

// WM_KEYDOWN bit 30 is set when the key was already down.
constexpr LPARAM held = 1L << 30;
constexpr bool acceptKeyDown(WPARAM key, LPARAM flags) {
    return !(flags & held) || key == VK_UP || key == VK_DOWN;
}
static_assert(acceptKeyDown('M', 0) && !acceptKeyDown('M', held) && !acceptKeyDown(VK_SPACE, held));
static_assert(acceptKeyDown(VK_UP, held) && acceptKeyDown(VK_DOWN, held));

// Translate Windows key codes at the edge. The P4 and desktop share the
// keyboard layout and the rule for deciding which page receives a key.
unsigned navigationUsage(WPARAM key) {
    switch (key) {
    case VK_UP:
        return 0x52;
    case VK_DOWN:
        return 0x51;
    case VK_LEFT:
        return 0x50;
    case VK_RIGHT:
        return 0x4f;
    case VK_RETURN:
        return 0x28;
    case VK_ESCAPE:
        return 0x29;
    case VK_HOME:
        return 0x4a;
    default:
        return 0;
    }
}

class App {
    OutputPane log;
    Display display;
    std::optional<Room> room;
    std::optional<HidDemo> hid;
    std::optional<ShieldRemote> shield;
    std::optional<DenonDemo> demo;
    std::optional<denon::WindowsReceiver> avr;
    std::optional<Endpoint> endpoint;
    DenonMonitor denonView;
    std::optional<DenonRecorder> recorder;
    std::optional<DenonReplay> replay;
    std::optional<PlayerView> playerView;
    std::optional<RoomViewDemo> roomDemo;
    std::optional<RoomWatch> roomWatch;
    std::optional<TvView> tvView;
    std::optional<TvViewDemo> tvDemo;
    std::string playerInput;
    std::optional<DenonTrial> trial;
    std::optional<denon::Zone> demoZone;
    using TrialReply = DenonTrial::Reply;
    std::future<TrialReply> trialRead;
    std::future<denon::Reading> pending;
    std::future<ha::Reply> haRead;
    size_t haIndex = 0;
    Dashboard monitor;
    Settings viewer;
    PageBindings viewerPages;
    const Millis started = GetTickCount64();
    Millis offset = 0;
    Drag drag;
    bool dragging = false, touching = false;
    int rotation = 0, wheel = 0;
    Millis now() const { return GetTickCount64() - started + offset; }

    // Age a read from dispatch, including time spent waiting for a response.
    Millis readStarted = 0;

    void pollHomeAssistant(Millis tick) {
        auto& ep = *endpoint;
        if (haRead.valid() && haRead.wait_for(0s) == std::future_status::ready)
            ep.sources[haIndex].entity.record(haRead.get(), readStarted, tick);

        // Repaint from current readings even while another request is in flight.
        monitor = observed(ep, tick, std::chrono::system_clock::now(), viewer);
        if (haRead.valid())
            return;
        if (auto next = ep.next(tick)) {
            haIndex = *next;
            readStarted = tick;
            haRead = std::async(std::launch::async, fetch, ep.server, ep.sources[haIndex].entity.id);
        }
    }

    void pollTrial(Millis tick) {
        trial->tick(tick);
        if (trialRead.valid() && trialRead.wait_for(0s) == std::future_status::ready) {
            try {
                trial->finish(trialRead.get(), readStarted, tick);
            } catch (const std::exception& e) {
                trial->failed(e.what(), tick);
            }
        }
        if (trialRead.valid() || !trial->due(tick))
            return;
        const auto step = trial->dispatch(tick);
        if (demoZone) {
            if (step) {
                trial->sent(tick);
                demoZone->volumeDb = step->target.db;
            }
            trial->record(*demoZone, tick, tick);
            return;
        }
        readStarted = tick;
        const auto start = std::chrono::steady_clock::now();
        trialRead = std::async(std::launch::async, [reader = &*avr, step, start]() -> TrialReply {
            if (!step)
                return {reader->readZone()};
            const auto deadline = start + std::chrono::milliseconds(step->remainingMs);
            const auto write = reader->sendIfUnchanged(step->target, step->before, deadline);
            if (write == denon::SendResult::skipped)
                return {std::nullopt, write};
            // Read once even if the reply was lost. Never repeat the step.
            try {
                return {reader->readZone(), write};
            } catch (const std::runtime_error&) {
                return {std::nullopt, write};
            }
        });
    }

    template <class Reader> void pollFeed(Reader& reader, Millis tick) {
        // The launcher supplies the reports. Never wait for a line on the UI thread.
        const HANDLE pipe = GetStdHandle(STD_INPUT_HANDLE);
        DWORD available = 0, count = 0;
        if (!PeekNamedPipe(pipe, nullptr, 0, nullptr, &available, nullptr))
            reader.finish();
        else if (available) {
            char bytes[4096];
            if (ReadFile(pipe, bytes, std::min<DWORD>(available, sizeof bytes), &count, nullptr))
                reader.feed({bytes, count}, tick);
            else
                reader.finish();
        }
    }

    static bool writeRequest(const std::string& request) {
        if (request.empty())
            return true;
        const HANDLE pipe = GetStdHandle(STD_OUTPUT_HANDLE);
        DWORD sent = 0;
        return GetFileType(pipe) == FILE_TYPE_PIPE &&
               WriteFile(pipe, request.data(), static_cast<DWORD>(request.size()), &sent, nullptr) &&
               sent == request.size();
    }

    void pollRoomWatch(Millis tick) {
        const auto request = roomWatch->update(denonView, tick);
        auto& player = roomWatch->reader();
        if (!writeRequest(request))
            player.finish();
        pollFeed(player, tick);
        monitor = roomWatch->snapshot(denonView, tick, viewer);
    }

    void poll() {
        const Millis tick = now();
        if (shield) {
            if (!shield->offlineDemo())
                pollFeed(*shield, tick);
            if (!avr) {
                monitor = shield->snapshot(tick);
                return;
            }
        }
        if (replay) {
            monitor = replay->snapshot(tick, viewer);
            return;
        }
        if (tvDemo) {
            monitor = tvDemo->snapshot(tick, viewer);
            return;
        }
        if (roomDemo) {
            monitor = roomDemo->snapshot(tick, viewer);
            return;
        }
        if (tvView)
            pollFeed(*tvView, tick);
        if (playerView) {
            pollFeed(*playerView, tick);
            if (!avr) {
                monitor = playerView->snapshot(tick, viewer);
                return;
            }
        }
        if (trial)
            return pollTrial(tick);
        if (endpoint) {
            pollHomeAssistant(tick);
            return;
        }
        pollReceiver(tick);
    }

    void pollReceiver(Millis tick) {
        if (pending.valid() && pending.wait_for(0s) == std::future_status::ready) {
            std::optional<denon::Reading> result;
            try {
                result = pending.get();
            } catch (const std::exception& e) {
                denonView.failed(e.what(), tick);
            }
            if (recorder)
                recorder->append(result, readStarted, tick);
            // The keypad needs only the route. Skip diagnostics between presses.
            if (result)
                denonView.record(std::move(*result), readStarted, tick, !shield);
        }
        if (shield) {
            if (!writeRequest(shield->updateInput(denonView, tick)))
                shield->finish();
            monitor = shield->snapshot(tick);
        } else if (roomWatch)
            pollRoomWatch(tick);
        else if (tvView)
            monitor = tvView->snapshot(denonView, tick, viewer);
        else if (playerView)
            monitor = roomDashboard(denonView, *playerView, playerInput, tick, viewer);
        else
            monitor = denonView.snapshot(tick, viewer);
        if (recorder)
            recorder->label(monitor);
        const bool verifyTap = shield && shield->checkingInput();
        if (pending.valid() || (!verifyTap && !denonView.due(tick)))
            return;
        readStarted = tick;
        pending = std::async(std::launch::async, [reader = &*avr, zone = denonView.detailRequest()] {
            if (zone)
                return reader->readDetails(*zone);
            return denon::Reading{reader->readZone(), {}};
        });
    }

    void retryReads() {
        for (auto& source : endpoint->sources)
            source.entity.retry();
        pollHomeAssistant(now());
    }

    bool hasDial() const { return room || demo || hid || trial || replay; }

    void turn(int steps) {
        rotation = (rotation + steps * 6 % 360 + 360) % 360;
        if (replay) {
            replay->step(steps, now());
            poll();
        } else if (trial) {
            trial->turn(steps, now());
            pollTrial(now());
        } else if (demo)
            demo->turn(steps, now());
        else if (hid)
            hid->turn(steps, now());
        else
            room->turn(steps, now());
    }

    void click(HWND window, int x, int y) {
        SetFocus(window);
        if (hasDial() && onRim(x, y)) {
            dragging = true;
            drag.begin(x, y);
            SetCapture(window);
            return;
        }
        touching = true;
        SetCapture(window);
        handleTap(display.touch(x, y, true));
    }

    void handleTap(const Tap& tap) {
        if (hid)
            return hid->press(tap.key, tap.tool, now());
        if (shield) {
            if (!writeRequest(shield->press(tap.key, tap.tool, now())))
                shield->finish();
            monitor = shield->snapshot(now());
            return;
        }
        if (trial) {
            if (tap.tool == Tool::armStep || (demoZone && tap.key == Key::armStep)) {
                wheel = 0;
                trial->arm(now());
            } else if (tap.tool == Tool::cancelStep || (demoZone && tap.key == Key::cancelStep))
                trial->cancel();
            else if (tap.key == Key::quieter)
                turn(-1);
            return;
        }
        if (!room && !demo) {
            if (endpoint && monitor.retry && tap.tool == Tool::retry)
                retryReads();
            return;
        }
        if (tap.tool == Tool::quieter || tap.tool == Tool::louder)
            return turn(tap.tool == Tool::louder ? 1 : -1);
        if (demo)
            return tapReceiver(tap);
        tapRoom(tap);
    }

    void tapReceiver(const Tap& tap) {
        switch (tap.tool) {
        case Tool::input:
            return demo->cycle(DenonDemo::Setting::input, now());
        case Tool::sound:
            return demo->cycle(DenonDemo::Setting::mode, now());
        case Tool::compression:
            return demo->cycle(DenonDemo::Setting::compression, now());
        case Tool::dynamicVolume:
            return demo->cycle(DenonDemo::Setting::dynamicVolume, now());
        case Tool::remote:
            return demo->remote(now());
        case Tool::loss:
            return demo->toggleLoss();
        case Tool::link:
            return demo->toggleLink(now());
        case Tool::standby:
            return demo->togglePower(now());
        default:
            break;
        }
        switch (tap.key) {
        case Key::quieter:
            return turn(-1);
        case Key::louder:
            return turn(1);
        case Key::mute:
        case Key::screenOff:
        case Key::wake:
            return demo->press(tap.key, now());
        default:
            return;
        }
    }

    void tapRoom(const Tap& tap) {
        switch (tap.tool) {
        case Tool::scrollUp:
            return room->press(Key::scrollUp, now());
        case Tool::scrollDown:
            return room->press(Key::scrollDown, now());
        case Tool::plugTest:
            return room->openPicker();
        case Tool::prevSwitch:
        case Tool::nextSwitch:
            return room->movePicker(tap.tool == Tool::nextSwitch);
        case Tool::closePicker:
            return room->closePicker();
        case Tool::normal:
            return room->applyTest(MockEquipment::PlugTest::normal, now());
        case Tool::slow:
            return room->applyTest(MockEquipment::PlugTest::slow, now());
        case Tool::lost:
            return room->applyTest(MockEquipment::PlugTest::offline, now());
        case Tool::stale:
            return room->applyTest(MockEquipment::PlugTest::stale, now());
        case Tool::stuck:
            return room->applyTest(MockEquipment::PlugTest::stuck, now());
        case Tool::retry:
            return room->retry(now());
        case Tool::motion:
            return room->press(Key::motion, now());
        case Tool::power:
            return room->press(Key::power, now());
        case Tool::dark:
            return room->blank();
        case Tool::advance:
            offset += 14400000;
            return;
        default:
            break;
        }
        if (tap.key == Key::none)
            return;
        const auto when = now();
        for (int i = 0; i < tap.count; ++i)
            room->press(tap.key, when);
    }

    void navigate(WPARAM keyCode, unsigned usage, bool repeated) {
        auto frame = snapshot();
        auto& face = frame.face;
        if (frame.switchPicker) {
            if (keyCode == VK_ESCAPE)
                room->closePicker();
        } else if (face.scrolling() && (keyCode == VK_UP || keyCode == VK_DOWN)) {
            turn(keyCode == VK_UP ? 1 : -1);
        } else if (!repeated) {
            auto key = keyboardNavigation(face, usage);
            if (keyCode == VK_ESCAPE && (face.restore == Restore::confirm || face.view == View::remote))
                key = Key::back;
            if (keyCode == VK_ESCAPE && (face.view == View::browser || face.view == View::switches))
                key = face.menuBindings().back;
            if (shield && key == Key::navBack)
                key = Key::back;
            if (shield && key == Key::navHome)
                key = Key::home;
            if (key != Key::none)
                handleTap({key});
        }
    }

    bool replayKey(WPARAM key) {
        switch (key) {
        case VK_SPACE:
            replay->toggle(now());
            break;
        case VK_LEFT:
            replay->step(-1, now());
            break;
        case VK_RIGHT:
            replay->step(1, now());
            break;
        case VK_HOME:
            replay->restart(now());
            break;
        default:
            return false;
        }
        poll();
        return true;
    }

    // Return true when the window should refresh after a key press.
    bool keyDown(WPARAM key, LPARAM flags) {
        if (!acceptKeyDown(key, flags))
            return false;
        if (const auto usage = navigationUsage(key); usage && (shield || room || hid)) {
            if ((GetKeyState(VK_CONTROL) | GetKeyState(VK_SHIFT) | GetKeyState(VK_MENU) |
                 GetKeyState(VK_LWIN) | GetKeyState(VK_RWIN)) &
                0x8000)
                return false;
            navigate(key, usage, (flags & held) != 0);
            return true;
        }
        if (shield) {
            if (key == VK_SPACE)
                handleTap({Key::play});
            return true;
        }
        if (replay)
            return replayKey(key);
        if (trial) {
            if (key == VK_ESCAPE)
                trial->cancel();
            return true;
        }
        if (endpoint && monitor.retry && key == 'R') {
            retryReads();
            return true;
        }
        if (!room && !demo && !hid)
            return false;
        if (demo && key != VK_UP && key != VK_DOWN) {
            if (key == 'M')
                demo->press(Key::mute, now());
            else if (key == 'W')
                demo->press(Key::power, now());
            else
                return false;
            return true;
        }
        switch (key) {
        case VK_UP:
            turn(1);
            break;
        case VK_DOWN:
            turn(-1);
            break;
        case VK_SPACE:
            handleTap({Key::play});
            break;
        case 'M':
            handleTap({Key::mute});
            break;
        case 'H':
            if (room)
                room->remoteQuieter(now());
            break;
        case 'I':
            if (room)
                room->remoteInput(now());
            break;
        case 'N':
            if (room)
                room->toggleConnection(now());
            break;
        case 'L':
            if (room)
                room->dropLevelReply(now());
            break;
        case 'S':
            handleTap({Key::scenes});
            break;
        case 'W':
            handleTap({Key::power});
            break;
        default:
            return false;
        }
        return true;
    }

    Dashboard snapshot() {
        if (hid)
            return hid->snapshot(now());
        if (demo)
            return demo->snapshot();
        if (room)
            return room->snapshot(now());
        if (trial)
            return trial->snapshot(now(), demoZone.has_value());
        return monitor;
    }

    void paint(HWND window) {
        PAINTSTRUCT ps{};
        HDC hdc = BeginPaint(window, &ps);
        auto frame = snapshot();
        if (demo || trial || shield)
            frame.face.settings.theme = viewer.theme;
        if (!room && !hid)
            frame.face.pages = viewerPages;
        const auto* pixels = display.render(frame, rotation);
        BITMAPINFO bitmap{};
        auto& h = bitmap.bmiHeader;
        h.biSize = sizeof h;
        h.biWidth = width;
        h.biHeight = -height;
        h.biPlanes = 1;
        h.biBitCount = 32;
        h.biCompression = BI_RGB;
        const auto drawn =
            SetDIBitsToDevice(hdc, 0, 0, width, height, 0, 0, 0, height, pixels, &bitmap, DIB_RGB_COLORS);
        if (shield && drawn)
            shield->presented(frame);
        EndPaint(window, &ps);
    }

    void setupRoom(const Json& config, const Launch& launch, const OutputLog& output) {
        const auto mode = launch.mode;
        Room::DisplayWriter writer;
        Room::DefaultsLoader restore;
        if (mode == Mode::demo && launch.config == ConfigSource::localWheel) {
            writer = [](const Settings& settings) { saveDisplaySettings(configPath(), settings); };
            restore = [] { return restoreDefaults(configPath()); };
        }
        auto settings = writer ? localConfig(config, configPath()) : parseConfig(config);
        if (mode == Mode::irPreview) {
            auto browser = std::make_unique<IrBrowser>(IrBrowser::load(launch.irCatalog));
            browser->enableLinking(settings.pages, [this](size_t slot, const ir_button::Button& button) {
                saveHomeButton(configPath(), slot, button);
                room->linkedButton(slot, button);
            });
            room.emplace(std::move(settings), Room::DisplayWriter{}, launch.tvLink, Room::DefaultsLoader{},
                         output);
            room->browseRemotes(std::move(browser));
            return;
        }
        room.emplace(std::move(settings), writer, launch.tvLink, restore, output);
#ifdef PUCK_BEAMHOUND
        if (mode == Mode::irPicker)
            room->browseRemotes(guidedRemotes(launch.irDatabase, launch.irLibrary));
#endif
    }

    void setupReceiver(const Json& config, const Launch& launch, const OutputLog& output) {
        const auto mode = launch.mode;
        if (mode == Mode::tvFeed) {
            tvView.emplace();
        } else if (!launch.discInput.empty()) {
            roomWatch.emplace(launch.playerInput, launch.discInput);
        } else if (mode == Mode::roomFeed) {
            playerInput = launch.playerInput;
            playerView.emplace(launch.player);
        }
        const auto& settings = config.at("denon");
        const auto model = settings.at("model").get<std::string>();
        if (mode == Mode::denonStep) {
            if (model != "AVR-X3900H")
                throw std::invalid_argument("Step trial requires an AVR-X3900H.");
            trial.emplace(launch.startDb, output);
        }
        const int port = settings.value("port", 8080);
        if (port < 1 || port > 65535)
            throw std::invalid_argument("Invalid Denon port.");
        avr.emplace(settings.at("host").get<std::string>(), model, static_cast<unsigned short>(port));
        if (mode == Mode::denonDirect && !launch.denonTrace.empty())
            recorder.emplace(launch.denonTrace);
    }

public:
    int logHeight() const {
        if (!room && !demo && !trial && !hid && !shield)
            return 0;
        RECT desktop{};
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &desktop, 0);
        return std::clamp(int(desktop.bottom - desktop.top) - height - 50, 72, 186);
    }

    App(const Json& config, const Launch& launch) {
        const auto mode = launch.mode;
        auto sink = [this](const std::string& line) { log.append(line); };
        const OutputLog output(sink, mode == Mode::denonStep    ? "LIVE"
                                     : mode == Mode::shieldFeed ? "CLIENT"
                                                                : "SIM");
        if (mode != Mode::demo && mode != Mode::irPreview && mode != Mode::irPicker &&
            mode != Mode::hidDemo) {
            viewer = displayOptions(config);
            const auto& source = config.contains("pages") ? config : factorySettings();
            const auto& scenes = source.contains("scenes") ? source : factorySettings();
            viewerPages = page_config::read(source.at("pages"), sceneIds(scenes.at("scenes"))).bindings;
        }
        if (mode == Mode::shieldDemo || mode == Mode::shieldFeed) {
            shield.emplace(mode == Mode::shieldDemo, launch.playerInput, output);
            if (launch.playerInput.empty()) {
                poll();
                return;
            }
        }
        if (mode == Mode::denonReplay) {
            std::ifstream source(launch.denonTrace);
            replay.emplace(source);
            poll();
            return;
        }
        if (mode == Mode::tvDemo) {
            tvDemo.emplace();
            poll();
            return;
        }
        if (mode == Mode::roomDemo) {
            roomDemo.emplace();
            poll();
            return;
        }
        if (mode == Mode::playerFeed) {
            playerView.emplace(launch.player);
            poll();
            return;
        }
        if (mode == Mode::stepDemo) {
            trial.emplace(launch.startDb, output);
            demoZone = denon::Zone{denon::Power::on, "BD", launch.startDb, false, "Stereo"};
            poll();
            return;
        }
        if (mode == Mode::hidDemo) {
            hid.emplace(output);
            return;
        }
        if (mode == Mode::denonDemo) {
            demo.emplace(output);
            return;
        }
        if (mode == Mode::demo || mode == Mode::irPreview || mode == Mode::irPicker) {
            setupRoom(config, launch, output);
            return;
        }
        if (mode == Mode::denonDirect || mode == Mode::denonStep || mode == Mode::roomFeed ||
            mode == Mode::tvFeed || mode == Mode::shieldFeed) {
            setupReceiver(config, launch, output);
        } else {
            endpoint = parseEndpoint(config.at("home_assistant"));
        }
        poll();
    }

    LRESULT handle(HWND window, UINT message, WPARAM w, LPARAM l) {
        const int x = GET_X_LPARAM(l), y = GET_Y_LPARAM(l);
        switch (message) {
        case WM_CREATE:
            if (auto extra = logHeight())
                log.attach(window, height, width, extra);
            return 0;
        case WM_CTLCOLORSTATIC:
            return reinterpret_cast<LRESULT>(log.colors(reinterpret_cast<HDC>(w), reinterpret_cast<HWND>(l)));
        case WM_COMMAND:
            if (LOWORD(w) == OutputPane::clearId && HIWORD(w) == BN_CLICKED) {
                log.clear();
                SetFocus(window);
            }
            return 0;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        case WM_PAINT:
            paint(window);
            return 0;
        case WM_TIMER:
            if (demo) {
                if (demo->update(now()))
                    InvalidateRect(window, nullptr, FALSE);
                return 0;
            }
            if (!room && !hid)
                poll();
            break;
        case WM_LBUTTONDOWN:
            click(window, x, y);
            break;
        case WM_CAPTURECHANGED:
            if (touching)
                display.cancelTouch();
            touching = dragging = false;
            return 0;
        case WM_LBUTTONUP:
            if (touching) {
                touching = false;
                handleTap(display.touch(x, y, false));
            }
            if (GetCapture() == window)
                ReleaseCapture();
            break;
        case WM_MOUSEMOVE: {
            if (touching) {
                handleTap(display.touch(x, y, true));
                break;
            }
            if (!hasDial() && !shield && !monitor.retry)
                return 0;
            if (!dragging && !display.hover(x, y))
                return 0;
            if (dragging) {
                const auto delta = drag.move(x, y);
                if (delta)
                    turn(delta);
            }
            break;
        }
        case WM_MOUSEWHEEL:
            if (log.contains(x, y))
                return 0;
            if (!hasDial())
                return 0;
            wheel += GET_WHEEL_DELTA_WPARAM(w);
            if (wheel / WHEEL_DELTA)
                turn(wheel / WHEEL_DELTA);
            wheel %= WHEEL_DELTA;
            break;
        case WM_KILLFOCUS:
            if (trial)
                trial->cancel();
            break;
        case WM_KEYDOWN:
            if (!keyDown(w, l))
                return 0;
            break;
        default:
            return DefWindowProcW(window, message, w, l);
        }
        if (room)
            room->update(now());
        if (demo)
            demo->update(now());
        if (hid)
            hid->update(now());
        InvalidateRect(window, nullptr, FALSE);
        return 0;
    }
};

LRESULT CALLBACK procedure(HWND hwnd, UINT message, WPARAM w, LPARAM l) {
    if (message == WM_NCCREATE) {
        const auto* create = reinterpret_cast<CREATESTRUCTW*>(l);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(create->lpCreateParams));
    }
    auto* app = reinterpret_cast<App*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    return app ? app->handle(hwnd, message, w, l) : DefWindowProcW(hwnd, message, w, l);
}
} // namespace

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR, int show) {
    try {
        const auto launch = launchOptions();
        App app(readConfig(launch), launch);
        WNDCLASSW cls{};
        cls.hInstance = instance;
        cls.lpfnWndProc = procedure;
        cls.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        cls.lpszClassName = L"PuckSimulator";
        RegisterClassW(&cls);
        constexpr DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        RECT bounds{0, 0, sim::width, sim::height + app.logHeight()};
        AdjustWindowRect(&bounds, style, FALSE);
        const auto title = std::wstring(L"Waveshare P4  |  ") + launch.title;
        HWND window = CreateWindowW(cls.lpszClassName, title.c_str(), style, CW_USEDEFAULT, CW_USEDEFAULT,
                                    bounds.right - bounds.left, bounds.bottom - bounds.top, nullptr, nullptr,
                                    instance, &app);
        if (!window)
            throw std::runtime_error("Unable to create simulator window.");
        SetTimer(window, 1, launch.intervalMs, nullptr);
        ShowWindow(window, show);
        MSG msg;
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    } catch (const std::exception& error) {
        MessageBoxA(nullptr, error.what(), "Puck simulator", MB_OK | MB_ICONERROR);
        return 1;
    }
    return 0;
}
