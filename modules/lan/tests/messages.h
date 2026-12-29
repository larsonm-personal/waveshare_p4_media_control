#pragma once
#include <proto.h>
#include <stream.h>
#include <websocket.h>

namespace lan::tests {
inline bool messages() {
    using namespace proto;
    // No connection, enrollment or persisted material needed.
    Stream stream;
    WebSocket socket;
    std::string scratch;
    if (stream.write("offline") || stream.receive(scratch, 0) != Read::disconnected ||
        socket.send("offline") || socket.receive(scratch) != Read::disconnected)
        return false;
    for (auto format : {Prefix::varint, Prefix::network32}) {
        const auto head = format == Prefix::varint ? integer(130) : std::string("\0\0\0\x82", 4);
        const auto big = format == Prefix::varint ? integer(65537) : std::string("\0\1\0\1", 4);
        const auto body = std::string(130, 'x');
        const auto full = head + body;
        std::string out = "old";
        for (size_t end = 0; end < full.size(); ++end) {
            auto partial = full.substr(0, end);
            if (packet(partial, format, out) || out != "old" || partial != full.substr(0, end))
                return false;
        }
        auto two = full + full;
        if (!packet(two, format, out) || out != body || two != full || !packet(two, format, out) ||
            !two.empty())
            return false;
        auto invalid = big;
        try {
            packet(invalid, format, out);
            return false;
        } catch (const std::invalid_argument&) {
        }
    }
    const auto prefix = integer(16384);
    for (size_t n = 0; n < prefix.size(); ++n) {
        std::string_view incomplete(prefix.data(), n);
        if (take(incomplete) || incomplete.size() != n)
            return false;
    }
    auto packet = number(7, 17) + bytes(5, bytes(1, "news"));
    Message sample(packet);
    if (sample.nested(5).data(1) != "news" || sample.value(7) != 17 || sample.find(9))
        return false;
    for (const auto& bad : {std::string(10, char(0xff)), bytes(3, "late").substr(0, 3)}) {
        try {
            Message(bad).find(3);
            return false;
        } catch (const std::exception&) {
        }
    }
    return true;
}
} // namespace lan::tests
