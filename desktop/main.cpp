#include "display.h"
#include "observe.h"
#include "room.h"
#include "denon_view.h"
#include "denon_demo.h"
#include <denon/windows.h>
#include <windows.h>
#include <windowsx.h>
#include <filesystem>
#include <fstream>
#include <future>
#include <optional>
#include <nlohmann/json.hpp>

namespace {
using namespace sim;
using namespace puck;
enum class Mode { demo, ha, denonDirect, denonDemo };
using namespace std::chrono_literals;

// WM_KEYDOWN bit 30 is set when the key was already down.
constexpr LPARAM held = 1L << 30;
constexpr bool acceptKeyDown(WPARAM key, LPARAM flags) {
    return !(flags & held) || key == VK_UP || key == VK_DOWN;
}
static_assert(acceptKeyDown('M',0) && !acceptKeyDown('M',held) && !acceptKeyDown(VK_SPACE,held));
static_assert(acceptKeyDown(VK_UP,held) && acceptKeyDown(VK_DOWN,held));

Json readConfig(bool observe) {
    wchar_t path[MAX_PATH];
    const auto count = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!count || count >= MAX_PATH) throw std::runtime_error("Cannot locate executable.");
    // A packaged build may keep config next to the executable. In a checkout
    // the executable lives under build/Release, regardless of the working directory.
    auto root = std::filesystem::path(path).parent_path();
    if (!std::filesystem::exists(root / "config.example.json"))
        root = root.parent_path().parent_path();
    if (!std::filesystem::exists(root / "config.example.json"))
        throw std::runtime_error("Cannot locate config.example.json.");
    const auto local = root / "config.local.json";
    if (observe && !std::filesystem::exists(local))
        throw std::runtime_error("Copy config.example.json to config.local.json and configure the selected connection first.");
    std::ifstream file(std::filesystem::exists(local) ? local : root / "config.example.json");
    if (!file) throw std::runtime_error("Could not open the config in the repository root.");
    return Json::parse(file);
}

class App {
    Display display;
    std::optional<Room> room;
    std::optional<DenonDemo> demo;
    std::optional<denon::WindowsReceiver> avr;
    std::optional<Endpoint> endpoint;
    DenonMonitor denonView;
    std::future<denon::Reading> pending;
    std::future<ha::Reply> haRead;
    size_t haIndex = 0;
    Dashboard monitor;
    const Millis started = GetTickCount64();
    Millis offset = 0;
    Tool hover = Tool::none;
    Drag drag;
    bool dragging = false;
    int rotation = 0, wheel = 0;
    Millis now() const { return GetTickCount64() - started + offset; }

    // Age a read from dispatch, including time spent waiting for a response.
    Millis readStarted = 0;

    void pollHomeAssistant(Millis tick) {
        auto& ep = *endpoint;
        if (haRead.valid() && haRead.wait_for(0s) == std::future_status::ready)
            ep.sources[haIndex].entity.record(haRead.get(), readStarted, tick);

        // Repaint from current readings even while another request is in flight.
        monitor = observed(ep, tick);
        if (haRead.valid()) return;
        if (auto next = ep.next(tick)) {
            haIndex = *next;
            readStarted = tick;
            haRead = std::async(std::launch::async, fetch, ep.server, ep.sources[haIndex].entity.id);
        }
    }

    void poll() {
        const Millis tick = now();
        if (endpoint) {
            pollHomeAssistant(tick);
            return;
        }
        if (pending.valid() && pending.wait_for(0s) == std::future_status::ready) {
            try {
                denonView.record(pending.get(), readStarted, tick);
            } catch (const std::exception& e) {
                denonView.failed(e.what(), tick);
            }
        }
        monitor = denonView.snapshot(tick);
        if (pending.valid() || !denonView.due(tick)) return;
        readStarted = tick;
        pending = std::async(std::launch::async, [reader = &*avr, zone = denonView.detailRequest()] {
            if (zone) return reader->readDetails(*zone);
            return denon::Reading{reader->readZone(), {}};
        });
    }

    void retryReads() {
        for (auto& source : endpoint->sources) source.entity.retry();
        pollHomeAssistant(now());
    }

    void turn(int steps) {
        rotation = (rotation + steps*6 % 360 + 360) % 360;
        if (demo) demo->turn(steps,now());
        else room->turn(steps,now());
    }

    void click(HWND window, int x, int y) {
        if (onRim(x,y)) {
            dragging = true;
            drag.begin(x,y);
            SetCapture(window);
            return;
        }
        switch (toolAt(x,y,demo.has_value())) {
        case Tool::quieter: turn(-1); return;
        case Tool::louder: turn(1); return;
        case Tool::input: demo->cycle(DenonDemo::Setting::input,now()); return;
        case Tool::sound: demo->cycle(DenonDemo::Setting::mode,now()); return;
        case Tool::compression: demo->cycle(DenonDemo::Setting::compression,now()); return;
        case Tool::dynamicVolume: demo->cycle(DenonDemo::Setting::dynamicVolume,now()); return;
        case Tool::remote: demo->remote(now()); return;
        case Tool::loss: demo->toggleLoss(); return;
        case Tool::link: demo->toggleLink(now()); return;
        case Tool::standby: demo->togglePower(now()); return;
        case Tool::plugTest: room->cyclePlug(now()); return;
        case Tool::retry: room->retry(now()); return;
        case Tool::motion: room->press(Key::motion,now()); return;
        case Tool::power: room->press(Key::power,now()); return;
        case Tool::dark: room->blank(); return;
        case Tool::advance: offset += 14400000; return;
        default: break;
        }
        const int dx = x-cx, dy = y-cy;
        if (dx*dx+dy*dy >= radius*radius) return;
        const auto tick = now();
        const auto frame = demo ? demo->snapshot() : room->snapshot(tick);
        const auto key = hit(dx+radius,dy+radius,frame.face);
        if (demo) {
            switch (key) {
            case Key::previous: turn(-1); break;
            case Key::next: turn(1); break;
            case Key::mute: demo->mute(now()); break;
            default: break;
            }
        } else {
            room->press(key,tick);
        }
    }

    void paint(HWND window) {
        PAINTSTRUCT ps{};
        HDC hdc = BeginPaint(window, &ps);
        const auto frame = demo ? demo->snapshot() : room ? room->snapshot(now()) : monitor;
        const auto* pixels = display.render(frame,rotation,hover);
        BITMAPINFO bitmap{};
        auto& h = bitmap.bmiHeader;
        h.biSize = sizeof h;
        h.biWidth = width;
        h.biHeight = -height;
        h.biPlanes = 1;
        h.biBitCount = 32;
        h.biCompression = BI_RGB;
        SetDIBitsToDevice(hdc,0,0,width,height,0,0,0,height,pixels,&bitmap,DIB_RGB_COLORS);
        EndPaint(window, &ps);
    }

public:
    App(const Json& config, Mode mode) {
        if (mode == Mode::denonDemo) {
            demo.emplace();
            return;
        }
        if (mode == Mode::demo) {
            room.emplace(parseConfig(config));
            return;
        }
        if (mode == Mode::denonDirect) {
            const auto& settings = config.at("denon");
            avr.emplace(settings.at("host").get<std::string>(), settings.at("model").get<std::string>());
        } else {
            endpoint = parseEndpoint(config.at("home_assistant"));
        }
        poll();
    }

    LRESULT handle(HWND window, UINT message, WPARAM w, LPARAM l) {
        const int x = GET_X_LPARAM(l), y = GET_Y_LPARAM(l);
        switch (message) {
        case WM_DESTROY: PostQuitMessage(0); return 0;
        case WM_PAINT: paint(window); return 0;
        case WM_TIMER:
            if (demo) {
                if (demo->update(now())) InvalidateRect(window,nullptr,FALSE);
                return 0;
            }
            if (!room) poll();
            break;
        case WM_LBUTTONDOWN:
            if (room || demo) click(window,x,y);
            else if (endpoint && monitor.retry && toolAt(x,y) == Tool::retry) retryReads();
            break;
        case WM_CAPTURECHANGED: dragging = false; return 0;
        case WM_LBUTTONUP:
            if (dragging) ReleaseCapture();
            return 0;
        case WM_MOUSEMOVE: {
            if (!room && !demo && !monitor.retry) return 0;
            const Tool next = toolAt(x,y,demo.has_value());
            if (!dragging && next == hover) return 0;
            hover = next;
            if (dragging) {
                const auto delta = drag.move(x,y);
                if (delta) turn(delta);
            }
            break;
        }
        case WM_MOUSEWHEEL:
            if (!room && !demo) return 0;
            wheel += GET_WHEEL_DELTA_WPARAM(w);
            if (wheel / WHEEL_DELTA) turn(wheel / WHEEL_DELTA);
            wheel %= WHEEL_DELTA;
            break;
        case WM_KEYDOWN:
            if (!acceptKeyDown(w,l)) return 0;
            if (endpoint && monitor.retry && w == 'R') {
                retryReads();
                break;
            }
            if (!room && !demo) return 0;
            if (demo && w != VK_UP && w != VK_DOWN) {
                if (w == 'M') demo->mute(now());
                else return 0;
                break;
            }
            switch (w) {
            case VK_UP: turn(1); break;
            case VK_DOWN: turn(-1); break;
            case VK_LEFT: room->press(Key::previous,now()); break;
            case VK_RIGHT: room->press(Key::next,now()); break;
            case VK_SPACE: room->press(Key::play,now()); break;
            case 'M': room->press(Key::mute,now()); break;
            case 'S': room->press(Key::scenes,now()); break;
            case 'W': room->press(Key::power,now()); break;
            default: return 0;
            }
            break;
        default: return DefWindowProcW(window,message,w,l);
        }
        if (room) room->update(now());
        if (demo) demo->update(now());
        InvalidateRect(window,nullptr,FALSE);
        return 0;
    }
};

LRESULT CALLBACK procedure(HWND hwnd, UINT message, WPARAM w, LPARAM l) {
    if (message == WM_NCCREATE) {
        const auto* create = reinterpret_cast<CREATESTRUCTW*>(l);
        SetWindowLongPtrW(hwnd,GWLP_USERDATA,reinterpret_cast<LONG_PTR>(create->lpCreateParams));
    }
    auto* app = reinterpret_cast<App*>(GetWindowLongPtrW(hwnd,GWLP_USERDATA));
    return app ? app->handle(hwnd,message,w,l) : DefWindowProcW(hwnd,message,w,l);
}
} // namespace

int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR args,int show) {
    try {
        const std::wstring option(args);
        Mode mode = Mode::demo;
        if (option == L"--observe") mode = Mode::ha;
        else if (option == L"--denon") mode = Mode::denonDirect;
        else if (option == L"--denon-demo") mode = Mode::denonDemo;
        else if (!option.empty()) throw std::runtime_error("Expected --observe, --denon, --denon-demo or no option.");
        App app(mode == Mode::denonDemo ? Json{} : readConfig(mode != Mode::demo), mode);
        WNDCLASSW cls{};
        cls.hInstance = instance;
        cls.lpfnWndProc = procedure;
        cls.hCursor = LoadCursorW(nullptr,IDC_ARROW);
        cls.lpszClassName = L"PuckSimulator";
        RegisterClassW(&cls);
        constexpr DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        RECT bounds{0,0,sim::width,sim::height};
        AdjustWindowRect(&bounds,style,FALSE);
        HWND window = CreateWindowW(cls.lpszClassName,L"Waveshare P4  |  Media puck",style,
            CW_USEDEFAULT,CW_USEDEFAULT,bounds.right-bounds.left,bounds.bottom-bounds.top,
            nullptr,nullptr,instance,&app);
        if (!window) throw std::runtime_error("Unable to create simulator window.");
        const UINT interval = mode == Mode::denonDemo ? 25 : mode == Mode::ha ? 500 : 125;
        SetTimer(window,1,interval,nullptr);
        ShowWindow(window,show);
        MSG msg;
        while (GetMessageW(&msg,nullptr,0,0) > 0) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    } catch (const std::exception& error) {
        MessageBoxA(nullptr,error.what(),"Puck simulator",MB_OK | MB_ICONERROR);
        return 1;
    }
    return 0;
}
