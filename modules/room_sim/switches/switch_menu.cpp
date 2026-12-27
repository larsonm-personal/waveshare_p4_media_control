#include "switch_menu.h"
#include <utility>

namespace sim {
using namespace puck;
namespace {
std::string duration(Millis ms) {
    return ms % 1000 ? std::to_string(ms) + " ms" : std::to_string(ms / 1000) + " s";
}
} // namespace

void SwitchMenu::configure(const SceneSet& room, OutletCatalog options, SceneDraft::Save save) {
    editor.configure(room, std::move(save));
    // Never present demo choices over an existing or invalid private map.
    picker.configure(std::move(options), room.switches.size(), room.switchLinks.empty());
}

void SwitchMenu::describe(const SceneSet& room, std::size_t slot) {
    uses.clear();
    uses.push_back({"Home Assistant", "Switch state  /  " + picker.status(room, slot), {}});
    for (const auto& guard : room.timing.guard) {
        if (guard.slot == slot)
            uses.push_back({"Receiver power guard",
                            "Off first  /  " + duration(room.timing.offLead) + " before standby",
                            {}});
    }

    auto add = [&](const std::string& title, const switch_plan::Phases& phases, bool suggestion) {
        Use item{title, {}, {}};
        auto phase = [&](const switch_plan::Targets& tasks, const char* when) {
            for (const auto& task : tasks) {
                if (task.slot != slot)
                    continue;
                const auto action = std::string(task.on ? "On " : "Off ") + when;
                if (!item.note.empty())
                    item.note += "  /  ";
                item.note += action;
                item.details.push_back({room.groups[task.group].label,
                                        action + (task.required ? "  /  Required" : "  /  Optional")});
                if (task.receiverOnMs)
                    item.details.push_back(
                        {"Receiver on", "At least " + duration(task.receiverOnMs) + " before switch on"});
            }
        };
        phase(phases.before, "before setup");
        phase(phases.afterRoute, "after routing");
        if (item.details.empty())
            return;
        const auto& role = room.switches[slot];
        item.details.insert(item.details.begin(),
                            MenuRow{role.label, suggestion ? "New scenes only" : role.id});
        uses.push_back(std::move(item));
    };
    const auto start = uses.size();
    for (const auto& target : room.targets)
        add(target.id == "off" ? "All off" : target.label, target.equipment.switches, false);
    if (uses.size() == start)
        uses.push_back({"No scene actions", "No explicit switch targets", {}});
    add("Scene template", room.newSceneDefaults, true);
}

void SwitchMenu::show(Face& face, const SceneSet& room) const {
    if (editor.active())
        return editor.show(face, room);
    if (picking())
        return picker.show(face, room.switches[*role].label);
    auto& menu = face.menu;
    menu = {};
    menu.title = !role ? "Switches" : !use ? room.switches[*role].label : uses[*use].title;
    for (int i = 0; i < ListWindow::visible && face.list.first + i < face.list.count; ++i) {
        const auto index = face.list.first + i;
        if (!role && index == int(room.switches.size())) {
            menu.rows[i] = editor.shortcut();
        } else if (!role) {
            const auto& item = room.switches[index];
            const auto status = picker.status(room, index);
            menu.rows[i] = {item.label, item.id + "  /  " + status, true, false, item.id};
        } else if (!use && index == 0 && picker.enabled()) {
            menu.rows[i] = picker.shortcut(*role);
        } else if (!use) {
            const auto& item = uses[index];
            menu.rows[i] = {item.title, item.note, !item.details.empty()};
        } else {
            menu.rows[i] = uses[*use].details[index];
        }
    }
}

void SwitchMenu::open(Face& face, const SceneSet& room) {
    role.reset();
    use.reset();
    settings = face.list;
    face.view = View::switches;
    face.list = {0, itemCount(room)};
    show(face, room);
}

void SwitchMenu::close(Face& face, View view) {
    editor.close();
    face.view = view;
    face.list = settings;
    face.menu = {};
    uses.clear();
}

const SceneDraft* SwitchMenu::press(Face& face, const SceneSet& room, Key key) {
    if (key == Key::scrollUp || key == Key::scrollDown) {
        scroll(face, room, key == Key::scrollUp ? -1 : 1);
        return nullptr;
    }
    if (key == Key::closeMenu || key == Key::home || key == Key::scenes) {
        close(face, key == Key::closeMenu ? View::settings : key == Key::home ? View::home : View::scenes);
        return nullptr;
    }
    if (editor.active()) {
        if (const auto* trial = editor.press(face, room, picker, key))
            return trial;
        if (!editor.active())
            face.list = {roleFirst, itemCount(room)};
    } else if (picking()) {
        if (picker.press(face, key)) {
            use.reset();
            face.list = {useFirst, int(uses.size())};
        }
    } else if (key == Key::back) {
        if (!role) {
            close(face, View::settings);
            return nullptr;
        }
        if (use) {
            use.reset();
            face.list = {useFirst, int(uses.size())};
        } else {
            role.reset();
            uses.clear();
            face.list = {roleFirst, itemCount(room)};
        }
    } else if (key >= Key::row1 && key <= Key::row4) {
        const int row = int(key) - int(Key::row1);
        if (!face.menu.rows[row].opens)
            return nullptr;
        if (!role) {
            roleFirst = face.list.first;
            if (roleFirst + row == int(room.switches.size()))
                editor.open(face);
            else {
                role = roleFirst + row;
                describe(room, *role);
                face.list = {0, int(uses.size())};
            }
        } else {
            useFirst = face.list.first;
            use = useFirst + row;
            if (picking())
                picker.open(face, *role);
            else
                face.list = {0, int(uses[*use].details.size())};
        }
    } else
        return nullptr;
    ++face.listRevision;
    show(face, room);
    return nullptr;
}

void SwitchMenu::scroll(Face& face, const SceneSet& room, int rows) const {
    face.list.scroll(rows);
    show(face, room);
}
} // namespace sim
