#pragma once
#include <access.h>
#include <credentials.h>
#include <identity.h>
#include <nlohmann/json.hpp>

namespace live_room {
using Json = nlohmann::json;

// This record never enters the public wheel, browser state, or drive files.
class PrivateStore {
public:
    bool open();
    bool save(const char* name, Json record);
    bool forget(const char* name);
    Json get(const char* name) const;
    bool allowNetwork(std::string_view ssid);
    bool generateLogin(std::string_view ssid, const local_admin::Credentials::Random& random);
    std::string devicePassword() const;
    bool webmin(local_admin::Credentials& auth, lan::Identity& tls);
    static std::string secret(const Json& record, const char* purpose);

private:
    Json data = Json::object();
    bool commit(Json updated);
};
} // namespace live_room
