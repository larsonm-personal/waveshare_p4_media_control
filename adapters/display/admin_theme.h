#pragma once
#include <ui/theme.h>
#include <string>

namespace puck {
// The dial's optional fills vary by page. Resolve the ones for administration
// once, so the LVGL controls and the web page use exactly the same palette.
struct AdminTheme {
    Theme dial;
    Ink background = dial.background.value_or(0x0d1820);
    Ink button = dial.button.value_or(0x213745);
    Ink highlight = dial.highlight.value_or(0x204344);
    Ink track = dial.track.value_or(0x283946);
    Ink onAccent = dial.onAccent.value_or(0x0a2026);
    Ink border = dial.border.value_or(0x324854);

    std::string css() const;
};
} // namespace puck
