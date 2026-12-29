#include "room/app.h"
#include "room.h"
#include "wake.h"
#include "remote_drawing.h"
#include <remote_store.h>
#include <nvs_flash.h>
#include <lwip/sockets.h>
#include <cstdio>
#include <cstring>
#include <esp_random.h>

#ifdef PUCK_CHECK_ADAPTERS
int checkReceiverAdapter();
#endif
namespace live_room {
#ifdef PUCK_TIMING
namespace timing {
void watch(lv_display_t* display);
}
#endif
namespace {
constexpr uint32_t sampleMs = 8;
constexpr uint32_t frameMs = 16;

void contact(lv_event_code_t code) {
    if (code == LV_EVENT_PRESSED)
        ++wake::browserEpoch;
    timing::mark(code == LV_EVENT_PRESSED      ? "down"
                 : code == LV_EVENT_RELEASED   ? "up"
                 : code == LV_EVENT_PRESS_LOST ? "lost"
                                               : "move");
    wake::fromDisplay();
}
} // namespace
bool Room::local(const std::string& address) const {
    std::lock_guard guard(leaseLock);
    const auto& station = settings.media.station;
    local_admin::IPv4 ip{};
    if (address.find('\0') != address.npos || inet_pton(AF_INET, address.c_str(), ip.data()) != 1 ||
        ip == station.address || !station.lan(station.ssid).allows(ip))
        return false;
    uint32_t mask{}, value{};
    std::memcpy(&mask, station.mask.data(), sizeof(mask));
    std::memcpy(&value, ip.data(), sizeof(value));
    return (value & ~mask) != 0 && (value & ~mask) != ~mask;
}
// The caller may pass attempt->device. Cancellation below destroys it.
// cppcheck-suppress passedByValue
void Room::bind(std::string name) {
    if (attempt && !attempt->complete && attempt->device == name)
        cancelAttempt();
    ++editorGeneration;
    if (name == "home_assistant" && dial)
        dial->observeSwitches({}, 0, nowMs());
    if (name == "denon" && dial) {
        dial->cancelLevel(nowMs());
        pending.erase("level_result");
        levelEvidence = {};
    }
    if (name == "denon" && capture.active())
        capture.finish();
    if (name == "shield")
        shieldPrompt = false;
    auto& device = devices.at(name);
    auto config = name == "home_assistant" ? assistantConfig() : settings.saved.get(name.c_str());
    if (!config.empty() && config.contains("host") && !local(config.at("host").get<std::string>()))
        config.clear();
    device.config = std::move(config);
    device.worker.configure(watch ? device.config : Json::object());
    device.sample = {};
}
void Room::setup() {
    auto& disk = settings.media;
    auto& store = settings.saved;
    if (store.get("webmin").empty() && !disk.station.ssid.empty() &&
        !store.generateLogin(disk.station.ssid, disk.random))
        throw std::runtime_error("Cannot provision Webmin");
    const auto allowed = store.get("webmin").value("wifi_ssid", "");
    if (!disk.station.lan(allowed).prefix) {
        network = {{"hint", "Connect to the configured Wi-Fi"}};
        return;
    }
    if (devices.empty()) {
        devices["discovery"].worker.start(
            "Discover", discoveryDriver([this](const std::string& ip) { return local(ip); }));
        devices["denon"].worker.start("Denon", receiverDriver());
        devices["shield"].worker.start("Shield", shieldDriver());
        devices["tv"].worker.start("LG", televisionDriver());
        for (const auto& item : devices)
            bind(item.first);
        startAssistant();
    } else {
        for (const auto& item : devices)
            bind(item.first);
    }
    char ip[INET_ADDRSTRLEN]{};
    inet_ntop(AF_INET, disk.station.address.data(), ip, sizeof(ip));
    network = {{"ip", ip}, {"ssid", disk.station.ssid}};
    if (disk.bars >= 0)
        network["bars"] = disk.bars;
}
void Room::start(lv_display_t* display) {
#ifdef PUCK_CHECK_ADAPTERS
    if (checkReceiverAdapter())
        throw std::runtime_error("Receiver adapter self-test failed");
#endif
    if (!settings.open())
        throw std::runtime_error("Cannot load settings");
    const bool firstLogin = settings.saved.get("webmin").empty();
    {
        DisplayLock lock;
        auto* screen = lv_display_get_screen_active(display);
        lv_obj_set_style_bg_color(screen, lv_color_black(), 0);
        password.attach(display);
        dial = std::make_unique<Dial>(screen, loadDrawing);
        capture.attach(*dial);
#ifdef PUCK_TIMING
        timing::watch(display);
#endif
        dial->onContact(contact);
        for (auto* pointer = lv_indev_get_next(nullptr); pointer; pointer = lv_indev_get_next(pointer)) {
            if (lv_indev_get_type(pointer) != LV_INDEV_TYPE_POINTER ||
                lv_indev_get_display(pointer) != display)
                continue;
            if (auto* timer = lv_indev_get_read_timer(pointer))
                lv_timer_set_period(timer, sampleMs);
        }
        refreshTimer = lv_display_get_refr_timer(display);
        if (refreshTimer)
            lv_timer_set_period(refreshTimer, frameMs);
    }
    // USB enrollment can start immediately. Its approval belongs to the dial.
    setup();
    version = esp_random();
    observe(nowMs());
    configure();
    std::lock_guard guard(owner);
    serveBrowser(firstLogin);
#ifdef PUCK_BOARD_RELEASE
    mountBoard(display);
#endif
}
void Room::serveBrowser(bool firstLogin) {
    if (!network.contains("ip")) {
        record("Webmin unavailable. Connect to the configured Wi-Fi.");
        return;
    }
    if (web.start(settings.saved, settings.media.station,
                  [this](const auto& browser, const auto& name, const auto& form, bool post) {
                      return api(browser, name, form, post);
                  })) {
        network["webmin"] = web.url();
        advance(firstLogin ? Json{{"page", "network"}} : Json::object());
        Media::sync();
        std::puts("Webmin ready");
    } else
        record("Webmin unavailable. Check network settings.");
}
void Room::configure() {
    ++controlGeneration;
    ++editorGeneration;
    advance({{"wheel", settings.wheel}, {"readings", readings}});
}
void serve(lv_display_t* display) {
    ESP_ERROR_CHECK(nvs_flash_init());
    static Room room;
    try {
        room.start(display);
    } catch (const std::exception&) {
        std::puts("Room startup failed. Check the installed settings.");
        return;
    }
    while (true) {
#ifdef PUCK_BOARD_RELEASE
        room.pollBoard();
#endif
        wake::wait(room.tick());
    }
}
} // namespace live_room
