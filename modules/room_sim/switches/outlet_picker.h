#pragma once
#include <puck.h>
#include <functional>
#include <optional>
#include <vector>

namespace sim {
struct SceneSet;
// Index into the original list, even after filtering. No outlet means unlink.
using Outlet = std::optional<std::size_t>;
struct OutletCatalog {
    std::vector<std::string> labels;
    std::vector<Outlet> assigned; // One entry per role.
    // Apply only if the current assignment still matches the previous one.
    std::function<bool(std::size_t role, Outlet previous, Outlet next)> save;
};

// The picker has no equipment interface. A demo changes only its own catalog.
class OutletPicker {
public:
    void configure(OutletCatalog options, std::size_t roleCount, bool allowDemo);
    bool enabled() const { return !catalog.labels.empty(); }
    std::string status(const SceneSet& room, std::size_t slot) const;
    puck::MenuRow shortcut(std::size_t slot) const;
    void open(puck::Face& face, std::size_t slot);
    void show(puck::Face& face, const std::string& roleLabel) const;
    // Return true when the role page should be shown again.
    bool press(puck::Face& face, puck::Key key);

private:
    OutletCatalog catalog;
    std::size_t role = 0;
    std::vector<Outlet> choices;
    std::optional<int> selected;
    int first = 0, confirmRow = 0;
    bool failed = false;
    std::string name(Outlet index) const;
};
} // namespace sim
