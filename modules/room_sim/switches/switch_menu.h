#pragma once
#include "outlet_picker.h"
#include "scenes/scene_editor.h"
#include "scenes/scene_target.h"
#include <optional>

namespace sim {
// Inspect the same resolved targets the worker uses. Only the selected
// switch needs a list of uses. Back restores the scroll position at each level.
class SwitchMenu {
public:
    void configure(const SceneSet&, OutletCatalog = {}, SceneDraft::Save = {});
    void open(puck::Face& face, const SceneSet& room);
    const SceneDraft* press(puck::Face& face, const SceneSet& room, puck::Key key);
    void close(puck::Face& face, puck::View view);
    void scroll(puck::Face& face, const SceneSet& room, int rows) const;

private:
    struct Use {
        std::string title, note;
        std::vector<puck::MenuRow> details;
    };
    std::vector<Use> uses;
    OutletPicker picker;
    SceneEditor editor;
    int itemCount(const SceneSet& room) const { return int(room.switches.size()) + editor.available(); }
    std::optional<int> role, use;
    bool picking() const { return use == 0 && picker.enabled(); }
    puck::ListWindow settings;
    int roleFirst = 0, useFirst = 0;
    void describe(const SceneSet& room, std::size_t slot);
    void show(puck::Face& face, const SceneSet& room) const;
};
} // namespace sim
