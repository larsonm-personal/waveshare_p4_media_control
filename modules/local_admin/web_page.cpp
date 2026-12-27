#include "web_page.h"
#include <algorithm>
#include <cstdint>
#include <string_view>

namespace local_admin::web {
namespace {
extern const char page[] asm("_binary_webmin_html_start");
extern const char sheet[] asm("_binary_webmin_css_start");
struct Script {
    std::string_view path;
    const unsigned char* data{};
    size_t size{};
};
#include "web_scripts.h"

extern const char font[] asm("_binary_Montserrat_Medium_ttf_gz_start");
extern const char fontEnd[] asm("_binary_Montserrat_Medium_ttf_gz_end");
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
    const auto script = std::ranges::find(scripts, path, &Script::path);
    if (script != std::end(scripts)) {
        httpd_resp_set_type(req, "text/javascript");
        httpd_resp_set_hdr(req, "Content-Encoding", "gzip");
        return httpd_resp_send(req, reinterpret_cast<const char*>(script->data), script->size);
    }
    if (path == "/Montserrat-Medium.ttf") {
        httpd_resp_set_type(req, "font/ttf");
        httpd_resp_set_hdr(req, "Content-Encoding", "gzip");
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
