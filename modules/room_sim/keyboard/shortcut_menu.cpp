#include "shortcut_menu.h"
#include <puck_shortcut.inc>
#include <puck_menu.inc>
#include <key_names.h>
#include <home_actions.h>
#include <algorithm>
#include <iterator>

namespace sim {
using namespace puck;
using namespace page_config;
namespace {
constexpr auto& keys = page_config::keyboard::groups;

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

void ShortcutMenu::install(const Shortcuts& shortcuts) {
    *this = {};
    bindings = shortcuts;
    indexKeys();
}

const HomeButton* ShortcutMenu::find(abi::Session& owner, const Face& face, Trigger trigger) const {
    const auto i = abi::findShortcut(owner, face, codes, trigger);
    return i == UINT32_MAX ? nullptr : &bindings.at(i).bind;
}

void ShortcutMenu::configure(abi::Session& owner, Face& face, const SceneSet& room,
                             const Shortcuts& shortcuts, Save save, bool canListen, LoadKeys loadKeys) {
    install(shortcuts);
    session = &owner;
    page = abi::shortcut(*session, face, codes, canListen, PK_SHORTCUT_CLOSE);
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
            if (abi::homeKey(owner, face, key) != Key::none)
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

void ShortcutMenu::indexKeys() {
    codes.clear();
    codes.reserve(bindings.size());
    std::transform(bindings.begin(), bindings.end(), std::back_inserter(codes),
                   [](const auto& binding) { return abi::shortcutCode(binding.trigger); });
}

Shortcut ShortcutMenu::draft() const {
    auto result = abi::shortcutDraft(page, bindings);
    if (page.selected != UINT32_MAX)
        result.bind = actions.at(page.group).items.at(page.selected);
    return result;
}

bool ShortcutMenu::input(Face& face, uint32_t event, uint32_t value, Millis now) {
    if (!session)
        return false;
    const auto update = [&](uint32_t kind, uint32_t arg) {
        page = abi::shortcut(*session, face, codes, listeningAvailable, kind, arg, now);
    };
    update(event, value);
    if (page.change == PK_EDITOR_RESULT_SAVE) {
        auto next = abi::shortcutWrite(page, bindings, draft());
        const bool accepted = commit(next);
        if (accepted) {
            bindings = std::move(next);
            indexKeys();
        }
        update(PK_SHORTCUT_SAVED, accepted);
    }
    if (page.change == PK_EDITOR_RESULT_FAILED)
        face.choices.title = "Save failed";
    else if (page.change != PK_EDITOR_RESULT_SAME) {
        show(face);
        if (page.change == PK_EDITOR_RESULT_EXPIRED)
            face.choices.title = "Timed out";
    }
    return page.change != PK_EDITOR_RESULT_SAME;
}

void ShortcutMenu::show(Face& face) {
    if (page.stage == PK_EDITING_CLOSED) {
        if (face.view == View::shortcuts) {
            face.view = previous;
            face.list = previousList;
            face.choices = {};
        }
        return;
    }
    addHandsets(face);
    if (face.view != View::shortcuts) {
        previous = face.view;
        previousList = face.list;
        face.view = View::shortcuts;
    }
    const auto step = page.stage;
    const auto group = page.group;
    const auto current = draft();
    ++face.listRevision;
    auto& list = face.choices;
    list = {};
    auto row = [&](const std::string& label, const std::string& note = {}) {
        list.rows.push_back({label, note, true});
    };
    switch (step) {
    case PK_EDITING_LIST:
    case PK_EDITING_GUIDE:
        list.title = step == PK_EDITING_LIST ? "Shortcuts" : "Hold Ctrl";
        if (step == PK_EDITING_LIST)
            row("Add shortcut", listeningAvailable ? "Listen or choose keys" : "Choose keys manually");
        for (const auto& item : bindings)
            if (step == PK_EDITING_LIST || item.trigger.ctrl)
                row(chord(item.trigger), describe(item.bind));
        if (list.rows.empty())
            row("No Ctrl shortcuts", "Add one in Settings");
        break;
    case PK_EDITING_EDIT:
        list.title = "Edit shortcut";
        row(chord(current.trigger), describe(current.bind));
        row("Change action");
        row("Change keys");
        row("Remove shortcut");
        break;
    case PK_EDITING_TRIGGER:
        list.title = "Choose keys";
        if (listeningAvailable)
            row("Listen", "Press a combination");
        row("Choose manually", "No keyboard needed");
        break;
    case PK_EDITING_LISTEN:
        list.title = "Listening";
        list.back = "Cancel";
        row("Press Ctrl or Alt", "Then press one key");
        row("Shift is optional", "No device commands");
        row("Waiting for keys", "Stops after 10 seconds");
        break;
    case PK_EDITING_MODIFIER:
        list.title = "Modifier";
        for (int i = 0; i < 4; ++i)
            row(modifier({0, i % 2 == 0, i >= 2}));
        break;
    case PK_EDITING_GROUP:
        list.title = "Key group";
        for (const auto& set : keys)
            row(set.name);
        break;
    case PK_EDITING_KEY:
        list.title = "Main key";
        for (auto id = keys[group].first; id <= keys[group].last; ++id)
            row(keyName(id));
        break;
    case PK_EDITING_DEVICE:
        list.title = "Pick device";
        for (const auto& section : actions)
            row(section.label, chord(current.trigger));
        break;
    case PK_EDITING_ACTION:
        list.title = actions.at(group).label;
        for (const auto& item : actions.at(group).items) {
            if (const auto* ref = std::get_if<HandsetPress>(&item)) {
                const auto* key = choice(*ref);
                row(key ? key->label : ref->button, key ? key->assignment : "Unavailable");
                continue;
            }
            const auto* link = std::get_if<SceneLink>(&item);
            row(describe(item), link ? link->id : "");
        }
        break;
    case PK_EDITING_CONFLICT:
        list.title = "Already used";
        row("Current", describe(bindings.at(page.duplicate).bind));
        row("New", describe(current.bind));
        row("Keep existing");
        row("Replace", chord(current.trigger));
        break;
    case PK_EDITING_REVIEW:
    case PK_EDITING_REMOVE:
        list.title = step == PK_EDITING_REVIEW ? "Review" : "Remove?";
        row(chord(current.trigger), describe(current.bind));
        row("Cancel");
        row(step == PK_EDITING_REVIEW ? "Save shortcut" : "Confirm removal");
        break;
    }
    face.list = {0, int(list.rows.size())};
}

void ShortcutMenu::close(Face& face) {
    input(face, PK_SHORTCUT_CLOSE);
}

bool ShortcutMenu::press(Face& face, Key key, Millis now) {
    if (key == Key::shortcuts && face.hasShortcuts && face.view == View::settings)
        return input(face, PK_SHORTCUT_OPEN);
    if (face.view != View::shortcuts)
        return false;
    if (key == Key::closeMenu)
        close(face);
    else if (key == Key::back)
        input(face, PK_SHORTCUT_BACK);
    else if (key == Key::scrollUp || key == Key::scrollDown)
        face.list.scroll(key == Key::scrollDown ? 1 : -1);
    else if (key >= Key::row1 && key <= Key::row5) {
        const auto row = face.selectedRow(key);
        if (row >= 0 && size_t(row) < face.choices.rows.size())
            input(face, PK_SHORTCUT_SELECT, uint32_t(row), now);
    }
    return true;
}

bool ShortcutMenu::capture(Face& face, Trigger trigger) {
    if (trigger.usage < keyboard::first || trigger.usage >= keyboard::first + std::size(keyboard::names))
        return face.view == View::shortcuts;
    input(face, PK_SHORTCUT_CAPTURE, abi::shortcutCode(trigger));
    return page.consumed;
}

void ShortcutMenu::guide(Face& face, bool open) {
    input(face, PK_SHORTCUT_GUIDE, open);
}

void ShortcutMenu::control(Face& face, bool down, Millis now) {
    input(face, PK_SHORTCUT_CONTROL, down, now);
}

bool ShortcutMenu::tick(Face& face, Millis now) {
    if ((page.deadline && page.deadline <= now) ||
        (face.view == View::shortcuts && face.screen != Screen::awake))
        return input(face, PK_SHORTCUT_TICK, 0, now);
    return false;
}
} // namespace sim
