#include <numeric>
#include "monitor.h"
#include <proto.h>
#include <chrono>
#include <cmath>
#include <stdexcept>

namespace cast_status {
namespace {
using Json = nlohmann::json;
constexpr auto platform = "receiver-0", sender = "sender-0";
constexpr auto connection = "urn:x-cast:com.google.cast.tp.connection";
constexpr auto heartbeat = "urn:x-cast:com.google.cast.tp.heartbeat";
constexpr auto receiver = "urn:x-cast:com.google.cast.receiver";
constexpr auto media = "urn:x-cast:com.google.cast.media";

void clockField(Json& result, const char* field, const Json& source, const char* key) {
    const auto it = source.find(key);
    if (it == source.end() || !it->is_number())
        return;
    const auto seconds = it->get<double>();
    if (seconds >= 0 && seconds <= 2147483)
        result[field] = std::lround(seconds * 1000);
}
std::string codecs(const std::string& content) {
    const auto start = content.find("codecs=");
    if (start == std::string::npos)
        return {};
    const auto first = content.find_first_not_of(" \"", start + 7);
    if (first == std::string::npos)
        return {};
    const auto end = content.find_first_not_of(
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._,- ", first);
    return content.substr(first, std::min<size_t>(96, end - first));
}
// Project just the measured timeline. Never export titles, URLs, session IDs
// or metadata from an unrelated Cast application.
Json playback(const Json& items) {
    if (!items.is_array() || items.size() != 1 || !items.front().is_object())
        return nullptr;
    const auto& item = items.front();
    const auto status = item.value("playerState", "");
    if (status != "PLAYING" && status != "BUFFERING" && status != "PAUSED")
        return nullptr;
    Json result = {{"state", status}};
    clockField(result, "position_ms", item, "currentTime");
    const auto data = item.find("media");
    if (data != item.end() && data->is_object()) {
        if (data->value("streamType", "") == "LIVE")
            result["stream_type"] = "LIVE";
        else
            clockField(result, "duration_ms", *data, "duration");
        auto format = codecs(data->value("contentType", ""));
        if (!format.empty())
            result["codecs"] = std::move(format);
    }
    return result;
}
} // namespace

void Monitor::send(std::string_view target, std::string_view topic, const Json& payload) {
    using namespace lan::proto;
    const auto packet = number(1, 0) + bytes(2, sender) + bytes(3, target) + bytes(4, topic) + number(5, 0) +
                        bytes(6, payload.dump());
    std::string length(4, 0);
    for (unsigned i = 0; i < 4; ++i)
        length[3 - i] = char(packet.size() >> (8 * i));
    if (!channel.write(length + packet))
        throw std::runtime_error("Cast connection closed");
}
void Monitor::connect(std::string_view target) {
    send(target, connection, {{"type", "CONNECT"}, {"origin", Json::object()}});
}
std::string Monitor::frame() {
    if (buffer.size() < 4)
        return {};
    const auto size = std::accumulate(buffer.begin(), buffer.begin() + 4, size_t{},
                                      [](size_t length, unsigned char byte) { return (length << 8) | byte; });
    if (!size || size > 65536)
        throw std::runtime_error("Invalid Cast frame");
    if (buffer.size() < 4 + size)
        return {};
    auto packet = buffer.substr(4, size);
    buffer.erase(0, 4 + size);
    return packet;
}

Monitor::Json Monitor::status(std::string_view target, std::string_view topic, std::string_view expected) {
    using namespace std::chrono;
    send(target, topic, {{"type", "GET_STATUS"}, {"requestId", ++request}});
    const auto until = steady_clock::now() + seconds(2);
    while (steady_clock::now() < until) {
        const auto bytes = frame();
        if (bytes.empty()) {
            if (channel.receive(buffer, 150) == lan::Read::disconnected)
                break;
            continue;
        }
        lan::proto::Message packet(bytes);
        if (packet.value(5) != 0 || (packet.data(3) != sender && packet.data(3) != "*"))
            continue;
        const auto data = Json::parse(packet.data(6), nullptr, false);
        if (!data.is_object())
            continue;
        const auto type = data.value("type", "");
        if (packet.data(4) == heartbeat && type == "PING")
            send(packet.data(2), heartbeat, {{"type", "PONG"}});
        if (packet.data(2) != target)
            continue;
        if (packet.data(4) == connection && type == "CLOSE")
            break;
        if (packet.data(4) == topic && type == expected && data.value("requestId", 0) == request)
            return data.at("status");
    }
    throw std::runtime_error("Cast status unavailable");
}

std::optional<Monitor::Json> Monitor::read() {
    try {
        if (!channel.connected()) {
            if (!channel.open(peer, 8009))
                return {};
            connect(platform);
        }
        auto current = status(platform, receiver, "RECEIVER_STATUS");
        Json result = {{"playback", nullptr}};
        for (auto [src, dst] :
             {std::pair{"isActiveInput", "active_input"}, std::pair{"isStandBy", "hdmi_standby"}})
            if (current.contains(src) && current.at(src).is_boolean())
                result[dst] = current.at(src);
        const auto apps = current.find("applications");
        std::string transport;
        if (apps != current.end() && apps->is_array() && apps->size() == 1) {
            const auto& app = apps->front();
            if (app.contains("namespaces"))
                for (const auto& item : app.at("namespaces"))
                    if (item.value("name", "") == media)
                        transport = app.value("transportId", "");
        }
        if (transport != application) {
            application = std::move(transport);
            if (!application.empty())
                connect(application);
        }
        if (!application.empty())
            result["playback"] = playback(status(application, media, "MEDIA_STATUS"));
        return result;
    } catch (const std::exception&) {
        channel.close();
        application.clear();
        buffer.clear();
        return {};
    }
}
} // namespace cast_status
