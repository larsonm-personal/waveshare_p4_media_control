#pragma once
#include "actions.h"
#include <optional>
#include <string_view>

namespace puck {
// The host parser and the P4 build use the same action vocabulary.
struct ActionName {
    const char* text;
    Key key;
};
inline constexpr ActionName actionNames[] = {{"none", Key::none},
                                             {"home", Key::home},
                                             {"favorites", Key::favorites},
                                             {"scenes", Key::scenes},
                                             {"settings", Key::settings},
                                             {"player keypad", Key::playerKeypad},
                                             {"page.back", Key::pageBack},
                                             {"player.up", Key::navUp},
                                             {"player.down", Key::navDown},
                                             {"player.left", Key::navLeft},
                                             {"player.right", Key::navRight},
                                             {"player.select", Key::select},
                                             {"player.home", Key::navHome},
                                             {"player.back", Key::navBack},
                                             {"play", Key::playOnly},
                                             {"pause", Key::pauseOnly},
                                             {"play/pause", Key::play},
                                             {"previous", Key::previous},
                                             {"next", Key::next},
                                             {"mute", Key::mute},
                                             {"select scene 1", Key::scene1},
                                             {"select scene 2", Key::scene2},
                                             {"select scene 3", Key::scene3},
                                             {"select scene 4", Key::scene4},
                                             {"all off", Key::off},
                                             {"retry off", Key::retryOff},
                                             {"cancel scene", Key::cancelScene},
                                             {"louder", Key::louder},
                                             {"quieter", Key::quieter},
                                             {"screen off", Key::screenOff},
                                             {"control shield", Key::controlShield},
                                             {"connect remote", Key::connectRemote},
                                             {"use remote", Key::useRemote},
                                             {"exit remote", Key::back},
                                             {"arm step", Key::armStep},
                                             {"cancel step", Key::cancelStep},
                                             {"display.rows", Key::displayRows},
                                             {"switches.open", Key::switches},
                                             {"shortcuts.open", Key::shortcuts},
                                             {"pairing.open", Key::pairEquipment},
                                             {"network.open", Key::networkInfo},
                                             {"full remote", Key::fullRemote},
                                             {"handset.zoom", Key::handsetZoom},
                                             {"ir.open", Key::remotes},
                                             {"display.save", Key::saveDisplay},
                                             {"defaults.review", Key::restoreDefaults},

                                             {"screen timeout", Key::screenTimeout},
                                             {"deep sleep", Key::sleepTimeout},
                                             {"playback time", Key::timeDisplay},
                                             {"volume ring", Key::volumeTicks},
                                             {"audio format", Key::audioInfo},
                                             {"video format", Key::videoInfo}};

constexpr std::optional<Key> namedAction(std::string_view text) {
    // std::find_if is not constexpr in the desktop C++17 build.
    for (const auto& word : actionNames)
        // cppcheck-suppress useStlAlgorithm
        if (text == word.text)
            return word.key;
    return {};
}
} // namespace puck
