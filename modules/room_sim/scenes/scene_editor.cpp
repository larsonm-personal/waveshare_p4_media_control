#include "scene_editor.h"
#include <algorithm>
#include <utility>

namespace sim {
using namespace puck;
namespace {
std::string selected(const SceneSet& room, const switch_plan::GroupList& refs) {
    if (refs.empty())
        return "None";
    if (refs.size() == 1)
        return room.groups[refs.front()].label;
    return std::to_string(refs.size()) + " sub-scenes";
}

MenuRow option(const SceneSet& room, const SceneDraft& draft, bool before, std::size_t index) {
    const auto& name = room.groups[index].label;
    const auto& refs = draft.groups(before);
    if (std::find(refs.begin(), refs.end(), index) != refs.end())
        return {name, "Selected  /  Tap to remove", true};
    using switch_plan::PhaseError;
    switch (draft.canAdd(room, before, index)) {
    case PhaseError::delayed:
        return {name, "Needs receiver on after routing"};
    case PhaseError::guarded:
        return {name, "Blocked by receiver guard"};
    case PhaseError::conflict:
        return {name, "Conflicts with selection"};
    default:
        return {name, "Tap to add", true};
    }
}
} // namespace

void SceneEditor::configure(const SceneSet& room, SceneDraft::Save writer) {
    *this = {};
    save = std::move(writer);
    groupCount = int(room.groups.size());
    if (!groupCount)
        return;
    for (std::size_t i = 1; i < room.targets.size(); ++i)
        if (room.targets[i].equipment.receiver == av::Goal::on)
            sources.push_back(i);
}

MenuRow SceneEditor::shortcut() const {
    if (draft.started())
        return {"Resume draft", draft.label(), true};
    return {"New scene", "Use a receiver preset", true};
}

void SceneEditor::go(Face& face, Page next, int first) {
    page = next;
    int count = 0;
    switch (page) {
    case Page::sources:
        count = int(sources.size());
        break;
    case Page::edit:
        count = 4;
        break;
    case Page::before:
    case Page::after:
        count = groupCount;
        break;
    case Page::review:
        count = int(summary.size()) + 2 + bool(save);
        break;
    case Page::discard:
        count = 2;
        break;
    case Page::closed:
        return;
    }
    face.list = {first, count};
}

void SceneEditor::open(Face& face) {
    go(face, draft.started() ? Page::edit : Page::sources);
}

void SceneEditor::review(const SceneSet& room, const OutletPicker& picker) {
    summary.clear();
    const auto target = draft.target(room);
    auto add = [&](const switch_plan::Targets& tasks, const char* when) {
        for (const auto& task : tasks) {
            const auto& role = room.switches[task.slot];
            summary.push_back({role.label + "  /  " + picker.status(room, task.slot),
                               std::string(when) + (task.on ? "  /  On" : "  /  Off") +
                                   (task.required ? "  /  Required" : "  /  Optional")});
        }
    };
    add(target.equipment.switches.before, "Before");
    add(target.equipment.switches.afterRoute, "After route");
    if (summary.empty())
        summary.push_back({"No switch actions", "Receiver guard still applies"});
}

void SceneEditor::show(Face& face, const SceneSet& room) const {
    auto& menu = face.menu;
    menu = {};
    const int first = face.list.first;
    switch (page) {
    case Page::sources:
        menu.title = "Choose source";
        for (std::size_t i = 0; i < sources.size(); ++i)
            menu.rows[i] = {room.targets[sources[i]].label, "Copy route and audio", true};
        break;
    case Page::edit:
        menu.title = "Scene draft";
        menu.rows[0] = {"Source", room.targets[draft.sourceIndex()].label, true};
        menu.rows[1] = {"Before", selected(room, draft.groups(true)), true};
        menu.rows[2] = {"After route", selected(room, draft.groups(false)), true};
        menu.rows[3] = {"Review draft", "Check switches and try", true};
        break;
    case Page::before:
    case Page::after:
        menu.title = page == Page::before ? "Before" : "After route";
        for (int i = 0; i < ListWindow::visible && first + i < groupCount; ++i)
            menu.rows[i] = option(room, draft, page == Page::before, first + i);
        break;
    case Page::review:
        menu.title = "Review draft";
        for (int i = 0; i < ListWindow::visible && first + i < face.list.count; ++i) {
            const int index = first + i;
            auto& row = menu.rows[i];
            if (index == 0)
                row = {"Try draft", "Simulate " + room.targets[draft.sourceIndex()].label, true};
            else if (index == 1 && save) {
                if (file == File::saved)
                    row = {"Draft saved", "scene-draft.local.json"};
                else if (file == File::exported)
                    row = {"Draft ready", "Download in monitor"};
                else
                    row = {file == File::failed ? "Save failed. Retry" : "Save draft JSON",
                           "Replace last export", true, true};
            } else if (index == face.list.count - 1)
                row = {"Discard draft", "Start over next time", true};
            else
                row = summary[index - 1 - bool(save)];
        }
        break;
    case Page::discard:
        menu.title = "Discard draft?";
        menu.rows[0] = {draft.label(), "Clear this session's edits"};
        menu.rows[1] = {"Confirm discard", "Saved files stay intact", true, true};
        break;
    case Page::closed:
        break;
    }
}

const SceneDraft* SceneEditor::press(Face& face, const SceneSet& room, const OutletPicker& picker, Key key) {
    if (key == Key::back) {
        if (page == Page::edit || !draft.started())
            close();
        else if (page == Page::discard)
            go(face, Page::review, reviewFirst);
        else
            go(face, Page::edit);
        return nullptr;
    }
    if (key < Key::row1 || key > Key::row4)
        return nullptr;
    const int row = int(key) - int(Key::row1);
    if (!face.menu.rows[row].opens)
        return nullptr;
    const int index = face.list.first + row;
    switch (page) {
    case Page::sources:
        draft.choose(room, sources[index]);
        file = File::ready;
        go(face, Page::edit);
        break;
    case Page::edit:
        if (row == 0)
            go(face, Page::sources);
        else if (row == 1)
            go(face, Page::before);
        else if (row == 2)
            go(face, Page::after);
        else {
            review(room, picker);
            go(face, Page::review);
        }
        break;
    case Page::before:
    case Page::after:
        if (draft.toggle(room, page == Page::before, index))
            file = File::ready;
        break;
    case Page::review:
        if (index == 0)
            return &draft;
        if (index == 1 && save)
            file = save(room, draft);
        else {
            reviewFirst = face.list.first;
            go(face, Page::discard);
        }
        break;
    case Page::discard:
        draft = {};
        summary.clear();
        close();
        break;
    case Page::closed:
        break;
    }
    return nullptr;
}
} // namespace sim
