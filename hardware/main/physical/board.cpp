#include "room/room.h"
#include "room/wake.h"
#include "knob.h"
#include "settings/account.h"
#include "updates/signed_app.h"
#include "updates/panel.h"
#include "usb/volume.h"
#include "usb/files.h"
#include "usb/handsets.h"
#include <settings.h>
#include <remote_store.h>
#include <bootloader_random.h>
#include <esp_random.h>
#include <esp_wifi.h>
#include <esp_event.h>
#include <esp_netif.h>
#include <knob_wireless.h>
#include <mbedtls/platform_util.h>
#include <lwip/sockets.h>
#include <atomic>
#include <cstring>
#include <ff.h>

namespace {
using namespace live_room;
std::string configured;
std::atomic<bool> disconnected = false;
bool radio = false;
Time retry{};
unsigned retries{};

bool startStation(wifi_config_t& wifi) {
    if (knob_wireless_init() != ESP_OK || esp_netif_init() != ESP_OK ||
        esp_event_loop_create_default() != ESP_OK || !esp_netif_create_default_wifi_sta())
        return false;
    wifi_init_config_t config = WIFI_INIT_CONFIG_DEFAULT();
    auto lostWifi = [](void*, esp_event_base_t, int32_t, void*) {
        disconnected = true;
        wake::signal();
    };
    // Never let the radio save a second plaintext copy of the Wi-Fi password.
    config.nvs_enable = 0;
    return esp_wifi_init(&config) == ESP_OK &&
           esp_event_handler_register(WIFI_EVENT, WIFI_EVENT_STA_DISCONNECTED, lostWifi, nullptr) == ESP_OK &&
           esp_wifi_set_storage(WIFI_STORAGE_RAM) == ESP_OK && esp_wifi_set_mode(WIFI_MODE_STA) == ESP_OK &&
           esp_wifi_set_config(WIFI_IF_STA, &wifi) == ESP_OK && esp_wifi_start() == ESP_OK;
}

bool onStation(const std::string& host) {
    const auto station = local_admin::wifiStation();
    local_admin::IPv4 ip{};
    return inet_pton(AF_INET, host.c_str(), ip.data()) == 1 && station.address != ip &&
           station.lan(configured).allows(ip);
}
void loadHandsets(Files& files) {
    using namespace maintenance::drive;
    Volume volume;
    // Wear levelling writes to flash even if the FAT mount fails. Give
    // the first mount a chance to provision a completely erased partition.
    if (!volume.mount(true))
        return;
    const auto rootPath = fatPath(volume.handle, "remotes");
    FF_DIR dir{};
    if (f_opendir(&dir, rootPath.c_str()) != FR_OK)
        return;
    FILINFO item{};
    while (files.size() < 64 && f_readdir(&dir, &item) == FR_OK && *item.fname) {
        if (!(item.fattrib & AM_DIR))
            continue;
        const std::string base = "remotes/" + std::string(item.fname) + "/";
        for (const char* file : {"profile.jsonc", "face.svg"}) {
            const auto name = base + file;
            std::string bytes;
            if (readText(fatPath(volume.handle, name.c_str()), bytes,
                         *file == 'p' ? remote_store::maxMap : remote_store::maxSvg))
                files.emplace(name, std::move(bytes));
        }
    }
    f_closedir(&dir);
}
} // namespace

namespace maintenance::account {
ha_enrollment::Enrollment session([](const std::string& host,
                                     const char* token) { return ha_enrollment::discover(host, token); },
                                  onStation);
} // namespace maintenance::account

namespace live_room {
bool Media::mount() {
    reviewOnEject = true;
    // This board has no on-chip radio. Reserve the SAR entropy source
    // while the application uses IDF's RNG. There is no SAR ADC client.
    bootloader_random_enable();
    esp_fill_random(random.data(), random.size());
    loadHandsets(files);
    wifi_config_t wifi{};
    if (wifi_settings::Settings::load(wifi) == wifi_settings::Status::ready) {
        const auto* ssid = reinterpret_cast<const char*>(wifi.sta.ssid);
        configured.assign(ssid, strnlen(ssid, sizeof(wifi.sta.ssid)));
        radio = startStation(wifi);
        if (radio)
            disconnected = true;
        wake::signal();
    }
    mbedtls_platform_zeroize(&wifi, sizeof(wifi));
    // The local UI and USB setup stay available even without a radio.
    return true;
}
bool Media::publish(const Files& changes) {
    // The maintenance panel exports the current wheel to FAT at handoff.
    // It owns the physical volume until eject and on-puck review.
    for (const auto& [path, bytes] : changes)
        files[path] = bytes;
    return true;
}
void Media::sync() {} // NVS and the handset partition are already persistent.

void Room::mountBoard(lv_display_t* display) {
    DisplayLock lock;
    signed_app::watchBoot(display, settings.store().valid());
    auto defaults = wheel_files::dial(settings.wheel);
    maintenance::panel::Hooks hooks{};
    hooks.showAtBoot = configured.empty();
    maintenance::panel::mount(display, settings.store(), defaults.settings.theme, hooks);
}
bool Room::maintenanceInput() {
    DisplayLock lock;
    if (knob::takePowerPress() && !maintenance::panel::active()) {
        password.update({}, settings.saved, nowMs());
        maintenance::panel::open();
    }
    if (!maintenance::panel::active())
        return false;
    maintenance::panel::turn(knob::takeSteps());
    return true;
}

void Room::pollBoard() {
    const auto now = nowMs();
    if (!radio || (now < nextNetworkCheck && !disconnected))
        return;
    nextNetworkCheck = now + 2000;
    auto& disk = settings.media;
    const bool lostWifi = disconnected.exchange(false);
    int signal = 0;
    auto station = lostWifi ? local_admin::Station{} : local_admin::wifiStation(&signal);
    if (!station.lan(configured).prefix)
        station = {};
    if (station.ssid.empty()) {
        if (lostWifi && !retry)
            retry = now + 1000;
        if (retry && now >= retry) {
            retry = 0;
            if (++retries <= 5 && esp_wifi_connect() != ESP_OK)
                retry = now + 3000;
        }
    } else {
        retries = 0;
        retry = 0;
    }
    const int bars =
        station.ssid.empty() ? -1 : (signal >= -85) + (signal >= -75) + (signal >= -65) + (signal >= -55);
    if (station == disk.station) {
        if (bars != disk.bars) {
            std::lock_guard guard(owner);
            disk.bars = bars;
            network["bars"] = bars;
            pending["network"] = network;
        }
        return;
    }
    // Stop outside the room lock. A handler already in flight can finish.
    web.stop();
    std::lock_guard guard(owner);
    endSetup();
    cancelAttempt();
    candidates.clear();
    pending.erase("pairing");
    capture.discard();
    controlBrowser.clear();
    ++wake::browserEpoch;
    {
        std::lock_guard lease(leaseLock);
        disk.station = std::move(station);
        disk.bars = bars;
    }
    if (disk.station.ssid.empty()) {
        for (auto& [name, device] : devices) {
            device.worker.configure(Json::object());
            device.sample = {};
            device.config.clear();
        }
        enrollment.reset();
        sceneBusy = false;
        network = {{"hint", "Waiting for Wi-Fi"}};
    } else {
        // Only a physically approved Wi-Fi edit can change this allowlist.
        auto login = settings.saved.get("webmin");
        const bool first = login.empty();
        if (!first && login.value("wifi_ssid", "") != configured && !settings.saved.allowNetwork(configured))
            return;
        setup();
        serveBrowser(first);
    }
    observe(now);
    pending["readings"] = readings;
}
} // namespace live_room
