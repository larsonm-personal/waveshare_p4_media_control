#include "records.h"
#include <esp_partition.h>
#include <zlib.h>
#include <cstring>
#include <numeric>
#include <stdexcept>

namespace remote_store {
namespace {
void appendWord(std::string& bytes, uint32_t value) {
    bytes.append(reinterpret_cast<const char*>(&value), sizeof(value));
}
void read(const esp_partition_t* part, size_t offset, void* destination, size_t size) {
    if (!part || esp_partition_read(part, offset, destination, size) != ESP_OK)
        throw std::runtime_error("Remote storage unavailable");
}

} // namespace

uint32_t word(std::string_view bytes, size_t at) {
    // P4 and the pack both use little endian. Records can be unaligned.
    uint32_t n;
    std::memcpy(&n, bytes.data() + at, sizeof(n));
    return n;
}

// The four lengths are in the slot order used by desktop/remotes/pack.py.
// Only touch the map and image for the device being opened.
std::string record(std::string_view role, int bank) {
    // The partition starts above the 24-bit cache window on the 32 MiB board.
    const auto* part =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, "remotes");
    char header[20];
    // Banked packs have a length prefix. A reset that clears the wheel
    // cannot mistake an old bank at offset zero for a host-supplied file.
    size_t base = bank == 1 ? bankBytes : 0;
    size_t limit = part ? part->size : 0;
    if (bank >= 0) {
        uint32_t size{};
        read(part, base, &size, sizeof(size));
        if (size < sizeof(header) || size > bankBytes - sizeof(size))
            throw std::runtime_error("Invalid remote bank size");
        base += sizeof(size);
        limit = size;
    }
    read(part, base, header, sizeof(header));
    const std::string_view bytes(header, sizeof(header));
    size_t offset = sizeof(header);
    if (bytes.substr(0, 4) != "RMT2")
        throw std::runtime_error("No installed remote pack");
    for (size_t i = 0; i < std::size(roles); ++i) {
        const size_t length = word(bytes, 4 + i * 4);
        if (length > limit - offset)
            throw std::runtime_error("Incomplete handset");
        if (roles[i] == role && length) {
            std::string payload(length, '\0');
            read(part, base + offset, payload.data(), payload.size());
            return payload;
        }
        offset += length;
    }
    throw std::runtime_error("No selected remote");
}

std::string inflateRecord(std::string_view packed) {
    if (packed.size() <= 4)
        throw std::runtime_error("Missing handset header");
    const size_t length = word(packed, 0);
    if (length <= 4 || length > 4 + maxMap + maxSvg)
        throw std::runtime_error("Invalid handset size");
    packed.remove_prefix(4);
    std::string data(length, '\0');
    uLongf out = length;
    uLong in = packed.size();
    if (uncompress2(reinterpret_cast<Bytef*>(data.data()), &out,
                    reinterpret_cast<const Bytef*>(packed.data()), &in) != Z_OK ||
        out != length || in != packed.size())
        throw std::runtime_error("Cannot decode handset");
    return data;
}

std::string compressPair(const std::string& layout, const std::string& svg) {
    if (layout.empty() || layout.size() > maxMap || svg.empty() || svg.size() > maxSvg)
        throw std::runtime_error("Invalid handset size");
    std::string data;
    appendWord(data, layout.size());
    data += layout;
    data += svg;
    std::string result;
    appendWord(result, data.size());
    uLongf size = compressBound(data.size());
    result.resize(4 + size);
    if (compress2(reinterpret_cast<Bytef*>(result.data() + 4), &size,
                  reinterpret_cast<const Bytef*>(data.data()), data.size(), Z_BEST_COMPRESSION) != Z_OK)
        throw std::runtime_error("Cannot pack handset");
    result.resize(4 + size);
    return result;
}

std::string pack(const Records& records) {
    const auto size =
        std::accumulate(records.begin(), records.end(), uint32_t{20},
                        [](uint32_t total, const std::string& part) { return total + part.size(); });
    std::string bytes;
    appendWord(bytes, size);
    bytes += "RMT2";
    for (const auto& part : records)
        appendWord(bytes, part.size());
    for (const auto& part : records)
        bytes += part;
    return bytes;
}

std::string installed(int bank) {
    const auto* part =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, "remotes");
    if (!part || part->size != 2 * bankBytes || (bank != 0 && bank != 1))
        throw std::runtime_error("Remote storage unavailable");
    const auto base = bank * bankBytes;
    uint32_t size{};
    read(part, base, &size, sizeof(size));
    if (size < 20 || size > bankBytes - sizeof(size))
        throw std::runtime_error("Invalid remote bank size");
    std::string bytes(size + sizeof(size), '\0');
    read(part, base, bytes.data(), bytes.size());
    if (word(bytes, 0) != size || bytes.compare(sizeof(size), 4, "RMT2") != 0)
        throw std::runtime_error("Missing approved pack");
    return bytes;
}

bool writeVerified(int bank, const std::string& bytes) {
    const auto* part =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, "remotes");
    if (!part || part->size != 2 * bankBytes || (bank != 0 && bank != 1) || bytes.empty() ||
        bytes.size() > bankBytes)
        return false;
    // A preloaded, unbanked PC image may span the entire partition.
    // Never erase the second half of a large existing pack on first import.
    if (bank == 1) {
        char header[20];
        if (esp_partition_read(part, 0, header, sizeof(header)) != ESP_OK)
            return false;
        const std::string_view data(header, sizeof(header));
        if (data.starts_with("RMT2")) {
            size_t remaining = bankBytes - sizeof(header);
            for (size_t i = 0; i < roles.size(); ++i) {
                const auto length = word(data, 4 + i * 4);
                if (length > remaining)
                    return false;
                remaining -= length;
            }
        }
    }
    const auto base = bank * bankBytes;
    const auto erase = (bytes.size() + part->erase_size - 1) / part->erase_size * part->erase_size;
    if (esp_partition_erase_range(part, base, erase) != ESP_OK ||
        esp_partition_write(part, base, bytes.data(), bytes.size()) != ESP_OK)
        return false;
    std::string saved(bytes.size(), '\0');
    return esp_partition_read(part, base, saved.data(), saved.size()) == ESP_OK && saved == bytes;
}
} // namespace remote_store
