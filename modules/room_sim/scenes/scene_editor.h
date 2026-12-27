#pragma once
#include "switches/outlet_picker.h"
#include "scene_draft.h"

namespace sim {
// One session draft survives leaving Settings and running a trial. Only
// creation, discard and a wheel reset change the lifetime of its template.
class SceneEditor {
public:
    void configure(const SceneSet& room, SceneDraft::Save writer);
    bool available() const { return !sources.empty(); }
    bool active() const { return page != Page::closed; }
    puck::MenuRow shortcut() const;
    void open(puck::Face& face);
    void close() { page = Page::closed; }
    void show(puck::Face& face, const SceneSet& room) const;
    // Only the explicit trial action returns a request to the caller.
    const SceneDraft* press(puck::Face& face, const SceneSet& room, const OutletPicker& picker,
                            puck::Key key);

private:
    enum class Page { closed, sources, edit, before, after, review, discard };
    Page page = Page::closed;
    SceneDraft draft;
    SceneDraft::Save save;
    using File = SceneDraft::Result;
    File file = File::ready;
    std::vector<std::size_t> sources;
    std::vector<puck::MenuRow> summary;
    int groupCount = 0, reviewFirst = 0;
    void review(const SceneSet& room, const OutletPicker& picker);
    void go(puck::Face& face, Page next, int first = 0);
};
} // namespace sim
