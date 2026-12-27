#include "fixture.local.h"
#include "surface.h"
#include <cstdio>

// Exercise the dial with only the compiled pack. No JSON, journal or catalog.
int main() {
    using namespace puck;
    Face face;
    for (std::size_t i = 0; i < irKeys.size(); ++i)
        if (const auto* binding = ir_pack::findHome(i))
            face.setIrButton(i, binding->label);
    static dial_test::Surface::Frame frame;
    Key pressed = Key::none;
    dial_test::Surface screen(frame, [&](Key key) { pressed = key; });
    screen.show(face);
    auto tap = [&](const char* command, Key expected, const char* name) {
        pressed = Key::none;
        screen.touchCommand(command);
        if (pressed != expected)
            return false;
        if (!name)
            return true;
        const auto slot = irSlot(pressed);
        const auto* entry = ir_pack::findHome(slot);
        return entry && face.pages.home.labels[slot] == entry->label && entry->button == ir_pack::find(name);
    };
    if (!tap("t 233 55", Key::irTop, "disc.menu") || !tap("t 55 233", Key::irLeft, "disc.back") ||
        !tap("t 233 411", Key::scenes, nullptr)) {
        std::puts("IR Home taps failed");
        return 1;
    }
    std::puts("IR Home taps passed");
    return 0;
}
