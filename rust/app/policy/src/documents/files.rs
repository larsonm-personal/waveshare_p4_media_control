//! Files on the public settings drive, in factory export order. The
//! product also uses this table at build time to include the JSON inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    Root,
    Page,
    Menu,
}

pub struct File {
    pub location: Location,
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
}

impl File {
    pub fn source(&self) -> &'static str {
        self.name
            .strip_suffix('c')
            .expect("public files use the jsonc extension")
    }

    pub(super) fn is_room(&self) -> bool {
        self.location == Location::Root && self.key == "room"
    }
}

const MENU_HELP: &str = concat!(
    "// Keep the source. Use menu.select or none for row, menu.back or menu.close for back.\n",
    "// Use even row heights from 54 to 66. Empty labels follow the current menu.\n",
);

pub const FILE_COUNT: usize = FILES.len();

pub const FILES: [File; 23] = [
    File {
        location: Location::Root,
        key: "display",
        name: "display.jsonc",
        help: concat!(
            "// Dark after 1-3600 seconds. Sleep after 1-1440 minutes, at or after dark.\n",
            "// remote_min_button_px (1-466) sets the 1x target. Lower it to see more keys.\n",
            "// Use #RRGGBB. Font sizes: label 16/18/20, scene 18/20/22/24, readout 36/48.\n",
        ),
    },
    File {
        location: Location::Root,
        key: "scenes",
        name: "scenes.jsonc",
        help: concat!(
            "// List 1-4 scenes in picker order. Power can be on, off or leave.\n",
            "// Use group names from room.jsonc in before and after_route.\n",
        ),
    },
    File {
        location: Location::Root,
        key: "room",
        name: "room.jsonc",
        help: concat!(
            "// Set volume_ceiling_db to enable Denon volume and mute (-79.5 to 0 in 0.5 dB steps).\n",
            "// Use a scene ID from scenes.jsonc or off for demo.initial_scene.\n",
            "// Choose a remotes/ profile and revision. Modes: ip_only, ip_first or ir_only.\n",
            "// Use hide_tags per remote. The default hides app_shortcut. An empty list shows all keys.\n",
            "// IR needs an ir object with destination, device and commands keyed by button ID.\n",
            "// Optional roku_ir uses the same fields. Add only tested up, down, left, right, select, back or home keys.\n",
            "// Delays are in ms. Link switch roles in home_assistant.jsonc.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "home",
        name: "pages/home.jsonc",
        help: concat!(
            "// Example: \"by_scene\": {\"shield\":{\"full_remote\":{\"action\":\"handset.open\",\"role\":\"shield\"}}}\n",
            "// Change only the buttons you want for a scene ID. The rest follow this page.\n",
            "// Home is the entry page. Keep a way to reach Scenes. Center can be play/pause, play, pause or none.\n",
            "// Sectors use [inner, outer] pixels and [start, end] degrees clockwise from 12.\n",
            "// Set a button to \"none\" to reuse its space.\n",
            "// Readouts use [x, y, width] from the center. Use false to hide one.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "favorites",
        name: "pages/favorites.jsonc",
        help: concat!(
            "// Open from a Home wedge or shortcut with {\"action\":\"page.open\",\"page\":\"favorites\"}.\n",
            "// Use Home actions on the ring. Keep page.back in the center.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "scenes",
        name: "pages/scenes.jsonc",
        help: concat!(
            "// Use \"select scene 2\" for list order or {\"action\":\"scene.select\",\"scene\":\"shield\"} for an ID.\n",
            "// Use each scene from /scenes.jsonc once at most. Use \"none\" to hide a tile.\n",
            "// Hidden tiles free their angles. Navigation bars win over tiles.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "handsets",
        name: "pages/handsets.jsonc",
        help: concat!(
            "// Swap roles to move remotes. Labels and icons follow the role. Assign profiles in room.jsonc.\n",
            "// Use \"none\" to hide a tile. Angles run clockwise from 12. Keep page.back in the center.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "handset",
        name: "pages/handset.jsonc",
        help: concat!(
            "// Swap left and right to move Back and zoom. Keep one of each inside the header.\n",
            "// Header height is measured from the top. Other centers are [x, y] from the dial center.\n",
            "// Put the scroll track along either edge. Keep feedback below the header and clear of the track.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "keypad",
        name: "pages/keypad.jsonc",
        help: concat!(
            "// Keyboard can be follow player or off. Done exits the keypad.\n",
            "// Centers are [x, y] pixels from the middle. Right and down are positive.\n",
            "// A hidden circle frees its space. Keep both bars clear.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "settings",
        name: "pages/settings.jsonc",
        help: concat!(
            "// Reorder sections to move menus. display.rows expands the display options.\n",
            "// List timer choices in increasing order. Set the active timers in display.jsonc.\n",
            "// The list has four rows. Keep the exit below them and use even sizes.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "network",
        name: "pages/network.jsonc",
        help: concat!(
            "// Readouts use [x, y, width] from the center or false to hide one. Connection details come from the puck.\n",
            "// Move regions.back with center and size. Keep page.back to return to Settings.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "receiver",
        name: "pages/receiver.jsonc",
        help: concat!(
            "// Receiver-only controls. Sector angles run clockwise from 12.\n",
            "// Readouts use [x, y, width] from the center. Use false to hide one.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "remote",
        name: "pages/remote.jsonc",
        help: concat!(
            "// Remote controls. The connection state selects the center action.\n",
            "// Readouts use [x, y, width] from the center. Use false to hide one.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "step",
        name: "pages/step.jsonc",
        help: concat!(
            "// Single-step volume trial. Keep the arm and cancel actions separate.\n",
            "// Readouts use [x, y, width] from the center. Use false to hide one.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "observer",
        name: "pages/observer.jsonc",
        help: concat!(
            "// Read-only view. The optional bottom button opens Settings.\n",
            "// Readouts use [x, y, width] from the center. Use false to hide one.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "playback",
        name: "pages/playback.jsonc",
        help: concat!(
            "// Playback status has no touch controls. Keep buttons empty.\n",
            "// Readouts use [x, y, width] from the center. Use false to hide one.\n",
        ),
    },
    File {
        location: Location::Page,
        key: "shortcuts",
        name: "pages/shortcuts.jsonc",
        help: "// Keyboard example: {\"mods\":[\"ctrl\"],\"key\":\"space\",\"bind\":\"play/pause\"}\n",
    },
    File {
        location: Location::Menu,
        key: "switches",
        name: "pages/menu_switches.jsonc",
        help: MENU_HELP,
    },
    File {
        location: Location::Menu,
        key: "ir",
        name: "pages/menu_ir.jsonc",
        help: MENU_HELP,
    },
    File {
        location: Location::Menu,
        key: "compression",
        name: "pages/menu_compression.jsonc",
        help: MENU_HELP,
    },
    File {
        location: Location::Menu,
        key: "shortcuts",
        name: "pages/menu_shortcuts.jsonc",
        help: MENU_HELP,
    },
    File {
        location: Location::Menu,
        key: "pairing",
        name: "pages/menu_pairing.jsonc",
        help: MENU_HELP,
    },
    File {
        location: Location::Menu,
        key: "bluetooth",
        name: "pages/menu_bluetooth.jsonc",
        help: MENU_HELP,
    },
];
