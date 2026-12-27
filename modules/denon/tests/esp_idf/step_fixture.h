#pragma once
#include "loopback.h"

// Shared by the protocol test and the one-step display rehearsal.
// The read-only receiver never registers the volume endpoint.
namespace sample {
// Match the Windows step trial independently of the command encoder.
inline constexpr denon::Query stepDown{"/goform/formiPhoneAppVolume.xml?1+-45.5", nullptr};
inline std::string level(const std::string& db, const std::string& input = "BD") {
    return "<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>" + input +
           "</source></zone1></cmd>"
           "<cmd><zone1><volume>" +
           db +
           "</volume></zone1></cmd>"
           "<cmd><zone1>off</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>";
}
inline const auto initial = level("-45.0"), lower = level("-45.5"), remote = level("-47.0");

inline void registerStep(httpd_handle_t server, esp_err_t (*handler)(httpd_req_t*)) {
    httpd_uri_t volume{};
    volume.uri = "/goform/formiPhoneAppVolume.xml";
    volume.method = HTTP_GET;
    volume.handler = handler;
    ESP_ERROR_CHECK(httpd_register_uri_handler(server, &volume));
}
} // namespace sample
