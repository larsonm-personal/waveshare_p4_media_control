#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawDenon(const Paint& p, const Face& f, const TapMap& taps) {
    drawRing(p, f.pages.receiver.ring, taps, f);
    drawReadout(p, f, f.pages.content().receiver, taps.ring.center);
}
} // namespace

Page denonPage(const Face& face) {
    auto taps = ringTaps(face.pages.receiver.ring, face);
    taps.ring = face.pages.receiver.regions;
    return {drawDenon, taps};
}
} // namespace puck::ui
