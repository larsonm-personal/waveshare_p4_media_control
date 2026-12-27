#pragma once
#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>

namespace media_keys {
// Keyboard/Keypad page (0x07), with left and right modifiers folded together.
// An ambiguous report (several main keys or rollover) is never a release.
struct KeyboardState {
    std::uint8_t usage = 0;
    bool ctrl = false, shift = false, alt = false, gui = false;
    bool ambiguous = false;
};

// One trusted keyboard. Pairing, shortcuts and destinations belong to the caller.
class Keyboard {
public:
    Keyboard();
    ~Keyboard();
    bool open(const std::uint8_t* descriptor, std::size_t size);
    void close();
    std::optional<KeyboardState> input(std::uint8_t id, const std::uint8_t* data, std::size_t size);

private:
    struct Map;
    std::unique_ptr<Map> map;
};

enum class Press { none, plain, shortcut };

class KeyPressMatcher {
public:
    // Start a new connection or end setup by waiting for all keys up.
    void reset() { blocked = true; }
    Press classify(const KeyboardState& keys);

private:
    bool blocked = true;
    bool held = false;
};
} // namespace media_keys
