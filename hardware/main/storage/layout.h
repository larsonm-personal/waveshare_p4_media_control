#pragma once
#include <cstddef>
namespace puck::flash {
// Match hardware/partitions.csv. Check the partition before exposing any bytes.
inline constexpr size_t slot = 6 * 1024 * 1024;
inline constexpr size_t drive = 0x20000 + 2 * slot;
inline constexpr size_t volume = 10 * 1024 * 1024;
} // namespace puck::flash
