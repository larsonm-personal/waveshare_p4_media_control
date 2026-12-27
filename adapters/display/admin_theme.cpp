#include "admin_theme.h"
#include <cstdio>

namespace puck {
std::string AdminTheme::css() const {
    // Only typed RGB values and pixel counts cross into CSS.
    char vars[384];
    std::snprintf(vars, sizeof(vars),
                  "--fg:#%06X;--dim:#%06X;--accent:#%06X;--warning:#%06X;"
                  "--background:#%06X;--button:#%06X;--highlight:#%06X;--track:#%06X;"
                  "--on-accent:#%06X;--line:#%06X;"
                  "--label:%dpx;--scene:%dpx;--readout:%dpx;--radius:%dpx;--meter:%dpx;",
                  dial.text, dial.secondary, dial.accent, dial.warning, this->background, this->button,
                  this->highlight, this->track, this->onAccent, this->border, dial.labelSize, dial.sceneSize,
                  dial.readoutSize, dial.buttonRadius, dial.progressHeight);
    return vars;
}
} // namespace puck
