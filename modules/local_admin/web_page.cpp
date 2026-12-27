#include "web_page.h"
#include <cstdint>
#include <string_view>

namespace local_admin::web {
namespace {
extern const char page[] asm("_binary_webmin_html_start");
extern const char sheet[] asm("_binary_webmin_css_start");
extern const char editor[] asm("_binary_display_editor_js_start");
extern const char knob[] asm("_binary_dial_knob_js_start");
extern const char dial[] asm("_binary_dial_svg_js_start");
extern const char choice[] asm("_binary_device_choice_js_start");
extern const char ha[] asm("_binary_ha_editor_js_start");
extern const char room[] asm("_binary_room_editor_js_start");
extern const char scenes[] asm("_binary_scenes_editor_js_start");
extern const char pages[] asm("_binary_pages_editor_js_start");
extern const char settings[] asm("_binary_settings_editor_js_start");
extern const char script[] asm("_binary_webmin_js_start");
extern const char font[] asm("_binary_Montserrat_Medium_ttf_start");
extern const char fontEnd[] asm("_binary_Montserrat_Medium_ttf_end");
extern const char icons[] asm("_binary_dial_icons_woff_start");
extern const char iconsEnd[] asm("_binary_dial_icons_woff_end");
extern const char iconLicense[] asm("_binary_LICENSE_txt_start");
extern const char license[] asm("_binary_OFL_txt_start");
} // namespace

esp_err_t serve(httpd_req_t* req, const std::string& css, unsigned remaining) {
    httpd_resp_set_hdr(req, "Cache-Control", "no-store");
    httpd_resp_set_hdr(req, "X-Content-Type-Options", "nosniff");
    const std::string_view path(req->uri);
    if (path == "/") {
        std::string html(page);
        const auto at = html.find("@seconds@");
        if (at == html.npos)
            return ESP_FAIL;
        html.replace(at, 9, std::to_string(remaining));
        httpd_resp_set_type(req, "text/html; charset=utf-8");
        httpd_resp_set_hdr(req, "Content-Security-Policy",
                           "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'");
        return httpd_resp_send(req, html.data(), html.size());
    }
    if (path == "/webmin.css") {
        const auto body = ":root{" + css + "}\n" + sheet;
        httpd_resp_set_type(req, "text/css");
        return httpd_resp_send(req, body.data(), body.size());
    }
    if (path.ends_with(".js")) {
        httpd_resp_set_type(req, "text/javascript");
        if (path == "/display.js")
            return httpd_resp_sendstr(req, editor);
        if (path == "/knob.js")
            return httpd_resp_sendstr(req, knob);
        if (path == "/dial.js")
            return httpd_resp_sendstr(req, dial);
        if (path == "/device_choice.js")
            return httpd_resp_sendstr(req, choice);
        if (path == "/ha.js")
            return httpd_resp_sendstr(req, ha);
        if (path == "/room.js")
            return httpd_resp_sendstr(req, room);
        if (path == "/scenes.js")
            return httpd_resp_sendstr(req, scenes);
        if (path == "/pages.js")
            return httpd_resp_sendstr(req, pages);
        if (path == "/settings.js")
            return httpd_resp_sendstr(req, settings);
        if (path == "/webmin.js")
            return httpd_resp_sendstr(req, script);
    }
    if (path == "/Montserrat-Medium.ttf") {
        httpd_resp_set_type(req, "font/ttf");
        return httpd_resp_send(
            req, font, reinterpret_cast<std::uintptr_t>(fontEnd) - reinterpret_cast<std::uintptr_t>(font));
    }
    if (path == "/dial-icons.woff") {
        httpd_resp_set_type(req, "font/woff");
        return httpd_resp_send(
            req, icons, reinterpret_cast<std::uintptr_t>(iconsEnd) - reinterpret_cast<std::uintptr_t>(icons));
    }
    if (path == "/OFL.txt" || path == "/FontAwesome-LICENSE.txt") {
        httpd_resp_set_type(req, "text/plain; charset=utf-8");
        return httpd_resp_sendstr(req, path == "/OFL.txt" ? license : iconLicense);
    }
    return httpd_resp_send_404(req);
}
} // namespace local_admin::web
