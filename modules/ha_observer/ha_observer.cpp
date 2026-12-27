#include "ha_observer.h"
#include <algorithm>
#include <utility>
#include <nlohmann/json.hpp>

namespace ha {
namespace {
using Json = nlohmann::json;

std::string field(const Json& obj, const char* key) {
    auto it = obj.find(key);
    if (it == obj.end() || !it->is_string())
        return {};
    auto text = it->get<std::string>();
    if (text.size() > 256) {
        size_t end = 256;
        while (end && (text[end] & 0xc0) == 0x80)
            --end;
        text.resize(end);
    }
    std::replace_if(text.begin(), text.end(), [](unsigned char ch) { return ch < 32; }, ' ');
    return text;
}
} // namespace

Reply decode(std::string_view expectedId, unsigned status, std::string_view body) {
    if (status != 200) {
        const auto reason = "HTTP " + std::to_string(status);
        if (status == 408 || status == 429 || status >= 500)
            return {Outcome::retry, reason};
        if (status == 404)
            return {Outcome::stopEntity, reason};
        return {Outcome::stopSession, reason}; // Includes redirects and rejected tokens.
    }

    const auto doc = Json::parse(body, nullptr, false);
    if (!doc.is_object() || !doc.contains("entity_id") || !doc["entity_id"].is_string())
        return {Outcome::retry, "Invalid response"};
    if (doc["entity_id"].get_ref<const std::string&>() != expectedId)
        return {Outcome::stopEntity, "Wrong entity"};

    Reply reply{Outcome::ok};
    auto& state = reply.value;
    state.state = field(doc, "state");
    if (state.state.empty())
        return {Outcome::retry, "Invalid response"};
    if (!doc.contains("attributes"))
        return reply;
    const auto& attr = doc["attributes"];
    if (!attr.is_object())
        return {Outcome::retry, "Invalid response"};
    state.source = field(attr, "source");
    state.soundMode = field(attr, "sound_mode_raw");
    if (state.soundMode.empty())
        state.soundMode = field(attr, "sound_mode");
    state.title = field(attr, "media_title");
    if (state.title.empty())
        state.title = field(attr, "app_name");
    const auto position = attr.find("media_position");
    const auto duration = attr.find("media_duration");
    if (position != attr.end() && position->is_number() && duration != attr.end() && duration->is_number()) {
        const double at = position->get<double>(), end = duration->get<double>();
        if (at >= 0 && at <= end && end >= 0.001 && end <= UINT32_MAX)
            state.media = Media{static_cast<Millis>(at * 1000), static_cast<Millis>(end * 1000),
                                field(attr, "media_position_updated_at")};
    }
    if (attr.contains("volume_level") && attr["volume_level"].is_number()) {
        double level = attr["volume_level"];
        if (level >= 0 && level <= 1)
            state.volume = level;
    }
    if (attr.contains("is_volume_muted") && attr["is_volume_muted"].is_boolean())
        state.muted = attr["is_volume_muted"].get<bool>();
    return reply;
}

void Entity::record(Reply reply, Millis started, Millis now) {
    stamp = started;
    if (reply.outcome == Outcome::ok && now - started >= maxAge)
        reply = {Outcome::retry, "Reading expired"};
    if (reply.outcome == Outcome::ok) {
        attempts = 0;
        next = now + 5000;
    } else if (reply.outcome == Outcome::retry) {
        if (++attempts >= maxAttempts)
            reply.outcome = Outcome::stopEntity;
        else
            next = now + (attempts == 1 ? 2000 : 4000);
    }
    last = std::move(reply);
}

void Entity::retry() {
    if (!exhausted())
        return;
    attempts = 0;
    next = 0;
    last = {Outcome::pending};
}

const State* Entity::current(Millis now) const {
    return last.outcome == Outcome::ok && now - stamp < maxAge ? &last.value : nullptr;
}

bool Entity::due(Millis now) const {
    return last.outcome != Outcome::stopSession && last.outcome != Outcome::stopEntity && now >= next;
}
} // namespace ha
