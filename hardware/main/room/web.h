#pragma once
#include "private_store.h"
#include <esp_https_server.h>
#include <functional>
#include <deque>

namespace live_room {
inline constexpr int webPort = 18443;
struct Problem {
    std::string message;
    int status = 400;
};
using Request = std::function<Json(const std::string&, const std::string&, const Json&, bool post)>;

class Web {
public:
    bool start(PrivateStore& store, const local_admin::Station& station, Request call);
    void stop();
    std::string url() const { return server ? "https://" + host : ""; }

private:
    httpd_handle_t server{};
    local_admin::Credentials auth;
    lan::Identity identity;
    local_admin::Subnet subnet;
    local_admin::LoginLimit limit;
    Request dispatch;
    std::string host;
    struct Session {
        std::string id;
        uint64_t expiry{};
        // Public discriminator unrelated to the authentication cookie.
        std::string scope;
    };
    std::deque<Session> sessions;
    esp_err_t handle(httpd_req_t* req);
    esp_err_t api(httpd_req_t* req, const std::string& action);
    void verify(const Json& doc, uint64_t now);
};
} // namespace live_room
