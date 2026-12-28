#include "enrollment.h"
#include <device_secret.h>
#include <mbedtls/platform_util.h>
#include <nlohmann/json.hpp>
#include <nvs_handle.hpp>
#include <algorithm>
#include <charconv>
#include <cstring>

namespace ha_enrollment {
namespace {
using Json = nlohmann::json;
constexpr char space[] = "ha_cfg", record[] = "account_v1", keySpace[] = "ha_key";
constexpr size_t maxRecord = 12288;

bool validOrigin(std::string_view origin, bool allowHttp) {
    const bool plain = origin.starts_with("http://");
    if (origin.size() > 264 || !(origin.starts_with("https://") || (plain && allowHttp)))
        return false;
    origin.remove_prefix(plain ? 7 : 8);
    const auto colon = origin.find(':');
    const auto host = origin.substr(0, colon);
    if (host.empty() ||
        host.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.-") !=
            host.npos ||
        host.front() == '.' || host.front() == '-' || host.back() == '-' || host.find("..") != host.npos)
        return false;
    if (colon == origin.npos)
        return true;
    unsigned port{};
    const char* end = origin.data() + origin.size();
    const auto result = std::from_chars(origin.data() + colon + 1, end, port);
    return result.ec == std::errc{} && result.ptr == end && port && port <= 65535;
}

Json saved() {
    esp_err_t error;
    auto nvs = nvs::open_nvs_handle(space, NVS_READONLY, &error);
    if (!nvs && error == ESP_ERR_NVS_NOT_FOUND)
        return nullptr;
    size_t size{};
    if (nvs)
        error = nvs->get_item_size(nvs::ItemType::BLOB, record, size);
    if (error == ESP_ERR_NVS_NOT_FOUND)
        return nullptr;
    if (!nvs || error != ESP_OK || !size || size > maxRecord)
        return false;
    std::string data(size, '\0');
    if (nvs->get_blob(record, data.data(), size) != ESP_OK)
        return false;
    return Json::parse(data, nullptr, false);
}

void wipe(std::string& value) {
    mbedtls_platform_zeroize(value.data(), value.size());
    value.clear();
}

bool unlockToken(std::string_view address, std::string_view sealed, TokenBuffer& token) {
    if (!device_secret::unseal(keySpace, address, sealed, token))
        return false;
    if (validToken(std::string_view(token.data())))
        return true;
    mbedtls_platform_zeroize(token.data(), token.size());
    return false;
}
} // namespace

std::optional<SwitchAccount> switchAccount(const Roles& roles) {
    const auto doc = saved();
    if (!doc.is_object())
        return {};
    auto origin = doc.value("origin", "");
    if (!validOrigin(origin, doc.value("allow_http", false)))
        return {};
    return SwitchAccount{std::move(origin), doc.at("sealed").get<std::string>(),
                         resolveSwitchLinks(roles.switches, doc).entities, lightingLinks(roles, doc)};
}

bool SwitchAccount::unlock(TokenBuffer& token) const {
    return unlockToken(origin, sealed, token);
}

void Enrollment::discard() {
    mbedtls_platform_zeroize(token.data(), token.size());
    origin.clear();
    choices.clear();
}

Json configuration(const Roles& roles, bool blank) {
    auto doc = blank ? Json(nullptr) : saved();
    Json result = {{"origin", ""}, {"switches", Json::object()}};
    std::vector<std::string> ids(roles.switches.size());
    if (!doc.is_null()) {
        ids = resolveSwitchLinks(roles.switches, doc).entities;
        const auto& address = doc.at("origin").get_ref<const std::string&>();
        if (!validOrigin(address, doc.value("allow_http", false)))
            throw std::runtime_error("Invalid HA address");
        result["origin"] = address;
        if (address.starts_with("http://"))
            result["allow_http"] = true;
    }
    // Publish active role IDs only. Neither sealed values nor unknown keys
    // are part of this view, even when an older record contains them.
    for (size_t i = 0; i < roles.switches.size(); ++i)
        result["switches"][roles.switches[i].id] = {{"entity_id", ids[i]}};
    auto scenes = lightingLinks(roles, doc);
    for (const auto& [role, label] : roles.lighting)
        result["lighting_scenes"][role] = {{"entity_id", scenes[role]}};
    return result;
}

std::string Enrollment::describe(const Roles& roles) {
    Json info = {{"roles", Json::array()}};
    Json config;
    try {
        config = configuration(roles);
    } catch (const std::exception&) {
        config = configuration(roles, true);
        info["invalid"] = true;
    }
    info["enrolled"] = info.contains("invalid") || config["origin"] != "";
    info["origin"] = config["origin"];
    for (const auto& role : roles.switches)
        info["roles"].push_back({{"id", role.id},
                                 {"label", role.label},
                                 {"guarded", role.guarded},
                                 {"entity_id", config["switches"][role.id]["entity_id"]}});
    for (const auto& [role, label] : roles.lighting)
        info["roles"].push_back({{"id", role},
                                 {"label", label},
                                 {"lighting", true},
                                 {"entity_id", config["lighting_scenes"][role]["entity_id"]}});
#ifdef PUCK_OTA_DEMO
    info["simulation"] = true;
#endif
    return info.dump(-1, ' ', true);
}

bool Enrollment::refresh() {
    if (origin.empty())
        return false;
    auto found = lookup(origin, token.data());
    if (found.error)
        return false;
    choices = std::move(found.switches);
    return true;
}

bool Enrollment::connect(std::string address, std::string_view supplied, bool allowHttp, const char*& error) {
    discard();
    if (address.ends_with('/'))
        address.pop_back();
    if (!validOrigin(address, allowHttp))
        return false;
    if (address.starts_with("http://")) {
        const auto host = address.substr(7, address.find(':', 7) - 7);
        if (!local || !local(host)) {
            error = "HTTP needs an approved address on this Wi-Fi.";
            return false;
        }
    }
    if (supplied.empty()) {
        // Never send the previous token to a changed origin.
        const auto doc = saved();
        if (!doc.is_object() || doc.value("origin", "") != address ||
            !unlockToken(address, doc.value("sealed", ""), token))
            return false;
    } else if (supplied.starts_with("sealed:")) {
        if (!unlockToken(address, supplied, token))
            return false;
    } else {
        if (supplied.starts_with("plain:"))
            supplied.remove_prefix(6);
        if (!validToken(supplied))
            return false;
        std::memcpy(token.data(), supplied.data(), supplied.size());
    }
    auto found = lookup(address, token.data());
    if (found.error) {
        discard();
        error = found.error;
        return false;
    }
    origin = std::move(address);
    choices = std::move(found.switches);
    return true;
}

bool Enrollment::check(std::string& input, std::string& response) {
    discard();
    auto request = Json::parse(input, nullptr, false);
    wipe(input);
    if (!request.is_object() || request.size() != 2 || !request["token"].is_string() ||
        !request["origin"].is_string())
        return false;
    auto& supplied = request.at("token").get_ref<std::string&>();
    const char* error = nullptr;
    const bool ok = connect(request.at("origin").get<std::string>(), supplied, false, error);
    wipe(supplied);
    if (!ok) {
        if (!error)
            return false;
        response = Json{{"error", error}}.dump();
        return true;
    }
    Json list = Json::array();
    for (const auto& item : choices)
        list.push_back({{"entity_id", item.id}, {"name", item.name}, {"state", item.state}});
    response = Json{{"switches", std::move(list)}}.dump(-1, ' ', true);
    return true;
}

bool Enrollment::stage(const Roles& roles, const std::string& input, std::string& proposal) const {
    return select(roles, Json::parse(input, nullptr, false), proposal);
}

bool Enrollment::select(const Roles& roles, const Json& doc, std::string& proposal) const {
    if (doc.is_object() && doc.size() == 1 && doc.contains("disconnect") && doc.at("disconnect") == true) {
        if (saved().is_null())
            return false;
        proposal = "null";
        return true;
    }
    if (origin.empty())
        return false;
    auto selected = doc;
    checkAssignments(roles, selected);
    const auto previous = saved();
    for (const auto& [group, assignments] : selected.items()) {
        for (const auto& [role, link] : assignments.items()) {
            const auto& id = link.at("entity_id").get_ref<const std::string&>();
            const auto match =
                std::find_if(choices.begin(), choices.end(), [&](const Switch& s) { return s.id == id; });
            if (match != choices.end() && match->state != "unavailable")
                continue;
            // Only an unchanged assignment on the same server may stay offline.
            if (!previous.is_object() || previous.value("origin", "") != origin ||
                !previous.contains(group) || !previous.at(group).contains(role) ||
                previous.at(group).at(role) != link)
                return false;
        }
    }
    selected["origin"] = origin;
    if (origin.starts_with("http://"))
        selected["allow_http"] = true;
    proposal = selected.dump();
    return true;
}

bool Enrollment::apply(const std::string& proposal) {
    auto nvs = nvs::open_nvs_handle(space, NVS_READWRITE);
    if (!nvs)
        return false;
    if (proposal == "null")
        return nvs->erase_item(record) == ESP_OK && nvs->commit() == ESP_OK;
    auto doc = Json::parse(proposal, nullptr, false);
    if (!doc.is_object() || origin.empty() || doc.value("origin", "") != origin)
        return false;
    std::string sealed;
    if (!device_secret::seal(keySpace, origin, token.data(), sealed))
        return false;
    mbedtls_platform_zeroize(token.data(), token.size());
    if (!unlockToken(origin, sealed, token))
        return false;
    doc["sealed"] = std::move(sealed);
    const auto data = doc.dump();
    return data.size() <= maxRecord && nvs->set_blob(record, data.data(), data.size()) == ESP_OK &&
           nvs->commit() == ESP_OK;
}
} // namespace ha_enrollment
