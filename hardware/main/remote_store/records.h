#pragma once
#include <array>
#include <cstdint>
#include <string>
#include <string_view>

namespace remote_store {
inline constexpr std::array<std::string_view, 4> roles{"receiver", "tv", "disc", "shield"};
inline constexpr size_t bankBytes = 128 * 1024;
inline constexpr size_t maxMap = 64 * 1024;
inline constexpr size_t maxSvg = 128 * 1024;
using Records = std::array<std::string, roles.size()>;

uint32_t word(std::string_view bytes, size_t at);
// A host-supplied pack uses the whole partition. USB installations use bank 0 or 1.
std::string record(std::string_view role, int bank);
std::string inflateRecord(std::string_view packed);
std::string compressPair(const std::string& layout, const std::string& svg);
std::string pack(const Records& records);
// Only the settings owner verifies an entire bank, outside the display loop.
std::string installed(int bank);
bool writeVerified(int bank, const std::string& bytes);
} // namespace remote_store
