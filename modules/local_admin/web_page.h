#pragma once
#include <esp_http_server.h>
#include <string>

namespace local_admin::web {
inline constexpr const char* paths[] = {"/",
                                        "/webmin.css",
                                        "/webmin.js",
                                        "/display.js",
                                        "/ring.js",
                                        "/pages.js",
                                        "/scenes.js",
                                        "/room.js",
                                        "/device_choice.js",
                                        "/ha.js",
                                        "/settings.js",
                                        "/dial.js",
                                        "/knob.js",
                                        "/Montserrat-Medium.ttf",
                                        "/dial-icons.woff",
                                        "/OFL.txt",
                                        "/FontAwesome-LICENSE.txt"};
esp_err_t serve(httpd_req_t* req, const std::string& css, unsigned remaining);
} // namespace local_admin::web
