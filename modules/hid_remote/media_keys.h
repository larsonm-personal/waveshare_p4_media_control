#pragma once
#include <array>
#include <cstdint>

namespace media_keys {
// One application-assigned token per output connection. Zero means no route.
// Do not use raw BLE handles here (zero can be a valid handle).
using Link = std::uint16_t;

// Decoded Consumer page (0x0c) usages, independent of a keypad's report layout.
enum class Key : std::uint16_t { up = 0, playPause = 0xcd, next = 0xb5, previous = 0xb6 };

// Two Consumer Control input characteristics. Each Report Reference carries
// its ID separately from the one-byte HID over GATT payload.
inline constexpr std::uint8_t reportId = 1;
inline constexpr std::uint8_t navigationId = 2;
inline constexpr std::uint8_t reportMap[] = {
    0x05, 0x0c,
    0x09, 0x01,
    0xa1, 0x01, // Consumer Control application
    0x85, reportId,
    0x15, 0,
    0x25, 1, // media, logical range 0..1
    0x09, 0xcd,
    0x09, 0xb5,
    0x09, 0xb6, // Play/Pause, Next, Previous
    0x75, 1,
    0x95, 3,
    0x81, 0x02, // three buttons
    0x75, 5,
    0x95, 1,
    0x81, 0x03,
    0xc0, // five bits of padding, end collection

    0x05, 0x0c,
    0x09, 0x01,
    0xa1, 0x01, // Consumer Control application
    0x85, navigationId,
    0x15, 0,
    0x25, 1, // navigation, logical range 0..1
    0x09, 0x42,
    0x09, 0x43,
    0x09, 0x44,
    0x09, 0x45, // Menu Up, Down, Left, Right
    0x09, 0x41, // Menu Pick
    0x0a, 0x24,
    0x02, // AC Back
    0x0a, 0x23,
    0x02, // AC Home
    0x75, 1,
    0x95, 7,
    0x81, 0x02, // seven buttons
    0x95, 1,
    0x81, 0x03,
    0xc0, // one bit of padding, end collection
};

struct Report {
    Link link = 0;
    Key key = Key::up;
    explicit operator bool() const { return link != 0; }
    std::uint8_t payload() const;
};

class Router {
public:
    // Dispatch nonempty results in order. On loss, discard reports for
    // the dead connection. Initialize each new subscription with all keys up.
    Report route(Link next);
    Report keypad(Key key); // Also pass Key::up when the keypad disconnects.
    std::array<Report, 2> tap(Key key) const;
    Link destination() const { return output; }
    bool held() const { return down; }

private:
    Link output = 0;
    bool down = false;
    bool sent = false;
};
} // namespace media_keys
