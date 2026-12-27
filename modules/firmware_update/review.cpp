#include "review.h"
#include <cJSON.h>
#include <memory>

namespace firmware {
const char* name(Source source) {
    switch (source) {
    case Source::lan:
        return "LAN admin";
    case Source::usb:
        return "USB tool";
    case Source::drive:
        return "USB drive";
    }
    return "";
}

std::string Review::sha256() const {
    constexpr char hex[] = "0123456789abcdef";
    std::string digest;
    digest.reserve(64);
    for (auto byte : file.digest) {
        digest += hex[byte >> 4];
        digest += hex[byte & 15];
    }
    return digest;
}

namespace {
bool describe(cJSON* object, const Identity& id) {
    const auto& r = id.record;
    return object && cJSON_AddStringToObject(object, "version", id.version) &&
           cJSON_AddStringToObject(object, "build", id.build) &&
           cJSON_AddStringToObject(object, "built", r.built) &&
           cJSON_AddStringToObject(object, "summary", r.summary) &&
           cJSON_AddStringToObject(object, "sdk", id.sdk) &&
           cJSON_AddNumberToObject(object, "layout", r.layout) &&
           cJSON_AddNumberToObject(object, "firstSettings", r.firstSettings) &&
           cJSON_AddNumberToObject(object, "lastSettings", r.lastSettings);
}
} // namespace

std::string Review::json() const {
    std::unique_ptr<cJSON, decltype(&cJSON_Delete)> root(cJSON_CreateObject(), cJSON_Delete);
    auto* obj = root.get();
    const auto& target = file.image.record;
    if (!obj || !cJSON_AddStringToObject(obj, "product", product) ||
        !cJSON_AddStringToObject(obj, "board", target.board) ||
        !cJSON_AddStringToObject(obj, "profile", target.profile) ||
        !cJSON_AddStringToObject(obj, "channel", target.channel) ||
        !cJSON_AddStringToObject(obj, "source", name(source)) ||
        !cJSON_AddStringToObject(obj, "kind", file.kind) ||
        !cJSON_AddStringToObject(obj, "verification", "pending") ||
        !cJSON_AddNumberToObject(obj, "bytes", file.length) ||
        !cJSON_AddStringToObject(obj, "sha256", sha256().c_str()) ||
        !describe(cJSON_AddObjectToObject(obj, "current"), current) ||
        !describe(cJSON_AddObjectToObject(obj, "proposed"), file.image))
        return {};

    auto* text = cJSON_PrintUnformatted(obj);
    if (!text)
        return {};
    std::string result(text);
    cJSON_free(text);
    return result;
}
} // namespace firmware
