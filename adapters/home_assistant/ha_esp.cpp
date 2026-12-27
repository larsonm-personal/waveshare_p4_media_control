#include "ha_esp.h"
#include <ha_https.h>
#include <mbedtls/platform_util.h>
#include <algorithm>
#include <nlohmann/json.hpp>

namespace ha {
bool SwitchReader::linked(const std::string& entity) const {
    return ha_enrollment::validAccessoryId(entity) &&
           std::find(account.entities.begin(), account.entities.end(), entity) != account.entities.end();
}

Reply SwitchReader::read(const std::string& entity) {
    if (!linked(entity))
        return {Outcome::stopEntity, "Unlinked switch"};
    auto response = call("/api/states/" + entity);
    if (!response.status)
        return {Outcome::retry, "No complete HTTPS response"};
    return decode(entity, response.status, response.body);
}

Reply SwitchClient::write(const std::string& entity, bool on) {
    if (!linked(entity))
        return {Outcome::stopEntity, "Unlinked switch"};
    const auto domain = entity.substr(0, entity.find('.'));
    return service("/api/services/" + domain + (on ? "/turn_on" : "/turn_off"), entity);
}

Outcome SwitchClient::activateScene(const std::string& role) {
    const auto link = account.lighting.find(role);
    if (link == account.lighting.end() || !ha_enrollment::validSceneId(link->second))
        return Outcome::stopEntity;
    return service("/api/services/scene/turn_on", link->second).outcome;
}

Reply SwitchClient::service(const std::string& path, const std::string& entity) {
    const auto response = call(path, nlohmann::json{{"entity_id", entity}}.dump());
    if (!response.status)
        return {Outcome::retry, "No complete HTTPS response"};
    // Service responses never count as switch feedback.
    if (response.status == 200)
        return {Outcome::ok};
    return decode(entity, response.status, response.body);
}

ha_enrollment::https::Response SwitchReader::call(const std::string& path, const std::string& body) {
    struct Credential {
        ha_enrollment::TokenBuffer value{};
        ~Credential() { mbedtls_platform_zeroize(value.data(), value.size()); }
    } token;
    if (!account.unlock(token.value))
        return {401, {}};
    return connection.request(path, token.value.data(), 32768, body);
}
} // namespace ha
