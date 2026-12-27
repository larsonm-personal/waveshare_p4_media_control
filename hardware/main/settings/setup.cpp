#include "setup.h"
#include "updates/update_view.h"
#include <entry.h>
#include <mbedtls/platform_util.h>
#include <cstdio>
#include <cstring>

namespace maintenance::setup {
namespace {
wifi_settings::Settings proposal;
std::string active;
auto status = wifi_settings::Status::missing;

void networkName(const char* name, int y, unsigned color) {
    auto* label = update_view::line(name, y, update_view::labelFont(), color);
    lv_obj_set_width(label, 395);
    lv_obj_set_style_text_align(label, LV_TEXT_ALIGN_CENTER, 0);
    lv_label_set_long_mode(label, LV_LABEL_LONG_MODE_SCROLL_CIRCULAR);
}
} // namespace

void restore() {
    wifi_config_t station{};
    status = wifi_settings::Settings::load(station);
    const auto* ssid = reinterpret_cast<const char*>(station.sta.ssid);
    active.assign(ssid, strnlen(ssid, sizeof(station.sta.ssid)));
    mbedtls_platform_zeroize(&station, sizeof(station));
    std::printf("OTA WiFi %s\n", status == wifi_settings::Status::ready     ? "restored"
                                 : status == wifi_settings::Status::missing ? "unconfigured"
                                                                            : "invalid");
}

const std::string& network() {
    return active;
}
bool configured() {
    return status != wifi_settings::Status::missing;
}

bool readEntry(Progress& t, const char* path) {
    if (const auto* error = wifi_settings::resetEntry(path, &proposal))
        return t.fail(error);
    if (pending())
        std::printf("OTA WiFi review %s\n", proposal.encryptedInput() ? "sealed" : "plain");
    return true;
}

bool pending() {
    return !proposal.ssid().empty();
}

bool save(Progress& t) {
    const bool ok = proposal.save();
    proposal.clear();
    if (!ok)
        return t.fail("Cannot save Wi-Fi");
    restore();
    if (status != wifi_settings::Status::ready)
        return t.fail("Cannot reload Wi-Fi");
    std::printf("OTA WiFi saved sealed:v1\n");
    return true;
}

void discard() {
    proposal.clear();
}

void review() {
    using namespace update_view;
    line("Wi-Fi setup", 70, &lv_font_montserrat_28);
    line("Current network", 116, &lv_font_montserrat_16, style.dial.secondary);
    networkName(active.empty() ? "None saved" : active.c_str(), 146, style.dial.text);
    line("Proposed network", 193, &lv_font_montserrat_16, style.dial.secondary);
    networkName(proposal.ssid().data(), 225, style.dial.accent);
    line(proposal.encryptedInput() ? "Device password verified" : "Password will be encrypted", 267,
         labelFont());
#ifdef PUCK_OTA_DEMO
    line("Connection simulated", 294, &lv_font_montserrat_16, style.dial.secondary);
#endif
    buttons(layout::wifi);
}
} // namespace maintenance::setup
