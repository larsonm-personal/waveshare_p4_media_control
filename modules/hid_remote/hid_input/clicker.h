#pragma once
#include <media_keys.h>
#include <cstddef>
#include <memory>
#include <optional>

namespace media_keys {
// One trusted HID-over-GATT input connection. The caller owns pairing and routing.
class Clicker {
public:
    Clicker();
    ~Clicker();
    Clicker(Clicker&&) noexcept;
    Clicker& operator=(Clicker&&) noexcept;

    // Parse the peer's Report Map once. Failure discards the previous map.
    bool open(const std::uint8_t* descriptor, std::size_t size);
    bool ready() const { return map != nullptr; }
    void close(); // Also pass Key::up to the router on disconnect.

    // ID from the Report Reference (zero for unnumbered reports), then the
    // characteristic value without an ID prefix. No event for unrelated data,
    // held repeats or ambiguous presses. Key::up ends a recognized press.
    std::optional<Key> input(std::uint8_t id, const std::uint8_t* data, std::size_t size);

private:
    struct Map;
    std::unique_ptr<Map> map;
};
} // namespace media_keys
