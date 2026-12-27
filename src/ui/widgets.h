#pragma once
#include "paint.h"
#include "touch.h"

namespace puck::ui {
TapMap ringTaps(const ButtonSet& buttons, const Face& face);
void drawRing(const Paint& p, const ButtonSet& buttons, const TapMap& taps, const Face& face);
void drawListFrame(const Paint& p, const Face& face, const std::string& title, const std::string& back);
using DrawRow = void (*)(const Paint& p, const Face& face, int index, int y);
void drawListRows(const Paint& p, const Face& face, DrawRow row);
void drawDivider(const Paint& p, const Readout& slot);
inline void drawDivider(const Paint& p, int top, int width) {
    drawDivider(p, {0, top, width});
}
void drawNav(const Paint& p, const Rectangle& bar, const char* text);
void drawLevel(const Paint& p, const Face& face, const LevelLayout& layout, int center = hub);
void drawProgress(const Paint& p, const Face& face, const ProgressLayout& layout);
void drawReadout(const Paint& p, const Face& face, const ReceiverLayout& layout, int center = hub);
} // namespace puck::ui
