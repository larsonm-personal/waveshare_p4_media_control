#include "android_tv.h"
#include <proto.h>
#include <esp_timer.h>
#include <algorithm>

namespace android_tv {
using namespace lan::proto;
namespace {
struct Key {
    std::string_view name;
    unsigned code{};
    bool app = false;
};
constexpr Key buttons[] = {{"up", 19},
                           {"down", 20},
                           {"left", 21},
                           {"right", 22},
                           {"select", 23},
                           {"back", 4},
                           {"home", 3},
                           {"settings", 176},
                           {"app_menu", 82, true},
                           {"captions_toggle", 175, true},
                           {"toggle", 85, true},
                           {"forward", 90, true},
                           {"rewind", 89, true},
                           {"play", 126, true},
                           {"pause", 127, true},
                           {"previous", 88, true},
                           {"next", 87, true}};
uint64_t now() {
    return esp_timer_get_time() / 1000;
}
} // namespace

bool Channel::send(const std::string& body) {
    return tls.write(integer(body.size()) + body);
}
lan::Read Channel::read(std::string& frame, int waitMs) {
    const auto end = now() + waitMs;
    do {
        std::string_view data = pending;
        const auto size = take(data);
        if (size && *size > 64 * 1024)
            throw std::invalid_argument("Android TV frame too large");
        if (size && *size <= data.size()) {
            frame.assign(data.substr(0, *size));
            pending.erase(0, pending.size() - data.size() + *size);
            return lan::Read::message;
        }
        const auto time = now();
        const auto state = tls.receive(pending, time < end ? int(end - time) : 0);
        if (state != lan::Read::message)
            return state;
    } while (!waitMs || now() <= end);
    return lan::Read::idle;
}
void Remote::close() {
    tls.close();
    pending.clear();
    current.on.reset();
    current.app.clear();
    features = 0;
    ++current.revision;
}
bool Remote::open(Connection& connection) {
    close();
    lastMessage = now();
    return !connection.peer.fingerprint.empty() && tls.open(connection.peer, 6466, &connection.identity);
}
bool Remote::receive(std::string_view frame) {
    const Message message(frame);
    if (message.find(1)) {
        const auto config = message.nested(1);
        current.model = config.nested(2).data(1);
        constexpr unsigned requested = 1 | 2 | 4 | 32; // ping, key, foreground app, power
        features = config.value(1) & requested;
        auto info = number(3, 1) + bytes(4, "1") + bytes(5, "atvremote") + bytes(6, "1.0");
        return send(bytes(1, number(1, features) + bytes(2, info)));
    }
    if (message.find(2))
        return send(bytes(2, number(1, features)));
    if (message.find(3))
        return false;
    if (message.find(8))
        return send(bytes(9, number(1, message.nested(8).value(1))));
    if (message.find(20)) {
        const auto app = message.nested(20).nested(1).data(12);
        if (current.app != app) {
            current.app = app;
            ++current.revision;
        }
    }
    if (message.find(40)) {
        const bool on = message.nested(40).value(1) != 0;
        if (current.on != on) {
            current.on = on;
            if (!on)
                current.app.clear();
            ++current.revision;
        }
    }
    return true;
}
bool Remote::poll() {
    if (!connected())
        return false;
    try {
        std::string frame;
        for (int i = 0; i < 32; ++i) {
            const auto state = read(frame, 0);
            if (state == lan::Read::idle && now() - lastMessage < 30000)
                return true;
            if (state != lan::Read::message || !receive(frame))
                break;
            lastMessage = now();
            if (i == 31)
                return true;
        }
    } catch (const std::exception&) {
        // A corrupt frame ends the session. Reconnect from observation only.
    }
    close();
    return false;
}
std::vector<std::string> Remote::keys() const {
    std::vector<std::string> result;
    if (connected() && current.on.value_or(false) && (features & 2))
        for (const auto& key : buttons)
            if (!key.app || !current.app.empty())
                result.emplace_back(key.name);
    return result;
}
Remote::Delivery Remote::press(std::string_view action, unsigned revision) {
    if (!poll() || revision != current.revision || !current.on.value_or(false) || !(features & 2))
        return Delivery::blocked;
    const auto key = std::find_if(std::begin(buttons), std::end(buttons), [&](const Key& candidate) {
        return action == candidate.name && (!candidate.app || !current.app.empty());
    });
    if (key == std::end(buttons))
        return Delivery::blocked;
    return send(bytes(10, number(1, key->code) + number(2, 3))) ? Delivery::sent : Delivery::uncertain;
}
} // namespace android_tv
