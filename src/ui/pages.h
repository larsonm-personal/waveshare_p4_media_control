#pragma once
#include "touch.h"
#include "paint.h"

namespace puck::ui {
// Drawing and input use the same snapshot until the next update.
struct Page {
    using Draw = void (*)(const Paint&, const Face&, const TapMap&);
    Draw draw = nullptr;
    TapMap taps;
};

Page pageFor(const Face& face);
Page playerPage(const Face& face);
Page remotePage(const Face& face);
Page keypadPage(const Face& face);
Page scenesPage(const Face& face);
Page settingsPage(const Face& face);
Page networkPage(const Face& face);
Page choicesPage(const Face& face);
Page browserPage(const Face& face);
Page denonPage(const Face& face);
Page stepPage(const Face& face);
Page observerPage(const Face& face);
Page playbackPage();
} // namespace puck::ui
