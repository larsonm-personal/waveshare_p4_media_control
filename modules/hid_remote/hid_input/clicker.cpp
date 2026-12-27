#include "clicker.h"
#include "input_report.h"

namespace media_keys {
struct Clicker::Map {
    InputReport report;
    std::uint8_t buttons[1]{}; // The parser retains a pointer to this storage.
    bool blocked = false;
    Key held = Key::up;

    bool configure(const std::uint8_t* bytes, std::size_t size) {
        auto target = hid::bitfield_ref(buttons);
        hid::BoolFields fields;
        fields.target = &target;
        fields.mask = hid::FLAG_FIELD_CONST | hid::FLAG_FIELD_RELATIVE;
        for (auto key : {Key::playPause, Key::next, Key::previous})
            fields.usages.push_back({hid::PAGE_CONSUMER, static_cast<std::uint16_t>(key), 0});

        hid::Collection app;
        app.type = hid::COLLECTION_TYPE_APPLICATION;
        app.usages = {{hid::PAGE_CONSUMER, hid::USAGE_CONSUMER_CONTROL, 0}};
        app.bools = {&fields};
        return report.configure(&app, bytes, size);
    }

    std::optional<Key> change() {
        if (buttons[0] == 0) {
            blocked = false;
            if (held == Key::up)
                return {};
            held = Key::up;
            return held;
        }
        // Don't interpret the tail of a chord as a fresh press.
        if (held != Key::up || blocked)
            return {};
        switch (buttons[0]) {
        case 1:
            held = Key::playPause;
            break;
        case 2:
            held = Key::next;
            break;
        case 4:
            held = Key::previous;
            break;
        default:
            blocked = true;
            return {};
        }
        return held;
    }
};

Clicker::Clicker() = default;
Clicker::~Clicker() = default;
Clicker::Clicker(Clicker&&) noexcept = default;
Clicker& Clicker::operator=(Clicker&&) noexcept = default;

bool Clicker::open(const std::uint8_t* descriptor, std::size_t size) {
    close();
    if (!descriptor || !size)
        return false;
    auto next = std::make_unique<Map>();
    if (!next->configure(descriptor, size))
        return false;
    map = std::move(next);
    return true;
}

void Clicker::close() {
    map.reset();
}

std::optional<Key> Clicker::input(std::uint8_t id, const std::uint8_t* data, std::size_t size) {
    if (!map || !map->report.parse(id, data, size))
        return {};
    return map->change();
}
} // namespace media_keys
