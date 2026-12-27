#include "config/config_store.h"
#include "simulator/room.h"
#include <dial_defaults.h>
#include <chrono>
#include <iostream>
#include <stdexcept>

namespace {
using namespace sim;
namespace fs = std::filesystem;
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error(#test);                                                                 \
    } while (false)

void overlappingGroups() {
    auto doc = factorySettings();
    doc["subscenes"]["extra"] = {
        {"label", "Extra delay"}, {"set", {{"sub_b", "on"}}}, {"required", false}, {"receiver_on_ms", 5000}};
    doc["subscenes"]["shortcut"] = {{"label", "Shortcut"}, {"set", {{"sub_b", "on"}}}};
    doc["new_scene_defaults"]["after_route"] = {"extra", "audio_on", "extra"};
    doc["scenes"][1]["label"] = u8"OUTPUT \"Caf\u00e9\"";
    doc["scenes"][1]["input"] = "Denon \\ \"Aux\"";
    doc["scenes"][2] = {
        {"id", "draft"}, {"label", "No receiver"}, {"receiver", "leave"}, {"tv", "on"}, {"playback", "none"}};
    const auto config = parseConfig(doc);
    SceneDraft draft;
    CHECK(!draft.choose(config, 0) && !draft.choose(config, 3));
    CHECK(draft.choose(config, 2) && draft.id() == "draft_2");
    CHECK(draft.groups(false).size() == 2 && config.groups[draft.groups(false)[0]].id == "extra");
    DraftPrefixes prefixes;
    sceneSettings(doc, &prefixes);
    CHECK(prefixes[0].empty() && prefixes[3].empty());
    const auto scene = Json::parse(draft.json(config, prefixes[2]));
    CHECK(scene.at("id") == "draft_2" && scene.at("label") == draft.label());
    CHECK(scene.at("input") == doc.at("scenes")[1].at("input"));
    CHECK(scene.at("after_route") == Json::array({"extra", "audio_on"}));
    auto tasks = draft.target(config).equipment.switches.afterRoute;
    CHECK(tasks.size() == 2 && tasks[0].slot == 1 && tasks[0].required && tasks[0].receiverOnMs == 5000);
    CHECK(!draft.toggle(config, false, 0)); // Audio off conflicts with Audio on.
    CHECK(!draft.toggle(config, true, 3));  // Guarded switch on, even without a delay.
    CHECK(draft.toggle(config, false, draft.groups(false).front()));
    tasks = draft.target(config).equipment.switches.afterRoute;
    CHECK(tasks.size() == 2 && tasks[1].receiverOnMs == 3000);
    CHECK(draft.toggle(config, false, draft.groups(false).front()));
    CHECK(draft.choose(config, 1) && draft.target(config).equipment.switches.afterRoute.empty());
    CHECK(config.targets[1].equipment.switches.afterRoute.size() == 2);
    const auto changed = Json::parse(draft.json(config, prefixes[1]));
    CHECK(changed.at("label") == draft.label() && changed.at("input") == "Blu-ray");
    CHECK(changed.at("before").empty() && changed.at("after_route").empty());
}

void saveDraft() {
    const auto folder =
        fs::temp_directory_path() /
        ("puck-draft-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    CHECK(fs::create_directory(folder));
    const auto local = folder / "config.local.json";
    const auto previous = folder / "config.previous.local.json";
    const auto file = folder / "scene-draft.local.json";
    const auto temp = folder / "scene-draft.local.json.tmp";
    auto doc = factorySettings();
    doc["home_assistant"]["switches"]["sub_a"]["entity_id"] = "switch.private_outlet";
    writeSettings(folder, doc, factorySettings());
    CHECK(!parseConfig(doc).saveDraft);
    Room room(localConfig(doc, local));
    Millis now = 0;
    auto press = [&](Key key) { room.press(key, ++now); };
    auto menu = [&] { return room.snapshot(now).face.menu; };
    press(Key::settings);
    press(Key::switches);
    press(Key::row3); // New scene
    press(Key::row2); // Shield
    press(Key::row4); // Review
    CHECK(menu().rows[2].title == "Plug A  /  Link saved");
    CHECK(menu().rows[3].title == "Plug B  /  Unlinked");
    CHECK(!fs::exists(file));
    press(Key::row2);
    const auto saved = readSettings(file);
    CHECK(saved.at("id") == "draft" && saved.at("after_route") == Json::array({"audio_on"}));
    CHECK(saved.at("audio") == doc.at("scenes")[1].at("audio"));
    CHECK(saved.dump().find("private_outlet") == std::string::npos);
    press(Key::back);
    press(Key::row3);
    press(Key::row2); // Remove Audio on
    press(Key::back);
    press(Key::row2);
    press(Key::row1); // Add Audio off
    press(Key::back);
    press(Key::row4);
    CHECK(fs::create_directory(temp));
    press(Key::row2);
    CHECK(menu().rows[1].title == "Save failed. Retry" && readSettings(file) == saved);
    CHECK(fs::remove(temp));
    press(Key::row2);
    const auto quiet = readSettings(file);
    CHECK(menu().rows[1].title == "Draft saved" && quiet.at("before") == Json::array({"audio_off"}));
    CHECK(quiet.at("after_route").empty() && readSettings(local) == doc &&
          readSettings(previous) == factorySettings());
    // The compiler embeds the same public scene as the Windows file writer,
    // even when private plug links are present on Windows.
    const auto board = factoryDial();
    SceneDraft copy;
    CHECK(copy.choose(board, 2));
    auto exported = [&] { return Json::parse(copy.json(board, board.draftPrefixes[copy.sourceIndex()])); };
    CHECK(exported() == saved);
    CHECK(copy.toggle(board, false, 1) && copy.toggle(board, true, 0));
    CHECK(exported() == quiet);
    room.turn(-1, ++now);
    press(Key::row4); // Discard
    press(Key::back);
    CHECK(menu().title == "Review draft" && room.snapshot(now).face.list.first == 1);
    press(Key::row4);
    press(Key::row2);
    CHECK(menu().rows[2].title == "New scene" && readSettings(file) == quiet);
    press(Key::row3);
    press(Key::row2);
    CHECK(menu().rows[2].note == "Audio on");

    // Install the snippets in a copy. Only explicit group references participate.
    doc["scenes"][3] = quiet;
    doc["new_scene_defaults"]["after_route"] = Json::array();
    auto reloaded = parseConfig(doc);
    CHECK(reloaded.targets[4].equipment.switches.before.size() == 2);
    CHECK(reloaded.targets[4].equipment.switches.afterRoute.empty());
    doc["scenes"][3] = saved;
    doc["subscenes"]["audio_on"]["receiver_on_ms"] = 4500;
    reloaded = parseConfig(doc);
    for (std::size_t i = 1; i < reloaded.targets.size(); ++i)
        CHECK(reloaded.targets[i].equipment.switches.afterRoute.at(0).receiverOnMs == 4500);
    fs::remove(file);
    fs::remove(previous);
    fs::remove(local);
    fs::remove(folder);
}
} // namespace

int main() try {
    overlappingGroups();
    saveDraft();
} catch (const std::exception& e) {
    std::cerr << "Scene draft failed at " << e.what() << '\n';
    return 1;
}
