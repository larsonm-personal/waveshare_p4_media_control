// Exercise every fixed template on the emulated P4, including modes outside the room.
// This fixture never dispatches a key or changes the displayed face.
#include "clients/console.h"
#include <display/dial_vectors.h>
#include <ui/pages.h>
#include <algorithm>
#include <cstdio>
#include <memory>
#include <nlohmann/json.hpp>

namespace ota_trial {
namespace {
using namespace puck;
using Json = nlohmann::json;

struct Target {
    const char* text;
    Key action;
};

// Hit the actual caption or icon emitted for Webmin. An unrelated tap at a fixed
// coordinate could still pass if drawing and hit testing drifted apart.
bool matches(const Face& face, std::initializer_list<Target> targets) {
    const auto commands = Json::parse(liveVectors(face));
    const auto page = ui::pageFor(face);
    for (const auto& [text, key] : targets) {
        const auto match = std::find_if(commands.begin(), commands.end(), [&](const Json& cmd) {
            return cmd[0] == "text" && cmd[4].get_ref<const std::string&>().find(text) != std::string::npos;
        });
        if (match == commands.end() || page.taps.at((*match)[1].get<int>(), (*match)[2].get<int>()) != key) {
            std::printf("OTA layout mismatch %s\n", text);
            return false;
        }
    }
    return true;
}

bool check(Face& f) {
    f.controls.volume = f.controls.navigation = f.controls.playback = true;
    if (!matches(f, {{LV_SYMBOL_VOLUME_MAX, Key::mute},
                     {LV_SYMBOL_PREV, Key::previous},
                     {LV_SYMBOL_NEXT, Key::next},
                     {"Scenes", Key::scenes},
                     {"Play", Key::play}}))
        return false;
    f.view = View::scenes;
    f.canTurnOff = true;
    for (size_t i = 0; i < f.sceneTiles.size(); ++i)
        f.sceneTiles[i].label = "Tile " + std::to_string(i + 1);
    if (!matches(f, {{"Home", Key::home},
                     {"Settings", Key::settings},
                     {"All off", Key::off},
                     {"Tile 1", Key::scene1},
                     {"Tile 2", Key::scene2},
                     {"Tile 3", Key::scene3},
                     {"Tile 4", Key::scene4}}))
        return false;
    f.canTurnOff = false;
    f.canRetryOff = true;
    if (!matches(f, {{"Retry off", Key::retryOff}}))
        return false;
    f.view = View::keypad;
    if (!matches(f, {{"Back", Key::navBack},
                     {"Home", Key::navHome},
                     {"OK", Key::select},
                     {LV_SYMBOL_UP, Key::navUp},
                     {LV_SYMBOL_DOWN, Key::navDown},
                     {LV_SYMBOL_LEFT, Key::navLeft},
                     {LV_SYMBOL_RIGHT, Key::navRight},
                     {LV_SYMBOL_PREV, Key::previous},
                     {LV_SYMBOL_NEXT, Key::next},
                     {"Done", Key::home},
                     {"Play / Pause", Key::play}}))
        return false;
    f.view = View::home;
    f.volumeOnly = true;
    if (!matches(f, {{LV_SYMBOL_VOLUME_MAX, Key::mute},
                     {LV_SYMBOL_MINUS, Key::quieter},
                     {LV_SYMBOL_PLUS, Key::louder},
                     {"Screen off", Key::screenOff}}))
        return false;
    f.volumeOnly = false;
    f.view = View::remote;
    f.source = "Phone";
    if (!matches(f, {{"Control Shield", Key::controlShield},
                     {"Pair a device", Key::settings},
                     {"Devices", Key::settings}}))
        return false;
    f.remote = RemoteState::saved;
    if (!matches(f, {{"Connect Phone", Key::connectRemote}}))
        return false;
    f.remote = RemoteState::ready;
    if (!matches(f, {{"Control Phone", Key::useRemote}}))
        return false;
    f.remote = RemoteState::active;
    f.controls.navigation = false;
    if (!matches(f, {{"Exit remote", Key::back},
                     {LV_SYMBOL_PREV, Key::previous},
                     {LV_SYMBOL_NEXT, Key::next},
                     {"Play / Pause", Key::play}}))
        return false;
    f.view = View::step;
    f.controls.volume = false;
    f.stepAction = Key::armStep;
    if (!matches(f, {{"Arm one step", Key::armStep}, {"Locked", Key::none}}))
        return false;
    f.controls.volume = true;
    f.stepAction = Key::cancelStep;
    if (!matches(f, {{"Cancel", Key::cancelStep}, {"0.5 dB", Key::quieter}}))
        return false;
    f.view = View::home;
    f.observer = "Observer";
    f.observerSettings = true;
    if (!matches(f, {{"Settings", Key::settings}, {"Phone", Key::none}}))
        return false;
    f.view = View::playback;
    return matches(f, {{"Read only", Key::none}, {"Phone", Key::none}});
}
} // namespace

void checkLayouts(const puck::PageBindings& pages) {
    auto face = std::make_unique<puck::Face>();
    face->pages = pages;
    std::printf("OTA factory layouts %s\n", check(*face) ? "passed" : "failed");
}
} // namespace ota_trial
