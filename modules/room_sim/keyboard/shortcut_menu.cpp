#include "shortcut_menu.h"
#include <key_names.h>
#include <home_actions.h>
#include <algorithm>

namespace sim {
using namespace puck;
using namespace page_config;
namespace {
struct KeyGroup {
    const char* name;
    unsigned first, last;
};
constexpr KeyGroup keys[] = {{"Numbers", 30, 39},       {"Letters", 4, 29},     {"Space and symbols", 40, 57},
                             {"Function keys", 58, 69}, {"Navigation", 70, 82}, {"Number pad", 83, 99},
                             {"Other keys", 100, 101}};

std::string title(std::string text) {
    std::replace(text.begin(), text.end(), '_', ' ');
    if (!text.empty() && text[0] >= 'a' && text[0] <= 'z')
        text[0] = char(text[0] - 'a' + 'A');
    return text;
}
std::string keyName(unsigned usage) {
    return title(std::string(keyboard::names[usage - keyboard::first]));
}
std::string modifier(Trigger t) {
    return std::string(t.ctrl ? "Ctrl" : "Alt") + (t.shift ? " + Shift" : "");
}
std::string chord(Trigger t) {
    return modifier(t) + " + " + keyName(t.usage);
}
std::string roleName(const std::map<std::string, std::string>& labels, const std::string& id) {
    const auto it = labels.find(id);
    return it == labels.end() ? id : it->second;
}
} // namespace

void ShortcutMenu::addHandsets(const Face& face) {
    if (!loadHandsets)
        return;
    handsets = loadHandsets();
    loadHandsets = {};
    for (size_t i = 0; i < handsetRoles.size(); ++i) {
        const auto* role = handsetRoles[i];
        const auto found = handsets.find(role);
        if (found == handsets.end())
            continue;
        Category section{face.pages.content().handsets.roles[i].label + " keys", {}};
        for (const auto& key : found->second)
            section.items.emplace_back(HandsetPress{role, key.id});
        actions.push_back(std::move(section));
    }
}

const HandsetChoice* ShortcutMenu::choice(const HandsetPress& ref) const {
    const auto found = handsets.find(ref.role);
    if (found == handsets.end())
        return nullptr;
    const auto& options = found->second;
    const auto key = std::find_if(options.begin(), options.end(),
                                  [&](const HandsetChoice& item) { return item.id == ref.button; });
    return key == options.end() ? nullptr : &*key;
}

std::string ShortcutMenu::describe(const HomeButton& binding) const {
    if (const auto* button = std::get_if<equipment_button::Button>(&binding)) {
        const auto& cmd = button->command;
        if (const auto* level = std::get_if<denon::Compression>(&cmd))
            return std::string("Compression ") + denon::name(*level);
        if (std::holds_alternative<equipment_button::ChooseCompression>(cmd))
            return "Choose compression";
        if (const auto* scene = std::get_if<equipment_button::LightingScene>(&cmd))
            return "Lights / " + roleName(sceneNames, scene->target);
        const auto& action = std::get<equipment_button::Accessory>(cmd);
        return roleName(switchNames, action.target) + (action.on ? " On" : " Off");
    }
    if (const auto* ir = std::get_if<ir_button::Button>(&binding))
        return "IR preview / " + ir->label;
    if (const auto* link = std::get_if<SceneLink>(&binding))
        return "Scene / " + sceneLabels.at(sceneSlot(link->key));
    if (const auto* ref = std::get_if<HandsetPress>(&binding)) {
        const auto* item = choice(*ref);
        return ref->role + " / " + ref->button + " - " + (item ? item->assignment : "Unavailable");
    }
    const auto key = std::get<Key>(binding);
    if (key == Key::fullRemote)
        return "Remote picker";
    if (const auto role = handsetSlot(key); role < handsetRoles.size())
        return std::string("Open remote / ") + handsetRoles[role];
    if (const auto* label = actionTitle(key))
        return label;
    const auto* name = actionText(key);
    return name ? title(name) : "Unavailable";
}

void ShortcutMenu::configure(Face& face, const SceneSet& room, const Shortcuts& shortcuts, Save save,
                             bool canListen, LoadKeys loadKeys) {
    *this = {};
    bindings = shortcuts;
    commit = std::move(save);
    loadHandsets = std::move(loadKeys);
    listeningAvailable = canListen;
    if (!face.hasShortcuts) {
        face.hasShortcuts = true;
        face.syncSettings();
    }
    using namespace equipment_button;
    Category receiver{"Denon", {}};
    for (const auto& option : compressionLevels)
        receiver.items.emplace_back(Button{option.value, {}});
    receiver.items.emplace_back(Button{ChooseCompression{}, {}});
    Category player{"Player", {}}, dial{"Dial and scenes", {}};
    for (const auto key : homeKeys) {
        if (key == Key::none)
            continue;
        if (key == Key::mute)
            receiver.items.emplace_back(key);
        else if (key == Key::scenes || key == Key::settings || key == Key::favorites)
            dial.items.emplace_back(key);
        else
            player.items.emplace_back(key);
    }
    for (size_t i = 1; i < room.targets.size(); ++i) {
        const auto& target = room.targets[i];
        sceneLabels.at(i - 1) = target.label;
        dial.items.emplace_back(SceneLink{target.id, sceneKeys.at(i - 1)});
    }

    dial.items.emplace_back(Key::home);
    dial.items.emplace_back(Key::pageBack);
    if (face.hasHandsets()) {
        dial.items.emplace_back(Key::fullRemote);
        for (const auto key : handsetKeys)
            if (face.homeAction(key) != Key::none)
                dial.items.emplace_back(key);
    }

    // The menu owns display names. Saved actions contain only the public role ID.
    Category ha{"Home Assistant", {}};
    for (const auto& role : room.switches) {
        if (role.guarded)
            continue;
        switchNames.emplace(role.id, role.label);
        for (bool on : {true, false})
            ha.items.emplace_back(Button{Accessory{role.id, on}, {}});
    }
    sceneNames = room.lighting;
    for (const auto& scene : sceneNames)
        ha.items.emplace_back(Button{LightingScene{scene.first}, {}});

    actions.push_back(std::move(receiver));
    if (!ha.items.empty())
        actions.push_back(std::move(ha));
    actions.push_back(std::move(player));
    actions.push_back(std::move(dial));
}

void ShortcutMenu::close(Face& face) {
    until = guideAt = 0;
    if (face.view == View::shortcuts) {
        face.view = previous;
        face.list = previousList;
        face.choices = {};
    }
    draft = {};
    step = Step::list;
}

void ShortcutMenu::show(Face& face, Step next) {
    addHandsets(face);
    if (face.view != View::shortcuts) {
        previous = face.view;
        previousList = face.list;
        face.view = View::shortcuts;
    }
    step = next;
    guideAt = 0;
    if (step != Step::listen)
        until = 0;
    ++face.listRevision;
    auto& list = face.choices;
    list = {};
    auto row = [&](const std::string& label, const std::string& note = {}) {
        list.rows.push_back({label, note, true});
    };
    switch (step) {
    case Step::list:
    case Step::guide:
        list.title = step == Step::list ? "Shortcuts" : "Hold Ctrl";
        if (step == Step::list)
            row("Add shortcut", listeningAvailable ? "Listen or choose keys" : "Choose keys manually");
        for (const auto& item : bindings)
            if (step == Step::list || item.trigger.ctrl)
                row(chord(item.trigger), describe(item.bind));
        if (list.rows.empty())
            row("No Ctrl shortcuts", "Add one in Settings");
        break;
    case Step::edit:
        list.title = "Edit shortcut";
        row(chord(draft.trigger), describe(draft.bind));
        row("Change action");
        row("Change keys");
        row("Remove shortcut");
        break;
    case Step::trigger:
        list.title = "Choose keys";
        if (listeningAvailable)
            row("Listen", "Press a combination");
        row("Choose manually", "No keyboard needed");
        break;
    case Step::listen:
        list.title = "Listening";
        list.back = "Cancel";
        row("Press Ctrl or Alt", "Then press one key");
        row("Shift is optional", "No device commands");
        row("Waiting for keys", "Stops after 10 seconds");
        break;
    case Step::modifier:
        list.title = "Modifier";
        for (int i = 0; i < 4; ++i)
            row(modifier({0, i % 2 == 0, i >= 2}));
        break;
    case Step::group:
        list.title = "Key group";
        for (const auto& set : keys)
            row(set.name);
        break;
    case Step::key:
        list.title = "Main key";
        for (auto id = keys[group].first; id <= keys[group].last; ++id)
            row(keyName(id));
        break;
    case Step::device:
        list.title = "Pick device";
        for (const auto& section : actions)
            row(section.label, chord(draft.trigger));
        break;
    case Step::action:
        list.title = actions[group].label;
        for (const auto& item : actions[group].items) {
            if (const auto* ref = std::get_if<HandsetPress>(&item)) {
                const auto* key = choice(*ref);
                row(key ? key->label : ref->button, key ? key->assignment : "Unavailable");
                continue;
            }
            const auto* link = std::get_if<SceneLink>(&item);
            row(describe(item), link ? link->id : "");
        }
        break;
    case Step::conflict:
        list.title = "Already used";
        row("Current", describe(bindings[duplicate].bind));
        row("New", describe(draft.bind));
        row("Keep existing");
        row("Replace", chord(draft.trigger));
        break;
    case Step::review:
    case Step::remove:
        list.title = step == Step::review ? "Review" : "Remove?";
        row(chord(draft.trigger), describe(draft.bind));
        row("Cancel");
        row(step == Step::review ? "Save shortcut" : "Confirm removal");
        break;
    }
    face.list = {0, int(list.rows.size())};
}

void ShortcutMenu::review(Face& face) {
    const auto match = findShortcut(bindings, draft.trigger);
    duplicate = size_t(match - bindings.begin());
    show(face, duplicate < bindings.size() && duplicate != editing ? Step::conflict : Step::review);
}

void ShortcutMenu::save(Face& face) {
    auto next = bindings;
    if (step == Step::remove)
        next.erase(next.begin() + editing);
    else if (duplicate < bindings.size()) {
        next[duplicate] = draft;
        if (editing < next.size() && editing != duplicate)
            next.erase(next.begin() + editing);
    } else if (editing < bindings.size())
        next[editing] = draft;
    else
        next.push_back(draft);
    if (!commit(next)) {
        face.choices.title = "Save failed";
        return;
    }
    bindings = std::move(next);
    show(face, Step::list);
}

void ShortcutMenu::back(Face& face) {
    switch (step) {
    case Step::guide:
    case Step::list:
        return close(face);
    case Step::listen:
    case Step::modifier:
        return show(face, Step::trigger);
    case Step::group:
        return show(face, Step::modifier);
    case Step::key:
        return show(face, Step::group);
    case Step::action:
        return show(face, Step::device);
    default:
        return show(face, Step::list);
    }
}

void ShortcutMenu::choose(Face& face, size_t row, Millis now) {
    switch (step) {
    case Step::list:
        editing = row == 0 ? bindings.size() : row - 1;
        draft = row == 0 ? Shortcut{} : bindings[editing];
        show(face, row == 0 ? Step::trigger : Step::edit);
        break;
    case Step::edit:
        if (row == 1)
            show(face, Step::device);
        if (row == 2)
            show(face, Step::trigger);
        if (row == 3)
            show(face, Step::remove);
        break;
    case Step::trigger:
        if (listeningAvailable && row == 0) {
            show(face, Step::listen);
            until = now + 10000;
        } else
            show(face, Step::modifier);
        break;
    case Step::modifier:
        draft.trigger = {0, row % 2 == 0, row >= 2};
        show(face, Step::group);
        break;
    case Step::group:
        group = row;
        show(face, Step::key);
        break;
    case Step::key:
        draft.trigger.usage = std::uint8_t(keys[group].first + row);
        if (editing < bindings.size())
            review(face);
        else
            show(face, Step::device);
        break;
    case Step::device:
        group = row;
        show(face, Step::action);
        break;
    case Step::action:
        draft.bind = actions[group].items[row];
        review(face);
        break;
    case Step::conflict:
        if (row == 2)
            show(face, Step::list);
        if (row == 3)
            show(face, Step::review);
        break;
    case Step::review:
    case Step::remove:
        if (row == 1)
            show(face, Step::list);
        if (row == 2)
            save(face);
        break;
    default:
        break;
    }
}

bool ShortcutMenu::press(Face& face, Key key, Millis now) {
    if (key == Key::shortcuts && face.hasShortcuts && face.view == View::settings) {
        show(face, Step::list);
        return true;
    }
    if (face.view != View::shortcuts)
        return false;
    if (key == Key::closeMenu)
        close(face);
    else if (key == Key::back)
        back(face);
    else if (key == Key::scrollUp || key == Key::scrollDown)
        face.list.scroll(key == Key::scrollDown ? 1 : -1);
    else if (key >= Key::row1 && key <= Key::row5) {
        const auto row = face.selectedRow(key);
        if (row >= 0)
            choose(face, row, now);
    }
    return true;
}

bool ShortcutMenu::capture(Face& face, Trigger trigger) {
    guideAt = 0;
    if (face.view != View::shortcuts)
        return false;
    if (step == Step::guide) {
        close(face);
        return false;
    }
    if (step == Step::listen && trigger.usage >= keyboard::first && trigger.usage <= 0x65) {
        draft.trigger = trigger;
        if (editing < bindings.size())
            review(face);
        else
            show(face, Step::device);
    }
    return true;
}

void ShortcutMenu::guide(Face& face, bool open) {
    guideAt = 0;
    if (!open) {
        if (face.view == View::shortcuts && step == Step::guide)
            close(face);
        return;
    }
    if (!face.hasShortcuts || face.screen != Screen::awake || face.restore == Restore::confirm ||
        (!face.onRing() && face.view != View::scenes && face.view != View::keypad &&
         face.view != View::settings))
        return;
    show(face, Step::guide);
}

void ShortcutMenu::control(Face& face, bool down, Millis now) {
    if (!down)
        guide(face, false);
    else if (!face.choiceList())
        guideAt = now + 400;
}

bool ShortcutMenu::tick(Face& face, Millis now) {
    if (guideAt && now >= guideAt) {
        guide(face, true);
        return true;
    }
    if (face.view != View::shortcuts)
        return false;
    if (face.screen != Screen::awake) {
        close(face);
        return true;
    }
    if (!until || now < until)
        return false;
    show(face, Step::trigger);
    face.choices.title = "Timed out";
    return true;
}
} // namespace sim
