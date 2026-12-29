#include "server.h"
#include <home/buttons.h>
#include "settings/account.h"
#include "home_assistant.h"
#include "settings/import.h"
#include "storage/wheel_store.h"
#include "usb/volume.h"
#include <display/dial_vectors.h>
#include <knob_board.h>
#include <nlohmann/json.hpp>
#include <esp_heap_caps.h>
#include <cstdio>
#include <memory>
#include <charconv>
#include <face.h>

namespace maintenance::webmin {
local_admin::Portal portal;
Display display;
namespace {
bool listening;
struct DisplayLock {
    DisplayLock() { knob_board_display_lock(-1); }
    ~DisplayLock() { knob_board_display_unlock(); }
};

// One complete gesture per request. A browser cannot send a key or a release later.
int input(void* user, std::string_view version, std::string_view command, std::string& nextTag) {
    auto& t = *static_cast<Display*>(user);
    DisplayLock lock;
    if (!t.control || job.cancel || !portal.remaining() || !portal.connected())
        return 403;
    if (t.view->touching() || version != portal.inputTag())
        return 409;
    if (command.starts_with("turn ")) {
        command.remove_prefix(5);
        int steps = 0;
        const auto end = command.data() + command.size();
        const auto result = std::from_chars(command.data(), end, steps);
        if (result.ec != std::errc{} || result.ptr != end || !steps || steps < -6 || steps > 6)
            return 400;
        t.rotate(steps);
        // Capture the resulting version before another local gesture can intervene.
        nextTag = portal.inputTag();
        return 204;
    }
    if (!command.starts_with("touch "))
        return 400;
    command.remove_prefix(6);
    int p[4];
    for (int i = 0; i < 4; ++i) {
        const auto result = std::from_chars(command.data(), command.data() + command.size(), p[i]);
        if (result.ec != std::errc{} || p[i] < 0 || p[i] >= puck::ui::diameter)
            return 400;
        command.remove_prefix(result.ptr - command.data());
        if (i != 3) {
            if (!command.starts_with(' '))
                return 400;
            command.remove_prefix(1);
        }
    }
    if (!command.empty())
        return 400;
    if (!t.view->gesture(p[0], p[1], p[2], p[3]))
        return 403;
    // Wheel scrolling uses list swipes. Acknowledge their frame under the same lock as turns.
    nextTag = portal.inputTag();
    return 204;
}

local_admin::SettingsEditor editor{
    [](void* user, std::string_view section) {
        const auto& t = *static_cast<Display*>(user);
        if (section == "dial")
            return t.vectors;
        if (section == "ha-search")
            return searchHomeAssistant();
        if (section == "ha-check")
            return checkLinks(edits.wheel->assignments());
        if (section == "ha")
            return account::session.describe(edits.wheel->assignments());
        if (section != "pages")
            return edits.wheel->settingsJson(section, {});
        // The preview has a fixed boot layout, but the picker uses current capabilities.
        DisplayLock lock;
        return edits.wheel->settingsJson(section, {true, true, t.receiver, t.live->controls.playback,
                                                   t.live->controls.navigation, t.outlets, t.now});
    },
    [](void*, std::string_view section, std::string& body, bool preview, std::string& record) {
        const auto& wheel = *edits.wheel;
        if (section != "ha")
            return wheel.reviewSection(section, body, record);
        try {
            return preview ? account::session.check(body, record)
                           : account::session.stage(wheel.assignments(), body, record);
        } catch (const std::exception&) {
            return false;
        }
    },
    [](void* user, const std::string& record) {
        const auto& t = *static_cast<Display*>(user);
        const auto draft = wheel_files::dial(nlohmann::json::parse(record));
        // Font measurement uses LVGL, shared with the display task.
        DisplayLock lock;
        const av::State empty;
        const sim::ButtonState state{t.receiver, draft.switches, t.outlets ? *t.outlets : empty,
                                     t.outlets != nullptr, false};
        const sim::EquipmentActions goals(draft.timing);
        const auto feedback = sim::Buttons::feedback(goals, t.now);
        const puck::HomePreview preview{draft, state, feedback, t.now, false};
        return puck::dialVectors(*t.snapshot, preview, &draft);
    },
    {},
    {}};
esp_err_t offer(httpd_req_t* req, void*) {
    if (job.cancel)
        return ESP_FAIL;
    if (req->method == HTTP_GET && !image.file.length)
        return httpd_resp_send_err(req, HTTPD_404_NOT_FOUND, nullptr);
    if (req->method == HTTP_POST) {
        if (!firmware::begin(req->content_len))
            return ESP_FAIL;
        std::printf("OTA HTTPS staging %u bytes, internal free %u, largest %u\n", unsigned(req->content_len),
                    unsigned(heap_caps_get_free_size(MALLOC_CAP_INTERNAL)),
                    unsigned(heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL)));
        static uint8_t chunk[4096];
        while (firmware::received() < req->content_len) {
            const auto n = httpd_req_recv(req, reinterpret_cast<char*>(chunk), sizeof(chunk));
            if (n <= 0 || job.cancel || !portal.remaining() || !portal.connected() ||
                !firmware::write({chunk, size_t(n)}) || !job.progress(firmware::received(), req->content_len))
                return ESP_FAIL;
        }
        if (!portal.remaining() || !portal.connected() || !firmware::complete(image.file))
            return ESP_FAIL;
        httpd_resp_set_status(req, "202 Accepted");
    }
    httpd_resp_set_type(req, "application/json");
    httpd_resp_set_hdr(req, "Cache-Control", "no-store");
    const auto body = image.json();
    return httpd_resp_send(req, body.data(), body.size());
}
} // namespace

bool open(const local_admin::Credentials& credentials, local_admin::Portal::Bytes cert,
          local_admin::Portal::Bytes key, const std::string& css) {
    portal.input = input;
    display.control = false;
    listening = portal.start(credentials, cert, key, css, offer, &display, editor);
    return listening || job.fail("Check Wi-Fi access");
}

void close() {
    if (!listening)
        return;
    portal.stop();
    listening = false;
    std::printf("OTA LAN closed\n");
}

Screen finishUpload() {
    // Join the request before inspecting the staged bytes. A lost reply
    // cannot revoke a complete upload or activate it.
    close();
    return image.file.length ? Screen::review : Screen::failed;
}

Screen finishEdit() {
    close();
    if (editor.pending.empty()) {
        job.fail("Settings edit refused");
        return Screen::failed;
    }
    if (editor.pendingSection != "ha")
        account::session.discard();
    edits.changed = std::move(editor.pendingSection);
    edits.proposal = std::move(editor.pending);
    if (edits.changed == "room") {
        const auto saved = edits.wheel->handsets();
        const auto selected =
            nlohmann::json::parse(edits.proposal).value("remotes", nlohmann::json::object());
        if (saved != selected) {
            drive::Volume volume;
            if (!volume.mount(true)) {
                job.fail("Drive unavailable");
                return Screen::failed;
            }
            drive::publishHandsets(volume.handle);
            if (const auto* error = drive::preparePack(volume.handle, edits.wheel->handsetBank(), saved,
                                                       selected, {}, {}, edits.remotePack)) {
                job.fail(error);
                return Screen::failed;
            }
        }
    }
    if (edits.changed != "ha") {
        edits.approval = edits.wheel->reviewKey(edits.proposal, edits.remotePack);
        if (edits.approval.empty()) {
            job.fail("Settings changed");
            return Screen::failed;
        }
    }
    return Screen::wheelReview;
}
} // namespace maintenance::webmin
