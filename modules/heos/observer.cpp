#include "observer.h"
#include <esp_transport_tcp.h>
#include <charconv>

namespace heos {
namespace {
using Json = nlohmann::json;
std::string_view field(std::string_view query, std::string_view name) {
    while (!query.empty()) {
        auto end = query.find('&');
        auto pair = query.substr(0, end);
        if (pair.starts_with(name) && pair.size() > name.size() && pair[name.size()] == '=')
            return pair.substr(name.size() + 1);
        if (end == std::string_view::npos)
            break;
        query.remove_prefix(end + 1);
    }
    return {};
}
void copyMs(Json& into, const char* name, std::string_view input) {
    unsigned value{};
    if (input.empty())
        return;
    auto end = input.data() + input.size();
    auto [last, error] = std::from_chars(input.data(), end, value);
    if (error == std::errc{} && last == end)
        into[name] = value;
}
} // namespace

Observer::~Observer() {
    if (socket)
        esp_transport_destroy(socket);
}
bool Observer::open(std::string receiver) {
    if (socket)
        esp_transport_destroy(socket);
    pending.clear();
    player.clear();
    current = nullptr;
    host = std::move(receiver);
    socket = esp_transport_tcp_init();
    return socket && esp_transport_connect(socket, host.c_str(), 1255, 2500) >= 0 &&
           send("player/get_players");
}
bool Observer::send(const std::string& command) {
    auto line = "heos://" + command + "\r\n";
    return esp_transport_write(socket, line.c_str(), line.size(), 1000) == int(line.size());
}
void Observer::accept(const Json& packet) {
    const auto& heos = packet.at("heos");
    const auto command = heos.at("command").get<std::string>();
    if (heos.value("result", "success") != "success")
        return;
    if (command == "player/get_players") {
        for (const auto& item : packet.at("payload")) {
            if (item.value("ip", "") != host || !item.at("pid").is_number_integer())
                continue;
            if (!player.empty()) {
                current = {{"state", "NO_MATCH"}};
                return;
            }
            player = item.at("pid").dump();
        }
        if (player.empty()) {
            current = {{"state", "NO_MATCH"}};
            return;
        }
        current = {{"state", "UNKNOWN"}, {"media_revision", 0}};
        if (!send("system/register_for_change_events?enable=on") ||
            !send("player/get_play_state?pid=" + player) ||
            !send("player/get_now_playing_media?pid=" + player))
            throw std::runtime_error("HEOS unavailable");
        return;
    }
    const auto message = heos.value("message", "");
    if (player.empty() || field(message, "pid") != player)
        return;
    if (command == "player/get_play_state" || command == "event/player_state_changed") {
        const auto value = field(message, "state");
        current["state"] = value == "play"    ? "PLAYING"
                           : value == "pause" ? "PAUSED"
                           : value == "stop"  ? "STOPPED"
                                              : "UNKNOWN";
    } else if (command == "event/player_now_playing_progress") {
        copyMs(current, "position_ms", field(message, "cur_pos"));
        copyMs(current, "duration_ms", field(message, "duration"));
    } else if (command == "event/player_now_playing_changed") {
        int revision = current.value("media_revision", 0) + 1;
        current = {{"state", current.at("state")}, {"media_revision", revision}};
        if (!send("player/get_now_playing_media?pid=" + player))
            throw std::runtime_error("HEOS unavailable");
    } else if (command == "player/get_now_playing_media" && packet.contains("payload")) {
        const auto& payload = packet.at("payload");
        if (payload.contains("sid") && payload.at("sid").is_number_integer())
            current["source_id"] = payload.at("sid");
    }
}

bool Observer::poll() {
    if (!socket)
        return false;
    const auto ready = esp_transport_poll_read(socket, 0);
    if (ready <= 0)
        return ready == 0;
    char block[1024];
    const int size = esp_transport_read(socket, block, sizeof(block), 1000);
    if (size <= 0)
        return false;
    pending.append(block, size);
    for (auto end = pending.find("\r\n"); end != std::string::npos; end = pending.find("\r\n")) {
        if (end > 32768)
            return false;
        auto line = pending.substr(0, end);
        pending.erase(0, end + 2);
        if (!line.empty())
            accept(Json::parse(line));
    }
    return pending.size() <= 32768 || (pending.size() == 32769 && pending.back() == '\r');
}
} // namespace heos
