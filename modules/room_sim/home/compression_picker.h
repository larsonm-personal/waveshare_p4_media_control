#pragma once
#include "equipment_actions.h"
#include <puck.h>
#include <vector>

namespace sim {
// The list stays in the same order while the reported level changes.
class CompressionPicker {
public:
    void openChoices(puck::Face& face, const denon::Reading& reading);
    std::optional<denon::Compression> selection(puck::Face& face, puck::Key key,
                                                const denon::Reading* reading);
    bool refreshChoices(puck::Face& face, const denon::Reading* reading) const;

private:
    struct Picker {
        CompressionSource source;
        std::vector<denon::Compression> values;
    };
    std::optional<Picker> picker;
};
} // namespace sim
