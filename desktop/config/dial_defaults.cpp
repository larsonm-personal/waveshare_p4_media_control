#include "dial_compiler.h"
#include <scene_properties.h>
#include "config_store.h"
#include <switch_config.h>
#include <local_document.h>
#include <wheel_files.h>
#include <puck_documents.hpp>
#include <home_actions.h>
#include <fstream>
#include <iomanip>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace sim {
namespace {
// Read the public build inputs directly. Neither path merges in local settings.
Json readDefaults(const std::filesystem::path& folder) {
    Json parts;
    puck::abi::Documents reader;
    for (const auto& pair : wheel_files::pairs) {
        const auto name = pair.source();
        std::ifstream input(folder / name, std::ios::binary | std::ios::ate);
        if (!input)
            throw std::runtime_error("Cannot open factory " + name);
        const auto length = input.tellg();
        if (length < 0 || length > std::streamoff(wheel_files::maxFile))
            throw std::runtime_error("Settings file too large: " + name);
        input.seekg(0);
        // A local compiler input can include connection overlays and learned
        // signals. Remove private connections before a public room check.
        // The Home reader validates captured IR in its native owner.
        if (name == "room.json" || name == "pages/home.json") {
            auto item = local_document::read(input);
            if (name == "room.json") {
                item.erase("home_assistant");
                item.erase("denon");
                reader.check(item.dump(), PK_SECTION_ROOM, false);
            }
            pair.add(parts, std::move(item));
        } else {
            std::string text(static_cast<size_t>(length), '\0');
            if (!input.read(text.data(), std::streamsize(length)))
                throw std::runtime_error("Cannot read factory " + name);
            pair.add(parts, reader.load(text, false,
                                        name == "display.json" ? PK_SECTION_DISPLAY : PK_SECTION_VALUE));
        }
    }
    auto doc = std::move(parts.at("room"));
    parts.erase("room");
    doc.update(parts);
    return doc;
}

void writeEquipment(std::ostream& out, const equipment_button::Button& equipment, const Json& action) {
    out << "equipment_button::Button{";
    if (const auto* accessory = std::get_if<equipment_button::Accessory>(&equipment.command))
        out << "equipment_button::Accessory{" << std::quoted(accessory->target) << ", "
            << (accessory->on ? "true" : "false") << "}";
    else if (const auto* scene = std::get_if<equipment_button::LightingScene>(&equipment.command))
        out << "equipment_button::LightingScene{" << std::quoted(scene->target) << "}";
    else if (std::holds_alternative<equipment_button::ChooseCompression>(equipment.command))
        out << "equipment_button::ChooseCompression{}";
    else
        out << "std::get<denon::Compression>(denon::parseSetting(\"compression\", " << action.at("value")
            << ").value())";
    out << ", " << std::quoted(equipment.label) << "}";
}

void writeBar(std::ostream& out, const std::string& field, const puck::ui::Rectangle& r) {
    out << "    " << field << " = {" << r.x << ", " << r.y << ", " << r.width << ", " << r.height << "};\n";
}

// Only use the normalized writer's field names as C++ identifiers. A preview
// build consumes the same validated content as a live USB edit, without JSON on the dial.
void writeContent(std::ostream& out, const page_config::Definition& pages) {
    const auto normalized = page_config::write(pages);
    out << "    auto content = std::make_shared<puck::PageContent>();\n";
    for (const auto& [name, page] : normalized.items()) {
        for (const char* group : {"readouts", "captions"}) {
            if (!page.contains(group))
                continue;
            for (const auto& [field, value] : page.at(group).items()) {
                out << "    content->" << name << "." << field << " = ";
                if (value.is_string())
                    out << std::quoted(value.get<std::string>());
                else if (value == false)
                    out << "{0, 0, 0}";
                else
                    out << "{" << value.at(0) << ", " << value.at(1) << ", " << value.at(2) << "}";
                out << ";\n";
            }
        }
    }
    auto list = [&](const std::string& name, const puck::ui::ListLayout& layout) {
        const auto& g = layout.geometry;
        const auto& bar = g.exit;
        out << "    content->" << name << ".geometry = {" << g.y << ", " << g.width << ", " << g.height
            << ", {" << bar.x << ", " << bar.y << ", " << bar.width << ", " << bar.height << "}};\n";
        out << "    content->" << name << ".title = " << std::quoted(layout.title) << ";\n";
        out << "    content->" << name << ".exitLabel = " << std::quoted(layout.exitLabel) << ";\n";
    };
    const auto& content = pages.bindings.content();
    for (size_t i = 0; i < content.handsets.roles.size(); ++i) {
        const auto& role = content.handsets.roles[i];
        out << "    content->handsets.roles[" << i << "] = {" << std::quoted(role.label) << ", "
            << std::quoted(role.icon) << "};\n";
    }
    const auto& viewer = content.handset;
    out << "    content->handset.headerHeight = " << viewer.headerHeight << ";\n";
    writeBar(out, "content->handset.left", viewer.left);
    writeBar(out, "content->handset.right", viewer.right);
    writeBar(out, "content->handset.feedback", viewer.feedback);
    writeBar(out, "content->handset.track", viewer.track);
    list("settings", content.settings);
    const auto timeouts = [&](const char* field, const std::vector<int>& choices) {
        out << "    content->settings." << field << " = {";
        for (int value : choices)
            out << value << ", ";
        out << "};\n";
    };
    timeouts("screenSeconds", content.settings.screenSeconds);
    timeouts("sleepMinutes", content.settings.sleepMinutes);
    for (size_t i = 0; i < content.menus.size(); ++i)
        list("menus[" + std::to_string(i) + "]", content.menus[i]);
    out << "    d.pages.layout = std::move(content);\n";
}

void writePages(std::ostream& out, const Json& doc) {
    const auto& pages = doc.at("pages");
    const auto definition = page_config::read(pages, sceneIds(doc.at("scenes")));
    const auto& bindings = definition.bindings;
    writeContent(out, definition);
    auto keyCode = [&](puck::Key key) {
        if (const auto i = puck::handsetSlot(key); i < puck::handsetKeys.size()) {
            out << "puck::handsetKeys[" << i << "]";
            return;
        }
        out << "puck::namedAction(" << std::quoted(page_config::actionText(key)) << ").value()";
    };
    auto button = [&](const std::string& field, puck::Key key) {
        out << "    d.pages." << field << " = ";
        keyCode(key);
        out << ";\n";
    };
    auto writeHandset = [&](const page_config::HandsetPress& press) {
        out << "page_config::HandsetPress{" << std::quoted(press.role) << ", " << std::quoted(press.button)
            << "}";
    };
    auto emitBinding = [&](const page_config::HomeButton& bind, const Json& action) {
        if (const auto* equipment = std::get_if<equipment_button::Button>(&bind)) {
            writeEquipment(out, *equipment, action);
        } else if (const auto* press = std::get_if<page_config::HandsetPress>(&bind)) {
            writeHandset(*press);
        } else if (const auto* ir = std::get_if<ir_button::Button>(&bind)) {
            out << "ir_button::Button{" << std::quoted(ir->label) << ", ";
            if (const auto* key = std::get_if<ir_button::CatalogKey>(&ir->source))
                out << "ir_button::CatalogKey{" << std::quoted(key->revision) << ", "
                    << std::quoted(key->profile) << ", " << std::quoted(key->button) << "}";
            else
                out << "ir_button::Signal{}";
            out << "}";
        } else {
            if (const auto* link = std::get_if<page_config::SceneLink>(&bind)) {
                out << "page_config::SceneLink{" << std::quoted(link->id) << ", ";
                keyCode(link->key);
                out << "}";
            } else {
                keyCode(std::get<puck::Key>(bind));
            }
        }
    };
    for (size_t i = 0; i < definition.shortcuts.size(); ++i) {
        const auto& [trigger, bind] = definition.shortcuts[i];
        const auto& action = pages.at("shortcuts").at(i).at("bind");
        out << "    d.shortcuts.push_back({{" << unsigned(trigger.usage) << ", " << trigger.ctrl << ", "
            << trigger.shift << "}, ";
        emitBinding(bind, action);
        out << "});\n";
    }
    auto ring = [&](const std::string& page, const puck::ui::RingRegions& regions) {
        out << "    d.pages." << page << ".regions.center = " << regions.center << ";\n";
        for (size_t i = 0; i < regions.sectors.size(); ++i) {
            const auto& s = regions.sectors[i];
            out << "    d.pages." << page << ".regions.sectors[" << i << "] = {" << s.inner << ", " << s.outer
                << ", " << s.start << ", " << s.end << "};\n";
        }
    };
    ring("home", bindings.home.regions);
    ring("favorites", bindings.favorites.regions);
    button("favorites.center", bindings.favorites.center);
    ring("handsets", bindings.handsets.regions);
    ring("scenes", bindings.scenes.regions);
    ring("remote", bindings.remote.regions);
    ring("receiver", bindings.receiver.regions);
    ring("step", bindings.step.regions);
    const auto& home = pages.at("home");
    for (size_t i = 0; i < page_config::homeSlots.size(); ++i) {
        const auto& action = home.at(page_config::homeSlots[i]);
        const auto& saved = definition.buttons[i];
        if (std::holds_alternative<ir_button::Button>(saved) ||
            std::holds_alternative<equipment_button::Button>(saved) ||
            std::holds_alternative<page_config::HandsetPress>(saved)) {
            out << "    d.setHomeButton(" << i << ", ";
            emitBinding(saved, action);
            out << ");\n";
        } else {
            button("home.ring[" + std::to_string(i) + "]", bindings.home.ring[i]);
        }
        if (const auto it = definition.favorites.find(i); it != definition.favorites.end()) {
            out << "    d.favorites[" << i << "] = ";
            emitBinding(it->second, pages.at("favorites").at(page_config::homeSlots[i]));
            out << ";\n    page_config::setHomeAction(d.pages.favorites, " << i << ", d.favorites[" << i
                << "]);\n";
        } else {
            button("favorites.ring[" + std::to_string(i) + "]", bindings.favorites.ring[i]);
        }
        button("scenes.tiles[" + std::to_string(i) + "]", bindings.scenes.tiles[i]);
        button("handsets.tiles[" + std::to_string(i) + "]", bindings.handsets.tiles[i]);
    }
    for (const auto& [id, changes] : definition.byScene) {
        out << "    {\n        auto& home = d.byScene[" << std::quoted(id) << "];\n";
        for (const auto& [slot, binding] : changes.ring) {
            out << "        home.ring[" << slot << "] = ";
            emitBinding(binding, home.at("by_scene").at(id).at(page_config::homeSlots[slot]));
            out << ";\n";
        }
        if (changes.center) {
            out << "        home.center = ";
            keyCode(*changes.center);
            out << ";\n";
        }
        if (changes.fullRemote) {
            out << "        home.fullRemote = ";
            keyCode(*changes.fullRemote);
            out << ";\n";
        }
        out << "    }\n";
    }
    const auto& pad = bindings.keypad;
    for (size_t i = 0; i < pad.keys.size(); ++i) {
        button("keypad.keys[" + std::to_string(i) + "]", pad.keys[i]);
        const auto& c = pad.regions.circles[i];
        out << "    d.pages.keypad.regions.circles[" << i << "] = {" << c.x << ", " << c.y << ", " << c.radius
            << "};\n";
    }
    if (!bindings.followPlayer)
        out << "    d.pages.followPlayer = false;\n";
    auto bar = [&](const char* slot, const puck::ui::Rectangle& r) {
        writeBar(out, std::string("d.pages.") + slot, r);
    };
    bar("keypad.regions.done", pad.regions.done);
    bar("keypad.regions.transport", pad.regions.transport);
    bar("home.remoteButton", bindings.home.remoteButton);
    bar("scenes.topBar", bindings.scenes.topBar);
    bar("scenes.bottomBar", bindings.scenes.bottomBar);
    bar("observer.bar", bindings.observer.bar);
    bar("network.bar", bindings.network.bar);
    button("network.back", bindings.network.back);
    button("scenes.retry", bindings.scenes.retry);
    button("scenes.cancel", bindings.scenes.cancel);
    button("observer.bottom", bindings.observer.bottom);
    for (size_t i = 0; i < bindings.receiver.ring.size(); ++i)
        button("receiver.ring[" + std::to_string(i) + "]", bindings.receiver.ring[i]);
    button("remote.top", bindings.remote.top);
    button("remote.left", bindings.remote.left);
    button("remote.right", bindings.remote.right);
    button("remote.bottom", bindings.remote.bottom);
    button("remote.exit", bindings.remote.exit);
    button("remote.unpaired", bindings.remote.unpaired);
    button("remote.saved", bindings.remote.saved);
    button("remote.ready", bindings.remote.ready);
    button("remote.active", bindings.remote.active);
    button("step.arm", bindings.step.arm);
    button("step.cancel", bindings.step.cancel);
    button("step.bottom", bindings.step.bottom);
    button("keypad.done", pad.done);
    button("keypad.transport", pad.transport);
    button("home.center", bindings.home.center);
    button("home.fullRemote", bindings.home.fullRemote);
    button("handset.left", bindings.handset.left);
    button("handset.right", bindings.handset.right);
    button("handsets.center", bindings.handsets.center);
    button("scenes.top", bindings.scenes.top);
    button("scenes.center", bindings.scenes.center);
    button("scenes.bottom", bindings.scenes.bottom);
    button("settings.bottom", bindings.settings.bottom);
    out << "    d.pages.settings.rows = {};\n";
    for (int i = 0; i < bindings.settings.count(); ++i)
        button("settings.rows[" + std::to_string(i) + "]", bindings.settings.rows[i]);
    out << "    d.pages.settings.sections = {};\n";
    for (size_t i = 0; i < bindings.settings.sections.size(); ++i) {
        if (bindings.settings.sections[i] != puck::Key::none)
            button("settings.sections[" + std::to_string(i) + "]", bindings.settings.sections[i]);
    }
    for (size_t i = 0; i < bindings.menus.size(); ++i) {
        const auto& menu = bindings.menus[i];
        out << "    d.pages.menus[" << i << "] = {" << (menu.select ? "true" : "false")
            << ", puck::Key::" << (menu.back == puck::Key::back ? "back" : "closeMenu") << "};\n";
    }
}

void writeDisplay(std::ostream& out, const Json& display) {
    const auto& theme = display.at("theme");
    out << "    d.settings.darkAfter = " << display.at("dark_after_seconds") << " * 1000;\n"
        << "    d.settings.sleepAfter = " << display.at("deep_sleep_after_minutes") << " * 60000;\n"
        << "    d.settings.elapsed = " << display.at("elapsed_time") << ";\n"
        << "    d.settings.volumeRing = " << display.at("volume_ring") << ";\n"
        << "    d.settings.showAudio = " << display.at("show_audio") << ";\n"
        << "    d.settings.showVideo = " << display.at("show_video") << ";\n"
        << "    d.settings.remoteMinButtonPx = " << display.at("remote_min_button_px") << ";\n";
    for (const auto& [key, value] : theme.at("colors").items())
        out << "    d.settings.theme." << (key == "on_accent" ? "onAccent" : key) << " = 0x"
            << value.get<std::string>().substr(1) << ";\n";
    for (const auto& [key, value] : theme.at("fonts").items())
        out << "    d.settings.theme." << key << "Size = " << value << ";\n";
    out << "    d.settings.theme.buttonRadius = " << theme.at("button_radius") << ";\n"
        << "    d.settings.theme.progressHeight = " << theme.at("progress_height") << ";\n";
}

void writeRule(std::ostream& out, const CodecRule& rule) {
    const auto level = [&](std::optional<denon::Compression> choice) {
        if (choice)
            out << "std::get<denon::Compression>(denon::parseSetting(\"compression\", "
                << std::quoted(denon::name(*choice)) << ").value())";
        else
            out << "std::nullopt";
    };
    out << "        t.codecRule = CodecRule{" << std::quoted(rule.equals) << ", ";
    level(rule.thenLevel);
    out << ", ";
    level(rule.elseLevel);
    out << ", UnknownCodec::" << (rule.unknown == UnknownCodec::skip ? "skip" : "fail") << "};\n";
}

void writeScenes(std::ostream& out, const Json& doc, const std::vector<SceneChecks>& checks) {
    const auto& demo = doc.at("demo");
    out << "    d.setPlan(switch_plan::factoryPlan());\n"
        << "    d.timing.timeout = " << doc.at("scene_worker").at("timeout_ms") << ";\n"
        << "    d.timing.maxAttempts = " << doc.at("scene_worker").at("max_attempts") << ";\n"
        << "    d.volume.minDb = " << demo.at("volume").at("min_db") << ";\n"
        << "    d.volume.maxDb = " << demo.at("volume").at("max_db") << ";\n";
    size_t index = 0;
    for (const auto& scene : doc.at("scenes")) {
        ++index; // Zero is All off.
        if (scene.at("id") == demo.at("initial_scene"))
            out << "    d.initial = " << index << ";\n";
        const auto player = scene.at("playback").get<std::string>();
        out << "    {\n        auto& t = d.targets[" << index << "];\n"
            << "        t.playback = puck::Scene::" << (player == "none" ? "off" : player) << ";\n"
            << "        t.equipment.receiver = av::Goal::" << scene.at("receiver").get<std::string>() << ";\n"
            << "        t.equipment.tv = av::Goal::" << scene.at("tv").get<std::string>() << ";\n"
            << "        t.equipment.input = " << std::quoted(scene.value("input", "")) << ";\n";
        const auto& check = checks.at(index - 1);
        if (!check.tvInput.empty())
            out << "        t.equipment.tvInput = " << std::quoted(check.tvInput) << ";\n";
        if (check.codec)
            writeRule(out, *check.codec);
        for (const auto& option : audioOptions) {
            if (!scene.contains("audio") || !scene.at("audio").contains(option.key))
                continue;
            out << "        t.audio.push_back({" << std::quoted(option.label) << ", denon::parseSetting("
                << std::quoted(option.key) << ", " << scene.at("audio").at(option.key) << ").value()});\n";
        }
        out << "    }\n";
    }
}
} // namespace

void compileDial(const std::filesystem::path& source, std::ostream& out) {
    auto doc = std::filesystem::is_directory(source) ? readDefaults(source) : readSettings(source);
    DraftPrefixes drafts;
    // Keep the complete root for the build's strict field check. A misspelled
    // guard must not disappear when the public settings are normalized.
    doc.update(sceneSettings(doc, &drafts));
    const auto checks = expandSceneProperties(doc);
    const auto plan = switch_plan::resolve(doc);
    out << "#include \"dial_defaults.h\"\n#include \"ui/action_names.h\"\n\n";
    switch_plan::writeDefinition(plan, out);
    out << "\nnamespace sim {\nDialDefaults factoryDial() {\n    DialDefaults d;\n";
    writePages(out, doc);
    writeDisplay(out, doc.at("display"));
    writeScenes(out, doc, checks);
    for (size_t i = 1; i < drafts.size(); ++i)
        if (!drafts[i].empty())
            out << "    d.draftPrefixes[" << i << "] = " << std::quoted(drafts[i]) << ";\n";
    out << "    return d;\n}\n} // namespace sim\n";
}
} // namespace sim
