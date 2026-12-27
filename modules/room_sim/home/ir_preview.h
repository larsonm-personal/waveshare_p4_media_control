#pragma once
#include "output_log.h"
#include <array>
#include <optional>

namespace sim {
// Offline Home buttons. Only public catalog keys have a reference for the log.
class IrPreview {
public:
    void bind(puck::Face& face, std::size_t slot, const std::string& label, const std::string& catalog) {
        face.setIrButton(slot, label);
        references[slot] = catalog;
        dismiss();
    }

    void dismiss() { selected.reset(); }
    bool active(puck::Millis now) const { return selected && now < until; }
    puck::Millis noticeRemaining(puck::Millis now) const { return active(now) ? until - now : 0; }

    void press(const puck::Face& face, puck::Key key, puck::Millis now, const puck::OutputLog& log) {
        const auto slot = puck::irSlot(key);
        if (face.view != puck::View::home || slot >= references.size() || face.pages.home.ring[slot] != key ||
            face.pages.home.labels[slot].empty())
            return;
        selected = slot;
        until = now + 3500;
        const auto& ref = references[slot];
        log.line(now, std::string("IR preview (") + puck::homeSlots[slot] + ")  " +
                          (ref.empty() ? "Private frame" : ref) + "  /  No signal sent");
    }

    // A host with a side panel can show more detail for the same slot.
    std::optional<std::size_t> show(puck::Face& face, puck::Millis now) const {
        if (!active(now) || face.view != puck::View::home || !face.notice.empty())
            return {};
        face.notice = "IR preview  /  " + face.pages.home.labels[*selected];
        return selected;
    }

private:
    std::array<std::string, 4> references;
    std::optional<std::size_t> selected;
    puck::Millis until = 0;
};
} // namespace sim
