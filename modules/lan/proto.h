#pragma once
#include <cstdint>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>

// Project the few protobuf fields used by Android TV and Cast. Borrow the
// payload until the next frame and skip fields added by newer players.
namespace lan::proto {
inline std::string integer(uint64_t value) {
    std::string result;
    while (value >= 128) {
        result += char((value & 127) | 128);
        value >>= 7;
    }
    result += char(value);
    return result;
}
inline std::string number(unsigned tag, uint64_t value) {
    return integer(tag << 3) + integer(value);
}
inline std::string bytes(unsigned tag, std::string_view data) {
    auto result = integer((tag << 3) | 2) + integer(data.size());
    return result.append(data);
}

// Leave the original input untouched on a partial frame length.
inline std::optional<uint64_t> take(std::string_view& data) {
    uint64_t result = 0;
    for (size_t i = 0; i < data.size(); ++i) {
        auto c = static_cast<uint8_t>(data[i]);
        if (i == 9 && c > 1)
            throw std::invalid_argument("Invalid protobuf integer");
        result |= uint64_t(c & 127) << (i * 7);
        if (!(c & 128)) {
            data.remove_prefix(i + 1);
            return result;
        }
    }
    return {};
}

enum class Prefix { varint, network32 };

// Consume at most one complete packet. The caller retains any following
// bytes for its next read, including a partial next length.
inline bool packet(std::string& pending, Prefix format, std::string& frame) {
    std::string_view data = pending;
    uint64_t size{};
    if (format == Prefix::varint) {
        const auto count = take(data);
        if (!count)
            return false;
        size = *count;
    } else {
        if (data.size() < 4)
            return false;
        for (unsigned char value : data.substr(0, 4))
            size = (size << 8) | value;
        data.remove_prefix(4);
        if (!size)
            throw std::invalid_argument("Empty packet");
    }
    if (size > 65536)
        throw std::invalid_argument("Packet too large");
    if (data.size() < size)
        return false;
    frame.assign(data.substr(0, size));
    pending.erase(0, pending.size() - data.size() + size);
    return true;
}

struct Field {
    uint64_t value{};
    std::string_view data;
};
class Message {
public:
    explicit Message(std::string_view raw) : raw(raw) {}
    std::optional<Field> find(unsigned tag) const {
        auto input = raw;
        while (!input.empty()) {
            const auto id = take(input).value();
            if (!(id >> 3))
                throw std::invalid_argument("Missing protobuf tag");
            Field field{};
            uint64_t size = 0;
            switch (id & 7) {
            case 0:
                field.value = take(input).value();
                break;
            case 1:
                size = 8;
                break;
            case 2:
                size = take(input).value();
                break;
            case 5:
                size = 4;
                break;
            default:
                throw std::invalid_argument("Invalid protobuf type");
            }
            if (size > input.size())
                throw std::invalid_argument("Incomplete protobuf field");
            field.data = input.substr(0, size);
            input.remove_prefix(size);
            if (id >> 3 == tag)
                return field;
        }
        return {};
    }
    uint64_t value(unsigned tag) const { return find(tag).value_or(Field{}).value; }
    std::string_view data(unsigned tag) const { return find(tag).value_or(Field{}).data; }
    Message nested(unsigned tag) const { return Message(data(tag)); }

private:
    std::string_view raw;
};
} // namespace lan::proto
