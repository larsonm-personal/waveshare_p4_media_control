#pragma once
#include <map>
#include <string>
#include <string_view>
namespace remote_store {
// Stable identities for exact byte comparisons in a fixture with no SDK.
// The firmware and emulator both use the real platform hash.
inline std::string checksum(std::string_view bytes) {
    static std::map<std::string, size_t> ids;
    const auto id = std::to_string(ids.try_emplace(std::string(bytes), ids.size()).first->second);
    return std::string(64 - id.size(), '0') + id;
}
} // namespace remote_store
