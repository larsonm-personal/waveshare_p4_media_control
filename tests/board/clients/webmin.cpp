#include "console.h"
#include "browser.h"
#include "equipment/ha_fixture.h"
#include "peripherals/station.h"
#include "peripherals/mdns_lan.h"
#include "webmin/server.h"
#include <display/dial_vectors.h>
#include <esp_timer.h>
#include <cstdio>
#include <cstring>

namespace ota_trial {
using namespace maintenance;
namespace {
lan::Client client;
// Virtual PC file commands use a four-letter verb and an optional draft prefix.
const char* settingsAction(const char* line) {
    if (!std::strncmp(line, "draft ", 6))
        line += 6;
    if (!std::strncmp(line, "view ", 5))
        return "display";
    if (!std::strncmp(line, "bind ", 5))
        return "pages";
    if (!std::strncmp(line, "tile ", 5))
        return "scenes";
    if (!std::strncmp(line, "room ", 5))
        return "room";
    if (!std::strncmp(line, "link ", 5))
        return "ha";
    return nullptr;
}

Screen openBrowser() {
    webmin::loginStatus = 0;
    lan::forgetClient();
    if (!lan::open(update_view::style.css()))
        return Screen::failed;
    const auto peer = lan::peerFingerprint();
    std::printf("OTA HTTPS certificate %s\n", peer.empty() ? "unavailable" : peer.c_str());
    return Screen::login;
}

Screen login() {
    const auto status = lan::signIn(client, pc);
    webmin::loginStatus = status;
    if (status == 200)
        return Screen::armed;
    if (status == 401 || status == 403 || status == 429)
        return Screen::login;
    job.fail("Sign-in failed");
    return Screen::failed;
}

Screen edit() {
    const auto status = lan::sendSettings(pc);
    if ((status == 200 || status == 422) && !job.cancel && webmin::portal.connected() &&
        webmin::portal.remaining())
        return Screen::armed;
    return webmin::finishEdit();
}
} // namespace

void lanAction(sim::DemoDial& room, update_view::Action action) {
    using namespace update_view;
    if (action == Lan && enter(Path::lan, webmin::close)) {
        pc = {};
        station::reconnect(room, esp_timer_get_time() / 1000);
        maintenance::start(Screen::opening, openBrowser);
    } else if (action == Cancel) {
        maintenance::start(Screen::closing, [] { return Screen::menu; });
    } else if (screen == Screen::armed && owns(Path::lan)) {
        webmin::display.control = action == Control;
        webmin::portal.publish(puck::liveVectors(room.face), webmin::display.control, true);
        maintenance::start(Screen::live, [] {
            lan::follow();
            job.cancel = true;
            return Screen::room;
        });
    }
}

bool browserCommand(Screen shown, const char* line) {
    if (!std::strcmp(line, "lastseconds")) {
        webmin::portal.lastSeconds();
    } else if (shown == Screen::login && !std::strncmp(line, "login ", 6)) {
        const char* who = line + 6;
        if (!std::strcmp(who, "pc"))
            client = lan::Client::admin;
        else if (!std::strcmp(who, "typed"))
            client = lan::Client::typed;
        else if (!std::strcmp(who, "webtest"))
            client = lan::Client::webTest;
        else if (!std::strcmp(who, "wrong"))
            client = lan::Client::wrongPassword;
        else if (!std::strcmp(who, "guest4"))
            client = lan::Client::guest4;
        else if (!std::strcmp(who, "guest6"))
            client = lan::Client::guest6;
        else if (!std::strcmp(who, "mapped"))
            client = lan::Client::mappedGuest;
        else
            return false;

        start(Screen::signingIn, login);
    } else if (shown == Screen::armed && !std::strcmp(line, "denyha")) {
        lan::ha_fixture::revoke();
        std::puts("OTA test account revoked");
    } else if (shown == Screen::armed &&
               (!std::strcmp(line, "dial") || !std::strcmp(line, "display") || !std::strcmp(line, "pages") ||
                !std::strcmp(line, "scenes") || !std::strcmp(line, "room") || !std::strcmp(line, "ha") ||
                !std::strcmp(line, "ha-check") || !std::strncmp(line, "ha-search", 9))) {
        pc.changed = line;
        if (pc.changed.starts_with("ha-search")) {
            const auto mode = pc.changed.size() > 10 ? pc.changed.substr(10) : "one";
            pc.changed = "ha-search";
            if (!lan::prepareDiscovery(mode))
                std::puts("OTA mDNS interface unavailable");
        }

        start(Screen::loadingSettings, [] {
            if (lan::readSettings(pc))
                return Screen::armed;
            job.fail(pc.problem);
            return Screen::failed;
        });
    } else if (const auto* section = settingsAction(line); section && shown == Screen::armed) {
        pc.preview = line[0] == 'd';
        const auto* action = line + (pc.preview ? 6 : 0);
        pc.changed = section;
        pc.selectFile(action + 5);

        start(Screen::checkingSettings, edit);
    } else
        return false;
    return true;
}
} // namespace ota_trial
