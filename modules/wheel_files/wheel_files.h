#pragma once
#include <dial_defaults.h>
#include <nlohmann/json_fwd.hpp>
#include <array>
#include <string>
#include <string_view>
#include <stdexcept>

namespace wheel_files {
using Json = nlohmann::json;
// Files are flat at the drive root, except for the independently editable pages.
// Webmin and flash still use the same combined pages object.
struct Pair {
    const char* key;
    const char* live;
    const char* example;
    const char* help;
    bool page() const { return std::string_view(live).rfind("pages/", 0) == 0; }
    bool menu() const { return std::string_view(live).rfind("pages/menu_", 0) == 0; }
    std::string source() const {
        std::string name(live);
        name.pop_back(); // Factory sources use .json, live files use .jsonc.
        return name;
    }
    void add(Json& sections, Json value) const;
    const Json& get(const Json& sections) const;
};

inline constexpr const char* menuHelp =
    "// Keep the source. Use menu.select or none for row, menu.back or menu.close for back.\n"
    "// Use even row heights from 54 to 66. Empty labels follow the current menu.\n";
inline constexpr Pair pairs[] = {
    {"display", "display.jsonc", "display.template.jsonc",
     "// Dark after 1-3600 seconds. Sleep after 1-1440 minutes, at or after dark.\n"
     "// remote_min_button_px (1-466) sets the 1x target. Lower it to see more keys.\n"
     "// Use #RRGGBB. Font sizes: label 16/18/20, scene 18/20/22/24, readout 36/48.\n"},
    {"scenes", "scenes.jsonc", "scenes.template.jsonc",
     "// List 1-4 scenes in picker order. Power can be on, off or leave.\n"
     "// Use group names from room.jsonc in before and after_route.\n"},
    {"room", "room.jsonc", "room.template.jsonc",
     "// Set volume_ceiling_db to enable Denon volume and mute (-79.5 to 0 in 0.5 dB steps).\n"
     "// Use a scene ID from scenes.jsonc or off for demo.initial_scene.\n"
     "// Choose a remotes/ profile and revision. Modes: ip_only, ip_first or ir_only.\n"
     "// Use hide_tags per remote. The default hides app_shortcut. An empty list shows all keys.\n"
     "// IR needs an ir object with destination, device and commands keyed by button ID.\n"
     "// Optional roku_ir uses the same fields. Add only tested up, down, left, right, select, back or home "
     "keys.\n"
     "// Delays are in ms. Link switch roles in home_assistant.jsonc.\n"},
    {"home", "pages/home.jsonc", "pages/home.template.jsonc",
     "// Example: \"by_scene\": "
     "{\"shield\":{\"full_remote\":{\"action\":\"handset.open\",\"role\":\"shield\"}}}\n"
     "// Change only the buttons you want for a scene ID. The rest follow this page.\n"
     "// Home is the entry page. Keep a way to reach Scenes. Center can be play/pause, play, pause or none.\n"
     "// Sectors use [inner, outer] pixels and [start, end] degrees clockwise from 12.\n"
     "// Set a button to \"none\" to reuse its space.\n"
     "// Readouts use [x, y, width] from the center. Use false to hide one.\n"},
    {"favorites", "pages/favorites.jsonc", "pages/favorites.template.jsonc",
     "// Open from a Home wedge or shortcut with {\"action\":\"page.open\",\"page\":\"favorites\"}.\n"
     "// Use Home actions on the ring. Keep page.back in the center.\n"},
    {"scenes", "pages/scenes.jsonc", "pages/scenes.template.jsonc",
     "// Use \"select scene 2\" for list order or {\"action\":\"scene.select\",\"scene\":\"shield\"} for an "
     "ID.\n"
     "// Use each scene from /scenes.jsonc once at most. Use \"none\" to hide a tile.\n"
     "// Hidden tiles free their angles. Navigation bars win over tiles.\n"},
    {"handsets", "pages/handsets.jsonc", "pages/handsets.template.jsonc",
     "// Swap roles to move remotes. Labels and icons follow the role. Assign profiles in room.jsonc.\n"
     "// Use \"none\" to hide a tile. Angles run clockwise from 12. Keep page.back in the center.\n"},
    {"handset", "pages/handset.jsonc", "pages/handset.template.jsonc",
     "// Swap left and right to move Back and zoom. Keep one of each inside the header.\n"
     "// Header height is measured from the top. Other centers are [x, y] from the dial center.\n"
     "// Put the scroll track along either edge. Keep feedback below the header and clear of the track.\n"},
    {"keypad", "pages/keypad.jsonc", "pages/keypad.template.jsonc",
     "// Keyboard can be follow player or off. Done exits the keypad.\n"
     "// Centers are [x, y] pixels from the middle. Right and down are positive.\n"
     "// A hidden circle frees its space. Keep both bars clear.\n"},
    {"settings", "pages/settings.jsonc", "pages/settings.template.jsonc",
     "// Reorder sections to move menus. display.rows expands the display options.\n"
     "// List timer choices in increasing order. Set the active timers in display.jsonc.\n"
     "// The list has four rows. Keep the exit below them and use even sizes.\n"},
    {"network", "pages/network.jsonc", "pages/network.template.jsonc",
     "// Readouts use [x, y, width] from the center or false to hide one. Connection details come from the "
     "puck.\n"
     "// Move regions.back with center and size. Keep page.back to return to Settings.\n"},
    {"receiver", "pages/receiver.jsonc", "pages/receiver.template.jsonc",
     "// Receiver-only controls. Sector angles run clockwise from 12.\n"
     "// Readouts use [x, y, width] from the center. Use false to hide one.\n"},
    {"remote", "pages/remote.jsonc", "pages/remote.template.jsonc",
     "// Remote controls. The connection state selects the center action.\n"
     "// Readouts use [x, y, width] from the center. Use false to hide one.\n"},
    {"step", "pages/step.jsonc", "pages/step.template.jsonc",
     "// Single-step volume trial. Keep the arm and cancel actions separate.\n"
     "// Readouts use [x, y, width] from the center. Use false to hide one.\n"},
    {"observer", "pages/observer.jsonc", "pages/observer.template.jsonc",
     "// Read-only view. The optional bottom button opens Settings.\n"
     "// Readouts use [x, y, width] from the center. Use false to hide one.\n"},
    {"playback", "pages/playback.jsonc", "pages/playback.template.jsonc",
     "// Playback status has no touch controls. Keep buttons empty.\n"
     "// Readouts use [x, y, width] from the center. Use false to hide one.\n"},
    {"shortcuts", "pages/shortcuts.jsonc", "pages/shortcuts.template.jsonc",
     "// Keyboard example: {\"mods\":[\"ctrl\"],\"key\":\"space\",\"bind\":\"play/pause\"}\n"},
    {"switches", "pages/menu_switches.jsonc", "pages/menu_switches.template.jsonc", menuHelp},
    {"ir", "pages/menu_ir.jsonc", "pages/menu_ir.template.jsonc", menuHelp},
    {"compression", "pages/menu_compression.jsonc", "pages/menu_compression.template.jsonc", menuHelp},
    {"shortcuts", "pages/menu_shortcuts.jsonc", "pages/menu_shortcuts.template.jsonc", menuHelp},
    {"pairing", "pages/menu_pairing.jsonc", "pages/menu_pairing.template.jsonc", menuHelp},
    {"bluetooth", "pages/menu_bluetooth.jsonc", "pages/menu_bluetooth.template.jsonc", menuHelp}};
using Files = std::array<std::string, std::size(pairs)>;
inline constexpr size_t maxFile = 8192, maxRecord = 16384;

struct InvalidJson : std::runtime_error {
    const char* file;
    explicit InvalidJson(const char* name) : std::runtime_error(name), file(name) {}
};

// All public files describe one validated wheel. No disk or NVS dependencies.
Json split(Json wheel);
Files render(const Json& wheel, bool templates = false);
Json read(const Files& files);
Json withSection(const Json& wheel, std::string_view section, const std::string& input);
std::string changes(const Json& current, const Json& next);
sim::DialDefaults dial(const Json& wheel);
} // namespace wheel_files
