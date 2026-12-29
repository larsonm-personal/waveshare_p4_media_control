#include "private_store.h"
#include <device_secret.h>
#include <mbedtls/platform_util.h>
#include <nvs_handle.hpp>
#include <array>

namespace live_room {
namespace {
constexpr char group[] = "room", field[] = "devices", secrets[] = "room_secrets";
constexpr size_t limit = 16 * 1024;
std::string context(const Json& record, const char* purpose) {
    return std::string(purpose) + "/" + record.value("host", "") + "/" + record.value("pin", "");
}
} // namespace
bool PrivateStore::open() {
    esp_err_t error;
    auto store = nvs::open_nvs_handle(group, NVS_READONLY, &error);
    if (!store)
        return error == ESP_ERR_NVS_NOT_FOUND;
    size_t size = 0;
    error = store->get_item_size(nvs::ItemType::BLOB, field, size);
    if (error == ESP_ERR_NVS_NOT_FOUND)
        return true;
    if (error != ESP_OK || !size || size > limit)
        return false;
    std::string bytes(size, 0);
    if (store->get_blob(field, bytes.data(), size) != ESP_OK)
        return false;
    auto doc = Json::parse(bytes, nullptr, false);
    if (!doc.is_object())
        return false;
    data = std::move(doc);
    return true;
}
bool PrivateStore::commit(Json updated) {
    const auto bytes = updated.dump();
    auto store = nvs::open_nvs_handle(group, NVS_READWRITE);
    if (!store || bytes.size() > limit || store->set_blob(field, bytes.data(), bytes.size()) != ESP_OK ||
        store->commit() != ESP_OK)
        return false;
    data = std::move(updated);
    return true;
}
Json PrivateStore::get(const char* name) const {
    return data.value(name, Json::object());
}
bool PrivateStore::save(const char* name, Json record) {
    auto key = record.find("key");
    if (key != record.end()) {
        std::string wrapped;
        auto& clear = key->get_ref<std::string&>();
        const bool ok = device_secret::seal(secrets, context(record, name), clear, wrapped);
        mbedtls_platform_zeroize(clear.data(), clear.size());
        if (!ok)
            return false;
        clear = std::move(wrapped);
    }
    auto doc = data;
    doc[name] = std::move(record);
    return commit(std::move(doc));
}
std::string PrivateStore::secret(const Json& record, const char* purpose) {
    std::array<char, 4097> value{};
    if (!device_secret::unseal(secrets, context(record, purpose), record.value("key", ""), value))
        return {};
    std::string result(value.data());
    mbedtls_platform_zeroize(value.data(), value.size());
    return result;
}
bool PrivateStore::forget(const char* name) {
    auto updated = data;
    updated.erase(name);
    return commit(std::move(updated));
}
bool PrivateStore::allowNetwork(std::string_view ssid) {
    auto updated = data;
    updated.at("webmin")["wifi_ssid"] = ssid;
    return commit(std::move(updated));
}
bool PrivateStore::generateLogin(std::string_view ssid, const local_admin::Credentials::Random& random) {
    if (ssid.empty() || ssid.size() > 32)
        return false;
    return save("webmin", {{"wifi_ssid", ssid}, {"key", local_admin::Credentials::generate(random)}});
}
std::string PrivateStore::devicePassword() const {
    const auto admin = get("webmin");
    return admin.contains("key") ? secret(admin, "webmin") : "";
}
bool PrivateStore::webmin(local_admin::Credentials& auth, lan::Identity& tls) {
    auto password = devicePassword();
    const bool valid = auth.set(get("webmin").value("wifi_ssid", ""), password);
    mbedtls_platform_zeroize(password.data(), password.size());
    if (!valid)
        return false;
    auto saved = get("tls");
    if (saved.empty()) {
        if (!tls.generate("Media Puck"))
            return false;
        return save("tls", {{"certificate", tls.certificate}, {"key", tls.key}});
    }
    tls.certificate = saved.value("certificate", "");
    tls.key = secret(saved, "tls");
    return !tls.key.empty() && !tls.certificate.empty();
}
} // namespace live_room
